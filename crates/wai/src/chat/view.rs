use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::component::message_scroller::MessageScrollerState;
use gpui_kit::component::text::TextViewState;
use gpui_kit::*;
use wai_agent::{
    AgentError, AgentHandle, ConfigCategory, FileDiff, Location, PermissionChoice,
    PermissionRequest, QuestionRequest, SessionEvent, SessionStarted, StopReason, SubagentState,
};
use wai_settings::{Processing, ReviewComment};

use super::choices::{Choices, Kind};
use super::edits::open_line;
use super::input::{Message, joined};
use super::mentions::Mentions;
use super::model::{
    ChatItem, ChatModel, IDLE_AFTER, NoticeKind, PrepStep, ScriptAsk, ScriptChoice, TurnState,
    UNSUPPORTED_QUESTION,
};
use super::permission::DiffView;
use super::question::QuestionForm;
use crate::agents::AgentRegistry;
use crate::git::Head;
use crate::lifecycle::Lifecycle;
use crate::terminal_view::{TerminalExited, TerminalView};

/// How often a streaming message takes its new text. Each push costs a parse and a window
/// redraw (~4 ms); pushing every token cost 12–18% of a core at 40 tokens/s.
// ponytail: a fixed rate; lower it for smoother text at the cost of CPU.
const STREAM_FLUSH: Duration = Duration::from_millis(100);

/// What a session shows when the agent gave its id to another open session.
pub(crate) const REUSED: &str =
    "The agent gave this session's id to another session. Restart loads it here again.";

/// Stamps `ChatSession::bound`: the higher stamp holds the id now.
static BINDINGS: AtomicU64 = AtomicU64::new(0);

fn next_binding() -> u64 {
    BINDINGS.fetch_add(1, Ordering::Relaxed) + 1
}

#[derive(Debug)]
pub enum ChatEvent {
    StateChanged,
    /// The session's lifecycle changed: Done, Snoozed or Active.
    LifecycleChanged,
    /// Review's comments on this session changed.
    CommentsChanged,
    /// The session's pull request changed: linked, read again or stopped.
    PrChanged,
    TitleChanged,
    /// The agent gave or loaded this session's id.
    Bound,
    /// The agent reported the account's usage limit.
    RateLimit(crate::usage::RateLimit),
    /// A prompt's turn ended, with why. Loading a session replays it without one.
    TurnEnded(StopReason),
    /// The agent no longer has the session restored at launch.
    RestoreFailed,
    /// Open in the editor at a 1-based line.
    OpenFile {
        path: PathBuf,
        line: u32,
    },
    /// Revert rewrote (or deleted) this file: open tabs of it catch up.
    Reverted(PathBuf),
    /// R21: a tool call's whole output, to open read-only in the editor.
    OpenOutput {
        tool: String,
        text: String,
    },
    /// R87: the header's ×, to take the pane showing this session off the screen.
    Hide,
    /// The prompt bar's terminal button: end this session and resume it in Claude Code there.
    /// The terminal's "Continue in chat", or its shell exited: back to the chat.
    ContinueInChat,
    /// A prompt that starts with a mention: the extension takes `text`.
    Mention {
        ext: wai_ext::ExtId,
        id: String,
        text: String,
    },
    /// A control in the chat toggles this tool of the window, for this session.
    Tool(crate::tools::Tool),
    /// Esc or Stop in a chat whose session has not started: back to the draft.
    StopStart,
    /// The session's `long_context` changed.
    ContextChanged,
    /// Transcript item `ix` is new or changed. The transcript is `model.items`, then the cards
    /// in `model.waiting`.
    ItemsChanged(usize),
    /// R-15: a subagent was added, removed, renamed, changed state or went idle: the sidebar's
    /// rows for this session change. A text or tool chunk is not one.
    SubagentsChanged,
    /// Permission request `id` waits for an answer.
    PermissionAsked(u64),
    /// Permission request `id` closed: `option` is the chosen option's id, `None` when the
    /// agent resolved it (a cancelled turn, say).
    PermissionAnswered {
        id: u64,
        option: Option<String>,
    },
    /// Question `id` waits for an answer.
    QuestionAsked(u64),
    /// Question `id` closed: `answer` is `accept`, `decline` or `cancel` (also when the agent
    /// resolved it).
    QuestionAnswered {
        id: u64,
        answer: &'static str,
    },
    /// `/clear`, which claude-agent-acp does not run: a new session in this one's pane.
    Clear,
}

/// Brings `map[key]` up to date with `text`: creates it, pushes the new tail, or starts over
/// when the text shrank or the cut is no char boundary.
pub(super) fn sync_markdown<K: Eq + Hash>(
    map: &mut HashMap<K, Markdown>,
    key: K,
    text: &str,
    cx: &mut App,
) {
    match map.get_mut(&key) {
        Some(md) if text.len() >= md.pushed && text.is_char_boundary(md.pushed) => {
            let delta = &text[md.pushed..];
            md.state.update(cx, |state, cx| state.push_str(delta, cx));
            md.pushed = text.len();
        }
        _ => {
            let state = cx.new(|cx| TextViewState::markdown(text, cx).selectable(true));
            map.insert(
                key,
                Markdown {
                    state,
                    pushed: text.len(),
                },
            );
        }
    }
}

/// A message's markdown and how many bytes of it the view already handed over.
pub(super) struct Markdown {
    pub(super) state: Entity<TextViewState>,
    pushed: usize,
}

/// One conversation with an agent: the message list, the header and the prompt box.
pub struct ChatSession {
    /// The workspace that holds it: the snooze banner's Change… menu acts through it.
    pub(crate) owner: Option<WeakEntity<crate::workspace::Workspace>>,
    /// The workspace's `gh`, given with the owner: Source Control creates pull requests with it.
    pub(crate) gh: Option<PathBuf>,
    /// The placeholder the composer shows now (`sync_placeholder`).
    pub(super) placeholder: String,
    /// The workspace shows more than one pane: the session's header is shorter and shows ×.
    pub(crate) in_split: bool,
    /// Its pane has the focus: in a split the header's title says so.
    pub(crate) in_front: bool,
    /// Summary is on screen for this session: the header's plan is lit and the strip hidden.
    pub(crate) summary_open: bool,
    /// The transcript ends in the line of the subagents that work, as last measured.
    pub(super) subagents_line: bool,
    /// Review is on screen for this session: the header's lines are lit.
    pub(crate) review_open: bool,
    /// The header's hover card (`chat/header.rs`).
    pub(super) header_hover: Entity<crate::hover::Hover<()>>,
    /// Active in-place rename of the session's title in the header (`chat/header.rs`).
    pub(super) header_rename:
        Option<(Entity<gpui_kit::component::input::InputState>, Subscription)>,
    /// Its agent's key to the browser proxy (`crate::browser::token`).
    pub(crate) browser_token: String,
    pub agent: String,
    pub id: String,
    /// When the agent last gave or loaded `id`: of two sessions with one id, the higher holds it.
    pub(crate) bound: u64,
    pub cwd: PathBuf,
    /// The branch `cwd` is on, read in the background once the session is open.
    pub head: Option<Head>,
    /// Where the agent works when that is another repository or worktree than `cwd`'s; `None`:
    /// `cwd`.
    pub place: Option<Head>,
    /// Directory the agent touched -> its repository root (`None`: in none), so each is read once.
    roots: HashMap<PathBuf, Option<PathBuf>>,
    /// Counts the `place` reads started: only the last one's answer counts.
    place_read: u64,
    /// While a load replays: the last directory its tool calls named, followed once it ends.
    replayed: Option<PathBuf>,
    pub model: ChatModel,
    pub(super) handle: AgentHandle,
    pub(super) input: Entity<TextareaState>,
    /// The `@` menu over the prompt box.
    pub(super) mentions: Entity<Mentions>,
    /// Sent during a turn to an agent that cannot steer: they go out when it ends.
    pub(super) queued: Vec<Message>,
    /// Shows the queued messages list while the pointer rests on the bar or after clicking it.
    pub(super) queue_hover: Entity<crate::hover::Hover<()>>,
    pub(super) queue_pinned: bool,
    /// The message of a session that is starting; it goes out once the session exists.
    first: Option<Message>,
    /// Where the answer to the waiting script card goes; a stop drops it.
    pub(super) script_reply: Option<smol::channel::Sender<ScriptChoice>>,
    /// The worktree's setup has not ended: the agent starts after it.
    pub preparing: bool,
    /// Model and mode changes in flight: the first message waits for them.
    settling: usize,
    /// A history resume or restore is replaying: not a turn, whatever the state says.
    loading: bool,
    /// Restored from the last run and not loaded yet: it loads when shown or prompted (each load
    /// runs an agent process, too many for every saved session at once).
    pub(crate) unloaded: bool,
    /// An extension's prompt to an unloaded session: it goes out once the load ends.
    pub(super) after_load: Option<String>,
    /// The comments `after_load` carries: they leave the session once it is sent.
    after_load_comments: Option<Vec<ReviewComment>>,
    /// Runs with a 1M context window: loads carry `context_meta`.
    pub(crate) long_context: bool,
    /// A new context size reloaded the session: take the options the agent reports again.
    pub(super) retake: bool,
    /// Queued messages going back to the prompt box at the next frame (which has the window).
    pub(super) unsent: Option<Message>,
    /// The `/` menu's selected row, its scroll, and whether Esc closed it.
    pub(super) menu_ix: usize,
    pub(super) menu_scroll: ScrollHandle,
    pub(super) menu_closed: bool,
    /// The sent message ↑ put back in the prompt box, by its place among those sent.
    pub(super) recalled: Option<usize>,
    /// The mention messages sent from this box, as typed, each with how many agent messages
    /// were sent before it.
    pub(super) sent_mentions: Vec<(usize, String)>,
    pub(super) registry: WeakEntity<AgentRegistry>,
    /// Per `Agent`/`Thought` row.
    pub(super) texts: HashMap<usize, Markdown>,
    /// Per subagent and `said` entry, its Markdown.
    pub(super) sub_texts: HashMap<(String, usize), Markdown>,
    /// Per `Tool` row.
    pub(super) diffs: HashMap<usize, Vec<DiffView>>,
    /// What each row's `diffs` were built from: see `diff_key`.
    diff_keys: HashMap<usize, u64>,
    /// Per waiting `Permission` card, by request id.
    pub(super) card_diffs: HashMap<u64, Vec<DiffView>>,
    /// The file of a waiting card's diff the pager shows, by request id.
    pub(super) diff_page: HashMap<u64, usize>,
    pub(super) open_thoughts: HashSet<usize>,
    /// How the steps show (`conversation.processing`).
    pub(super) processing: Processing,
    /// The `Tool` rows unfolded to their output.
    pub(super) open_steps: HashSet<usize>,
    /// The unfolded runs of steps of the grouped mode, by their first row.
    pub(super) open_groups: HashSet<usize>,
    /// While a turn runs: when it started, the status line's tick period and its timer.
    pub(super) turn: Option<(Instant, Duration, Task<()>)>,
    /// Between turns, while a subagent left in the background runs: its time's timer.
    background: Option<Task<()>>,
    /// The working glyph of its subagents' rows and cards: see `Spinning`.
    pub(super) spinning: Entity<crate::sidebar::Spinning>,
    /// When the state last changed; `None` until the first change (a restored session).
    pub since: Option<Instant>,
    /// Per waiting `Question` card, by request id, made when it first draws.
    pub(super) questions: HashMap<u64, QuestionForm>,
    pub(super) scroller: Entity<MessageScrollerState>,
    /// How much of the list the pinned stack covered at the last paint; 0 while nothing waits.
    pub(super) waiting_height: Pixels,
    /// Where the words of each waiting card are scrolled to, oldest first.
    pub(super) card_scroll: Vec<ScrollHandle>,
    /// The transcript's height at the last paint: how much room the waiting cards have.
    pub(super) transcript_height: Pixels,
    /// The pane's height at the last paint.
    pub(super) pane_height: Pixels,
    /// The pane's width last frame: whether its prompt panels fit.
    pub(super) prompt_width: Pixels,
    /// What the pills of the prompt box open: the permission mode's panel, and the one of the
    /// model, the effort and the context size.
    pub(super) mode_panel: Entity<Choices>,
    pub(super) model_panel: Entity<Choices>,
    /// The subagent whose drawer is open; `None`: `main`.
    pub(crate) drawer: Option<String>,
    /// The agent list's keyboard row (0 is `main`) while it has the keys; `None`: the prompt.
    pub(super) agent_cursor: Option<usize>,
    pub(super) agent_scroll: ScrollHandle,
    pub(super) drawer_scroll: ScrollHandle,
    /// Pending while streamed text waits for `STREAM_FLUSH`.
    flush: Option<Task<()>>,
    /// Claude Code on this conversation, drawn in the chat's place; the chat is closed meanwhile.
    pub(super) terminal: Option<(Entity<TerminalView>, Subscription)>,
    /// Review's comments on this session's changes, not yet sent.
    pub review_comments: Vec<ReviewComment>,
    /// The pull request this session opened, and the state of its watch.
    pub pr: Option<wai_settings::PullRequest>,
    /// The id of the session that opened this one with `open_session`.
    pub opened_by: Option<String>,
    /// An agent asked for Done: it comes when the turn ends. Not saved.
    pub(crate) settle_at_end: bool,
    /// R-15: the sidebar shows this session's subagent rows, and its idle ones under the fold.
    /// Neither is saved.
    pub(crate) subagents_open: bool,
    pub(crate) idle_open: bool,
    /// One timer per Running subagent, by id, with the `last_event` it waits out: it sends
    /// `SubagentsChanged` once the subagent has been silent for `IDLE_AFTER`.
    sub_timers: HashMap<String, (Instant, Task<()>)>,
    /// The sidebar's detail and age of each subagent with a row, a view each.
    pub(crate) sub_lines: HashMap<String, Entity<crate::sidebar::SubagentLine>>,
    /// The session's repository, once its folder is known to be in one.
    pub(crate) source_control: Option<Entity<crate::source_control::SourceControl>>,
    pub(super) _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ChatEvent> for ChatSession {}

impl ChatSession {
    pub(crate) fn prompt_typed(&self, cx: &App) -> bool {
        !self.input.read(cx).value().is_empty()
    }

    pub fn new(
        agent: String,
        started: SessionStarted,
        cwd: PathBuf,
        handle: AgentHandle,
        registry: WeakEntity<AgentRegistry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextareaState::new(window, cx)
                // 24 px a line: 168 at most, then it scrolls.
                .auto_grow(1, 7)
                .placeholder(format!(
                    "Steer {}, or type / for commands and @ for files",
                    wai_settings::agent_label(&agent)
                ));
            input.set_submit_on_enter(true, cx);
            input
        });
        let (header_hover, header_hover_sub) = super::header::new_hover(cx);
        // The workspace focuses it (`focus`) when its pane is the focused one.
        let subscriptions = vec![
            header_hover_sub,
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                match event {
                    // Shift+Enter inserted a newline already.
                    InputEvent::PressEnter { shift: false, .. } => this.send(window, cx),
                    // The `/` menu opens again, at its top.
                    InputEvent::Change => {
                        (this.menu_ix, this.menu_closed) = (0, false);
                        this.mentions.update(cx, |m, cx| m.changed(&this.cwd, cx));
                        // Typing is back in the prompt, out of the agent list.
                        this.agent_cursor = None;
                        super::composer::set_typing(cx.entity_id(), this.prompt_typed(cx), cx);
                        cx.notify();
                    }
                    _ => {}
                }
            }),
        ];
        let mentions = cx.new(|_| Mentions::new(input.clone()));
        let mut this = Self {
            owner: None,
            gh: None,
            placeholder: String::new(),
            in_split: false,
            in_front: true,
            summary_open: false,
            review_open: false,
            subagents_line: false,
            header_hover,
            header_rename: None,
            browser_token: crate::browser::token(),
            model: ChatModel::default(),
            agent,
            bound: if started.id.is_empty() {
                0
            } else {
                next_binding()
            },
            id: started.id,
            cwd,
            head: None,
            place: None,
            roots: HashMap::new(),
            place_read: 0,
            replayed: None,
            handle,
            input,
            mentions,
            queued: Vec::new(),
            queue_hover: cx.new(|_| {
                crate::hover::Hover::new(crate::hover::Waits {
                    open: 200,
                    next: 70,
                    close: 260,
                })
            }),
            queue_pinned: false,
            first: None,
            settling: 0,
            script_reply: None,
            preparing: false,
            loading: false,
            unloaded: false,
            after_load: None,
            after_load_comments: None,
            long_context: false,
            retake: false,
            unsent: None,
            menu_ix: 0,
            menu_scroll: ScrollHandle::new(),
            menu_closed: false,
            recalled: None,
            sent_mentions: Vec::new(),
            registry,
            texts: HashMap::new(),
            sub_texts: HashMap::new(),
            diffs: HashMap::new(),
            diff_keys: HashMap::new(),
            card_diffs: HashMap::new(),
            diff_page: HashMap::new(),
            open_thoughts: HashSet::new(),
            processing: Processing::default(),
            open_steps: HashSet::new(),
            open_groups: HashSet::new(),
            turn: None,
            background: None,
            spinning: cx.new(|_| crate::sidebar::Spinning),
            since: None,
            questions: HashMap::new(),
            scroller: cx.new(|cx| MessageScrollerState::new(0, cx)),
            waiting_height: px(0.),
            card_scroll: Vec::new(),
            transcript_height: px(0.),
            pane_height: px(0.),
            prompt_width: px(0.),
            mode_panel: Choices::new(
                ("bar-mode", Kind::Mode),
                Self::mode_choice,
                |this, _, value, _, cx| this.choose_mode(value, cx),
                Self::focus,
                window,
                cx,
            ),
            model_panel: Choices::new(
                ("bar-model", Kind::Model),
                Self::model_choices,
                Self::choose,
                Self::focus,
                window,
                cx,
            ),
            drawer: None,
            agent_cursor: None,
            agent_scroll: ScrollHandle::new(),
            drawer_scroll: ScrollHandle::new(),
            flush: None,
            terminal: None,
            review_comments: Vec::new(),
            pr: None,
            opened_by: None,
            settle_at_end: false,
            subagents_open: false,
            idle_open: false,
            sub_timers: HashMap::new(),
            sub_lines: HashMap::new(),
            source_control: None,
            _subscriptions: subscriptions,
        };
        this.model.modes = started.modes;
        this.model.current_mode = started.current_mode;
        this.model.config = started.config;
        this
    }

    /// A chat for a session that has not started: it shows `message` at once and prompts it when
    /// `started` gives the session its id.
    #[allow(clippy::too_many_arguments)]
    pub fn pending(
        agent: String,
        cwd: PathBuf,
        handle: AgentHandle,
        registry: WeakEntity<AgentRegistry>,
        message: Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let none = SessionStarted {
            id: String::new(),
            modes: Vec::new(),
            current_mode: None,
            config: Vec::new(),
        };
        let mut this = Self::new(agent, none, cwd, handle, registry, window, cx);
        let ix = this.update_model(cx, |m| m.push_user(message.text()));
        this.first = Some(message);
        this.sync_rows(Some(ix), cx);
        this
    }

    /// Whether the agent has not given this session an id yet.
    pub fn is_starting(&self) -> bool {
        self.id.is_empty()
    }

    pub fn set_comments(&mut self, comments: Vec<ReviewComment>, cx: &mut Context<Self>) {
        self.review_comments = comments;
        cx.emit(ChatEvent::CommentsChanged);
        cx.notify();
    }

    /// Links, updates or drops the session's pull request; Source Control and the workspace
    /// (which saves it) follow.
    pub fn set_pr(&mut self, pr: Option<wai_settings::PullRequest>, cx: &mut Context<Self>) {
        if let Some(sc) = &self.source_control {
            sc.update(cx, |sc, cx| {
                sc.pr = pr.clone();
                cx.notify();
            });
        }
        self.pr = pr;
        cx.emit(ChatEvent::PrChanged);
        cx.notify();
    }

    /// Whether the session can take Review's message now: not while it starts or loads, waits on
    /// an approval or a question, is in error or runs in the terminal.
    pub fn can_send_comments(&self) -> bool {
        !self.is_starting()
            && !self.loading
            && self.terminal.is_none()
            && matches!(self.model.state, TurnState::Idle | TurnState::Working)
    }

    /// Sends the comments as one message, as the composer would (`deliver`), and takes them from
    /// the session at once, so a second call finds none. An unloaded session loads first and
    /// keeps the comments until the message goes out after the load. `false`: nothing to send, or
    /// the session cannot take it.
    pub fn send_comments(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.review_comments.is_empty() || !self.can_send_comments() {
            return false;
        }
        let text = crate::review::diff::message(&self.review_comments);
        if !self.unloaded {
            self.review_comments.clear();
            cx.emit(ChatEvent::CommentsChanged);
            self.deliver(Message::new(text), cx);
            return true;
        }
        self.after_load = Some(text);
        self.after_load_comments = Some(self.review_comments.clone());
        self.load_restored(window, cx);
        if !self.loading {
            // No agent to load it: nothing will send the message.
            self.after_load = None;
            self.after_load_comments = None;
            return false;
        }
        true
    }

    /// Adds a step line to the transcript; `end_step` closes it.
    pub fn step(&mut self, title: String, cx: &mut Context<Self>) -> usize {
        let ix = self.update_model(cx, |m| m.push_step(title));
        self.sync_rows(Some(ix), cx);
        cx.notify();
        ix
    }

    pub fn end_step(&mut self, ix: usize, title: String, failed: bool, cx: &mut Context<Self>) {
        self.update_model(cx, |m| m.end_step(ix, title, failed));
        self.sync_rows(Some(ix), cx);
        cx.notify();
    }

    /// Opens the prepare group of worktree `name`; its row.
    pub fn prepare(&mut self, name: String, cx: &mut Context<Self>) -> usize {
        let ix = self.update_model(cx, |m| m.push_prepare(name));
        self.sync_rows(Some(ix), cx);
        cx.notify();
        ix
    }

    /// Adds a step to group `ix`; its position.
    pub fn prepare_step(&mut self, ix: usize, step: PrepStep, cx: &mut Context<Self>) -> usize {
        let k = self.update_model(cx, |m| m.push_prep_step(ix, step));
        cx.notify();
        k
    }

    pub fn set_prepare_step(
        &mut self,
        ix: usize,
        k: usize,
        step: PrepStep,
        cx: &mut Context<Self>,
    ) {
        self.update_model(cx, |m| m.set_prep_step(ix, k, step));
        cx.notify();
    }

    /// Shows the script card; the choice goes to `reply`.
    pub fn ask_script(
        &mut self,
        ask: ScriptAsk,
        reply: smol::channel::Sender<ScriptChoice>,
        cx: &mut Context<Self>,
    ) {
        self.script_reply = Some(reply);
        self.update_model(cx, |m| m.ask_script(ask));
        cx.notify();
    }

    /// The card's button: sends the choice and closes the card.
    pub fn answer_script(&mut self, choice: ScriptChoice, cx: &mut Context<Self>) {
        let label = match choice {
            ScriptChoice::RunOnce => "Run once",
            ScriptChoice::Always => "Always run this command",
            ScriptChoice::DontRun => "Don't run",
        };
        if let Some(reply) = self.script_reply.take() {
            reply.try_send(choice).ok();
        }
        let ix = self.update_model(cx, |m| {
            m.answer_script(label);
            m.items.len() - 1
        });
        self.sync_rows(Some(ix), cx);
        cx.notify();
    }

    /// The agent started the session: it takes the id, modes and options (its first message goes
    /// out with `send_first`).
    pub fn started(&mut self, started: SessionStarted, cx: &mut Context<Self>) {
        self.id = started.id.clone();
        self.bound = next_binding();
        self.take_started(started);
        cx.emit(ChatEvent::Bound);
        cx.notify();
    }

    /// Another open session holds this id now: the turn ends here and Restart shows.
    pub fn lose_id(&mut self, cx: &mut Context<Self>) {
        self.update_model(cx, |m| {
            m.wind_down();
            m.state = TurnState::Error(REUSED.into());
            m.notice(REUSED.into(), NoticeKind::Error);
        });
        self.sync_rows(None, cx);
        self.release_queue(false, cx);
        cx.notify();
    }

    /// Sends the first message (its bubble is already in the list), once the picked model and
    /// mode are in place.
    pub fn send_first(&mut self, cx: &mut Context<Self>) {
        if self.settling > 0 || self.id.is_empty() {
            return;
        }
        if let Some(message) = self.first.take() {
            let blocks = self.blocks(&message, cx);
            self.handle.prompt(self.id.clone(), blocks);
        }
    }

    /// Takes the first message back, so no mode or option change sends it as it settles.
    pub(crate) fn hold_first(&mut self) -> Option<Message> {
        self.first.take()
    }

    /// Whether the mode and option changes asked of the agent have all been answered.
    pub(crate) fn mode_settled(&self) -> bool {
        self.settling == 0
    }

    /// Puts back the message `hold_first` took, and sends it.
    pub(crate) fn release_first(&mut self, first: Option<Message>, cx: &mut Context<Self>) {
        self.first = first;
        self.send_first(cx);
    }

    /// What the user typed here while the session started, then the messages queued, a blank
    /// line apart: it goes back to the draft.
    pub fn leftover(&self, cx: &App) -> Message {
        let typed = self.input.read(cx).content();
        joined(std::iter::once(typed).chain(self.queued.iter().cloned()))
    }

    /// Sends `text` as a prompt once the picked model and mode are in place (an extension's
    /// `sessions/open` with `send`). `false` when the session is not idle or `text` is empty.
    pub fn send_settled(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let text = text.trim();
        if self.model.state != TurnState::Idle || text.is_empty() {
            return false;
        }
        let ix = self.update_model(cx, |m| m.push_user(text));
        self.first = Some(Message::new(text.to_string()));
        self.sync_rows(Some(ix), cx);
        self.send_first(cx);
        cx.notify();
        true
    }

    /// Takes what a started or loaded session reports, unless the pane already has it (a
    /// history row learns its modes and options here).
    fn take_started(&mut self, started: SessionStarted) {
        if self.model.modes.is_empty() {
            self.model.modes = started.modes;
            self.model.current_mode = started.current_mode;
        }
        if self.model.config.is_empty() || std::mem::take(&mut self.retake) {
            self.model.config = started.config;
        }
    }

    /// Sets a config option of this session only; an error puts the old value back.
    pub(crate) fn set_option(&mut self, option: &str, value: String, cx: &mut Context<Self>) {
        let Some(found) = self.model.config.iter_mut().find(|o| o.id == option) else {
            return;
        };
        if found.current == value {
            return;
        }
        let previous = std::mem::replace(&mut found.current, value.clone());
        let name = found.name.clone();
        let (handle, id, option) = (self.handle.clone(), self.id.clone(), option.to_string());
        self.settling += 1;
        cx.spawn(async move |this, cx| {
            let set = handle.set_config(id, option.clone(), value).await;
            this.update(cx, |this, cx| {
                this.settling -= 1;
                match set {
                    Ok(options) => this.model.config = options,
                    Err(e) => {
                        if let Some(o) = this.model.config.iter_mut().find(|o| o.id == option) {
                            o.current = previous;
                        }
                        this.model
                            .notice(format!("Could not switch {name}: {e}"), NoticeKind::Error);
                        this.sync_rows(None, cx);
                    }
                }
                this.send_first(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The default model of a brand-new session: the agent's own when it no longer offers it.
    pub fn apply_default_model(&mut self, model: &str, cx: &mut Context<Self>) {
        let Some(option) = (self.model.config.iter())
            .find(|o| o.category == ConfigCategory::Model)
            .cloned()
        else {
            return;
        };
        if option.values.iter().any(|v| v.id == model) {
            return self.set_option(&option.id, model.to_string(), cx);
        }
        let current = (option.values.iter())
            .find(|v| v.id == option.current)
            .map_or(&option.current, |v| &v.name);
        let label = wai_settings::agent_label(&self.agent);
        let text = format!("{label} no longer offers the model {model}; using {current}.");
        self.update_model(cx, |m| m.notice(text, NoticeKind::Info));
        self.sync_rows(None, cx);
    }

    /// Shows the steps as `processing` says, from now on and for the rows already there.
    pub fn set_processing(&mut self, processing: Processing, cx: &mut Context<Self>) {
        if self.processing == processing {
            return;
        }
        self.processing = processing;
        self.remeasure(0..self.model.items.len(), cx);
        cx.notify();
    }

    /// Rows `rows` changed height.
    pub(super) fn remeasure(&mut self, rows: std::ops::Range<usize>, cx: &mut Context<Self>) {
        self.scroller.update(cx, |list, cx| {
            let known = list.item_count();
            list.remeasure_items(rows.start.min(known)..rows.end.min(known), cx);
        });
    }

    /// Records the pinned stack's height: the list's bottom inset follows it.
    pub(super) fn set_waiting_height(&mut self, height: Pixels, cx: &mut Context<Self>) {
        if self.waiting_height == height {
            return;
        }
        self.waiting_height = height;
        let last = self.model.items.len();
        let following = self.scroller.read(cx).is_following_tail();
        self.remeasure(last.saturating_sub(1)..last, cx);
        if following {
            self.scroller.update(cx, |list, cx| list.scroll_to_end(cx));
        }
        cx.notify();
    }

    /// In the terminal: idle, as the pty can't tell.
    pub fn status(&self) -> &TurnState {
        match self.terminal {
            Some(_) => &TurnState::Idle,
            None => &self.model.state,
        }
    }

    /// Puts the caret in the prompt box, or in the terminal.
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.terminal {
            Some((terminal, _)) => terminal.update(cx, |t, cx| t.activate(window, cx)),
            None => self.input.update(cx, |input, cx| input.focus(window, cx)),
        }
    }

    /// What a queued prompt put back in the prompt box: still unsent, or already in the box.
    #[cfg(all(test, unix))]
    pub(crate) fn unsent_text(&self, cx: &App) -> Option<String> {
        let text = match &self.unsent {
            Some(m) => m.text().to_string(),
            None => self.draft(cx),
        };
        (!text.is_empty()).then_some(text)
    }

    /// A history resume or restore is replaying.
    pub(crate) fn is_loading(&self) -> bool {
        self.loading
    }

    #[cfg(test)]
    pub(crate) fn set_loading(&mut self, loading: bool) {
        self.loading = loading;
    }

    #[cfg(test)]
    pub(crate) fn queued_texts(&self) -> Vec<String> {
        self.queued.iter().map(|m| m.text().to_string()).collect()
    }

    /// Whether a turn is running or waits on the user.
    pub fn busy(&self) -> bool {
        self.terminal.is_none()
            && !self.loading
            && matches!(self.model.state, TurnState::Working | TurnState::NeedsYou)
    }

    /// Shows Claude Code on this conversation in the chat's place. The shell starts now, so it
    /// runs even while no pane shows the session.
    /// Without `resume` Claude Code has no conversation of the id yet: it starts one under it.
    pub(crate) fn open_terminal(
        &mut self,
        shell: Option<String>,
        resume: bool,
        cx: &mut Context<Self>,
    ) {
        let terminal = cx.new(|cx| TerminalView::new(shell, self.cwd.clone(), cx));
        // The chat's MCP servers, as `load` gives them.
        let mut mcp = (self.registry.upgrade())
            .map(|r| r.read(cx).mcp_servers())
            .unwrap_or_default();
        crate::browser::with_browser(&mut mcp, &self.browser_token, cx);
        crate::agent_tools::with_tools(&mut mcp, &self.browser_token, cx);
        let dir = crate::workspace::mcp_config_dir();
        let config = (!mcp.is_empty())
            .then(|| crate::workspace::write_mcp_config(&dir, &self.id, &mcp))
            .transpose()
            .unwrap_or_else(|e| {
                eprintln!("wai: the terminal's MCP servers cannot be written: {e}");
                None
            });
        let command =
            crate::workspace::claude_command(&self.cwd, &self.id, resume, config.as_deref()) + "\r";
        terminal.update(cx, |t, cx| {
            t.ensure_started(cx);
            t.type_text(&command, cx);
        });
        let exited = cx.subscribe(&terminal, |_, _, _: &TerminalExited, cx| {
            cx.emit(ChatEvent::ContinueInChat)
        });
        self.terminal = Some((terminal, exited));
        // The terminal takes over a restored session never shown: "Continue in chat" loads it.
        self.unloaded = false;
        cx.notify();
    }

    /// Ends the terminal's shell (and Claude in it) without asking for the chat. Whether there
    /// was one.
    pub(crate) fn take_terminal(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((terminal, exited)) = self.terminal.take() else {
            return false;
        };
        drop(exited);
        terminal.update(cx, |t, _| t.stop());
        cx.notify();
        true
    }

    pub fn in_terminal(&self) -> bool {
        self.terminal.is_some()
    }

    pub(crate) fn terminal_view(&self) -> Option<&Entity<TerminalView>> {
        self.terminal.as_ref().map(|(terminal, _)| terminal)
    }

    /// Cancels a running turn: a closed session must not keep working out of sight.
    pub fn stop(&self) {
        if matches!(self.model.state, TurnState::Working | TurnState::NeedsYou) {
            self.handle.cancel(self.id.clone());
        }
    }

    /// Cancels one subagent. Nothing changes until the agent reports it stopped.
    pub fn stop_subagent(&self, id: &str) {
        if self.model.stoppable(id) {
            self.handle.cancel(id.into());
        }
    }

    pub fn handle_event(&mut self, ev: &SessionEvent, cx: &mut Context<Self>) {
        let rows = self.model.items.len();
        if let SessionEvent::SubagentSaid { id, .. } = ev {
            self.update_model(cx, |m| m.apply(ev));
            // Only an open drawer shows it: a closed one wakes nothing.
            if self.drawer.as_deref() == Some(id.as_str()) {
                self.schedule_flush(cx);
            }
            return;
        }
        if let SessionEvent::Usage {
            rate_limit: Some(v),
            ..
        } = ev
            && let Some(r) = crate::usage::rate_limit(v)
        {
            cx.emit(ChatEvent::RateLimit(r));
        }
        let Some(ix) = self.update_model(cx, |m| m.apply(ev)) else {
            return cx.notify(); // header: title, usage, mode
        };
        cx.emit(ChatEvent::ItemsChanged(ix));
        let located = match ev {
            SessionEvent::ToolCall(_) => true,
            SessionEvent::ToolCallUpdate(p) => p.locations.is_some(),
            _ => false,
        };
        if located && let Some(ChatItem::Tool(t)) = self.model.items.get(ix) {
            let path = t.locations.last().map(|l| l.path.clone());
            if let (None, Some(path)) = (&t.subagent, path) {
                self.follow(&path, cx);
            }
        }
        // A growing message takes its text on the next flush, which also repaints it.
        if ix < rows
            && matches!(
                ev,
                SessionEvent::AgentText(_) | SessionEvent::AgentThought(_)
            )
        {
            return self.schedule_flush(cx);
        }
        // R34: before the agent can write, note which of its files exist.
        self.model.note_files(ix, &self.cwd);
        self.sync_row(ix, cx);
        self.sync_rows(Some(ix), cx);
        // An edit that reached the disk leaves its run of steps: the rows around it follow.
        if self.processing == Processing::Grouped {
            let around = |item: &ChatItem| item.is_step() || item.is_edit();
            if around(&self.model.items[ix]) {
                self.remeasure(self.model.run(ix, around), cx);
            }
        }
        cx.notify();
    }

    pub fn handle_permission(&mut self, req: PermissionRequest, cx: &mut Context<Self>) {
        let diffs = self.permission_diffs(&req);
        self.card_diffs.insert(req.id, diffs);
        let id = req.id;
        self.update_model(cx, |m| m.on_permission(req));
        cx.emit(ChatEvent::PermissionAsked(id));
        cx.notify();
    }

    /// The files `request` wants to edit, by name, and how many lines: "`a.rs`, `b.rs`: +12 −3".
    /// None when it edits none.
    pub(crate) fn asked_edit(&self, request: &PermissionRequest) -> Option<String> {
        let name = |path: &Path| {
            let name = path.file_name().unwrap_or(path.as_os_str());
            format!("`{}`", name.to_string_lossy())
        };
        let views = self
            .card_diffs
            .get(&request.id)
            .map_or(&[][..], Vec::as_slice);
        let tool = self.model.items.iter().rev().find_map(|item| match item {
            ChatItem::Tool(t) if t.id == request.tool_call_id => Some(&t.diffs),
            _ => None,
        });
        let mut names: Vec<_> = match views.is_empty() {
            false => views.iter().map(|v| name(v.path())).collect(),
            true => (tool.into_iter().flatten().chain(&request.diff))
                .map(|d| name(&d.path))
                .collect(),
        };
        // A file edited twice in the call is one.
        let mut seen = HashSet::new();
        names.retain(|name| seen.insert(name.clone()));
        let files = match names.len() {
            0 => return None,
            1..=3 => names.join(", "),
            n => format!("{} and {} more", names[..2].join(", "), n - 2),
        };
        let (added, removed) =
            (views.iter().map(DiffView::counts)).fold((0, 0), |sum, n| (sum.0 + n.0, sum.1 + n.1));
        Some(match (added, removed) {
            (0, 0) => files,
            (added, 0) => format!("{files}: +{added}"),
            (0, removed) => format!("{files}: −{removed}"),
            (added, removed) => format!("{files}: +{added} −{removed}"),
        })
    }

    /// Resolutions reach every session of the agent; the model ignores ids it does not hold.
    pub fn handle_permission_resolved(&mut self, id: u64, cx: &mut Context<Self>) {
        let before = self.waiting_cards();
        self.update_model(cx, |m| m.on_permission_resolved(id));
        self.report_resolved(before, cx);
        self.card_diffs.remove(&id);
        self.diff_page.remove(&id);
        self.sync_rows(None, cx);
        cx.notify();
    }

    pub fn handle_question(&mut self, req: QuestionRequest, cx: &mut Context<Self>) {
        let id = req.id;
        self.update_model(cx, |m| m.on_question(req));
        cx.emit(ChatEvent::QuestionAsked(id));
        cx.notify();
    }

    /// The agent's form had a field wai cannot show; wai-agent already declined it.
    pub fn handle_question_unsupported(&mut self, cx: &mut Context<Self>) {
        self.update_model(cx, |m| {
            m.notice(UNSUPPORTED_QUESTION.into(), NoticeKind::Info)
        });
        self.sync_rows(None, cx);
        cx.notify();
    }

    /// Like permissions, resolutions reach every session of the agent.
    pub fn handle_question_resolved(&mut self, id: u64, cx: &mut Context<Self>) {
        let before = self.waiting_cards();
        self.update_model(cx, |m| m.on_question_resolved(id));
        self.report_resolved(before, cx);
        self.questions.remove(&id);
        self.sync_rows(None, cx);
        cx.notify();
    }

    pub fn handle_turn_ended(&mut self, reason: &StopReason, cx: &mut Context<Self>) {
        let agent = self.agent.clone();
        self.update_model(cx, |m| {
            m.on_turn_ended(reason);
            if matches!(reason, StopReason::Other(r) if r == "auth_required") {
                m.on_auth_required(&agent);
            }
        });
        self.sync_rows(None, cx);
        self.reread_branch(cx);
        cx.emit(ChatEvent::TurnEnded(reason.clone()));
        self.release_queue(*reason == StopReason::EndTurn, cx);
        cx.notify();
    }

    /// Sets the session's own folder head; the agent being there again drops `place`.
    pub fn set_home(&mut self, head: Option<Head>, cx: &mut Context<Self>) {
        let same = |a: &Option<Head>, b: &Head| a.as_ref().is_some_and(|a| a.root == b.root);
        if let Some(h) = &head
            && same(&self.place, h)
        {
            self.place = None;
        }
        if let Some(h) = &head
            && self.source_control.is_none()
        {
            let root = h.root.clone();
            let owner = self.owner.clone();
            let agent = self.agent.clone();
            let gh = self.gh.clone();
            let pr = self.pr.clone();
            let sc = cx.new(|_| {
                let mut sc = crate::source_control::SourceControl::new(root);
                sc.owner = owner;
                sc.gh = gh;
                sc.pr = pr;
                sc.agent = agent;
                sc
            });
            sc.update(cx, |sc, cx| sc.refresh(cx));
            // A change of status redraws the inspector, which draws it. The branch it read, when it
            // is a new one, is the message box's too: the two are on the same screen.
            let mut read = None;
            self._subscriptions
                .push(cx.observe(&sc, move |this, sc, cx| {
                    let sc = sc.read(cx);
                    let branch = sc.status.as_ref().map(|s| s.branch.clone());
                    if branch != read
                        && let Some(home) = this.head.as_mut().filter(|h| h.root == sc.root)
                    {
                        home.branch = branch.clone().flatten();
                    }
                    read = branch;
                    cx.notify();
                }));
            self.source_control = Some(sc);
        }
        self.head = head;
        cx.notify();
    }

    /// The agent touched `path`: the strip moves to that file's repository and worktree.
    fn follow(&mut self, path: &Path, cx: &mut Context<Self>) {
        let path = self.cwd.join(path);
        let dir = match path.is_dir() {
            true => Some(path.as_path()),
            false => path.parent(),
        };
        let Some(dir) = dir.map(Path::to_path_buf) else {
            return;
        };
        if self.loading {
            self.replayed = Some(dir);
            return;
        }
        let current = self.place.as_ref().or(self.head.as_ref()).map(|h| &h.root);
        match self.roots.get(&dir) {
            Some(None) => return,
            Some(Some(root)) if Some(root) == current => {
                self.place_read += 1;
                return;
            }
            _ => {}
        }
        self.place_read += 1;
        let n = self.place_read;
        let found = cx.background_spawn({
            let dir = dir.clone();
            async move { crate::git::head(&dir) }
        });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            this.update(cx, |this, cx| {
                this.roots
                    .insert(dir, found.as_ref().map(|h| h.root.clone()));
                let Some(found) = found.filter(|_| n == this.place_read) else {
                    return;
                };
                match this.head.as_ref().is_some_and(|h| h.root == found.root) {
                    true => {
                        this.place = None;
                        this.head = Some(found);
                    }
                    false => this.place = Some(found),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A turn ended, or Git moved: the branch may have changed; read it again where the agent works.
    pub(crate) fn reread_branch(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self
            .place
            .as_ref()
            .or(self.head.as_ref())
            .map(|h| h.root.clone())
        else {
            return;
        };
        let found = cx.background_spawn(async move { crate::git::head(&root) });
        cx.spawn(async move |this, cx| {
            let Some(found) = found.await else { return };
            this.update(cx, |this, cx| {
                for slot in [&mut this.place, &mut this.head] {
                    if slot.as_ref().is_some_and(|h| h.root == found.root) {
                        *slot = Some(found.clone());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The agent process died: every session on it shows the error and a Restart button.
    pub fn handle_agent_exited(&mut self, error: &str, cx: &mut Context<Self>) {
        let before = self.waiting_cards();
        self.update_model(cx, |m| m.on_exited(Some(error)));
        self.report_resolved(before, cx);
        self.sync_rows(None, cx);
        self.release_queue(false, cx);
        cx.notify();
    }

    /// The user's name for the session (`None`: the agent's title again). Never sent to the
    /// agent.
    pub fn rename(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        self.model.name = name;
        cx.emit(ChatEvent::TitleChanged);
        cx.notify();
    }

    /// When the running turn started, for the sidebar.
    pub fn turn_started(&self) -> Option<Instant> {
        self.turn.as_ref().map(|(at, ..)| *at)
    }

    /// Whether its pane is `composer::narrow`, as the last frame measured it.
    pub(super) fn narrow(&self) -> bool {
        super::composer::narrow(self.prompt_width)
    }

    /// The waiting cards: whether each is a question, and its id.
    fn waiting_cards(&self) -> Vec<(bool, u64)> {
        let cards = self.model.waiting.iter().filter_map(|card| match card {
            ChatItem::Permission { request, .. } => Some((false, request.id)),
            ChatItem::Question { request, .. } => Some((true, request.id)),
            _ => None,
        });
        cards.collect()
    }

    /// Reports the cards of `before` that no longer wait as resolved by the agent.
    fn report_resolved(&self, before: Vec<(bool, u64)>, cx: &mut Context<Self>) {
        let now = self.waiting_cards();
        for (question, id) in before.into_iter().filter(|card| !now.contains(card)) {
            cx.emit(match question {
                false => ChatEvent::PermissionAnswered { id, option: None },
                true => ChatEvent::QuestionAnswered {
                    id,
                    answer: "cancel",
                },
            });
        }
    }

    /// Runs `f` on the model and reports state and title changes.
    pub(crate) fn update_model<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut ChatModel) -> R,
    ) -> R {
        self.model.now = cx.background_executor().now();
        let (state, title) = (self.model.state.clone(), self.model.title.clone());
        let rows = (self.model.items.len(), self.model.waiting.len());
        let rev = self.model.lifecycle_rev;
        let subagents = self.subagent_rows(cx);
        let last = self.model.subagent_events;
        let result = f(&mut self.model);
        // A subagent spoke or ran a tool: its row's own view repaints, not the sidebar around it.
        if self.model.subagent_events != last {
            for line in self.sub_lines.values() {
                line.update(cx, |_, cx| cx.notify());
            }
        }
        if self.subagent_rows(cx) != subagents {
            self.sync_sub_lines(cx);
            self.sync_clock(cx);
            cx.emit(ChatEvent::SubagentsChanged);
        }
        self.sync_idle_timers(cx);
        // New rows, and the waiting cards after them, which move as rows join.
        let (items, waiting) = (self.model.items.len(), self.model.waiting.len());
        if (items, waiting) != rows {
            for ix in rows.0.min(items)..items + waiting {
                cx.emit(ChatEvent::ItemsChanged(ix));
            }
        }
        // A request for the user wakes it; `load` sets `Working`, so opening one never does.
        if self.model.state != state
            && matches!(self.model.state, TurnState::NeedsYou | TurnState::Error(_))
            && self.model.lifecycle != Lifecycle::Active
        {
            self.model.set_lifecycle(Lifecycle::Active);
        }
        if self.model.lifecycle_rev != rev {
            cx.emit(ChatEvent::LifecycleChanged);
        }
        if self.model.state != state {
            self.since = Some(Instant::now());
            cx.emit(ChatEvent::StateChanged);
            self.sync_clock(cx);
        }
        if self.model.title != title {
            cx.emit(ChatEvent::TitleChanged);
        }
        result
    }

    /// What a sidebar row shows of each subagent that changes its structure: its title, state and
    /// whether it is idle.
    fn subagent_rows(&self, cx: &App) -> Vec<(String, String, SubagentState, bool)> {
        let now = cx.background_executor().now();
        let all = self.model.subagents.iter();
        all.map(|s| {
            let idle = s.idle(now, IDLE_AFTER);
            (s.id.clone(), s.title.clone(), s.state, idle)
        })
        .collect()
    }

    /// The subagents whose rows the sidebar draws now: none while the rows are hidden, the idle
    /// ones only while the fold is open.
    fn shown_subagents(&self, cx: &App) -> Vec<String> {
        if !self.subagents_open {
            return Vec::new();
        }
        let now = cx.background_executor().now();
        let rows = crate::sidebar::child_rows(&self.model, now, self.idle_open);
        let sub = |row| match row {
            crate::sidebar::Child::Sub(id) => Some(id),
            _ => None,
        };
        rows.into_iter().filter_map(sub).collect()
    }

    /// Keeps one `SubagentLine` per subagent row on show: a hidden or folded row has no view and
    /// no timer.
    fn sync_sub_lines(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown_subagents(cx);
        self.sub_lines.retain(|id, _| shown.contains(id));
        let session = cx.entity();
        for id in shown {
            self.sub_lines.entry(id.clone()).or_insert_with(|| {
                cx.new(|cx| crate::sidebar::SubagentLine::new(&session, id, cx))
            });
        }
    }

    /// Shows or hides the subagent rows and the idle fold's rows; the rows' views follow.
    pub(crate) fn set_rows_open(&mut self, subagents: bool, idle: bool, cx: &mut Context<Self>) {
        (self.subagents_open, self.idle_open) = (subagents, idle);
        self.sync_sub_lines(cx);
    }

    /// Keeps one timer per Running subagent, armed for its last event; an event arms it again. A
    /// timer that wakes before the subagent is idle (its clock moved) arms itself again.
    fn sync_idle_timers(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let running: Vec<(String, Instant)> = (self.model.subagents.iter())
            .filter(|s| s.state == SubagentState::Running)
            .map(|s| (s.id.clone(), s.last_event))
            .collect();
        self.sub_timers
            .retain(|id, _| running.iter().any(|(r, _)| r == id));
        for (id, at) in running {
            if matches!(self.sub_timers.get(&id), Some((armed, _)) if *armed == at) {
                continue;
            }
            let wait = IDLE_AFTER.saturating_sub(now.saturating_duration_since(at));
            let timed = id.clone();
            let timer = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                this.update(cx, |this, cx| {
                    let now = cx.background_executor().now();
                    let idle = (this.model.subagents.iter())
                        .any(|s| s.id == timed && s.idle(now, IDLE_AFTER));
                    match idle {
                        true => {
                            this.sync_sub_lines(cx);
                            cx.emit(ChatEvent::SubagentsChanged);
                        }
                        false => {
                            this.sub_timers.remove(&timed);
                            this.sync_idle_timers(cx);
                        }
                    }
                })
                .ok();
            });
            self.sub_timers.insert(id, (at, timer));
        }
    }

    pub fn set_lifecycle(&mut self, l: Lifecycle, cx: &mut Context<Self>) {
        self.update_model(cx, |m| m.set_lifecycle(l));
        cx.notify();
    }

    /// The status line's clock: ticks at `tick_period` while a turn runs, restarting only when
    /// the period changes. Between turns it ticks once a second while a subagent runs in the
    /// background, whose time is on screen; no timer otherwise.
    fn sync_clock(&mut self, cx: &mut Context<Self>) {
        let Some(period) = tick_period(&self.model.state) else {
            self.turn = None;
            let runs = self.model.subagents.iter().any(|s| s.live());
            if runs != self.background.is_some() {
                self.background = runs.then(|| Self::ticker(Duration::from_secs(1), cx));
            }
            return;
        };
        self.background = None;
        if matches!(&self.turn, Some((_, current, _)) if *current == period) {
            return;
        }
        let started = self.turn.as_ref().map_or_else(Instant::now, |(at, ..)| *at);
        self.turn = Some((started, period, Self::ticker(period, cx)));
    }

    /// Repaints the session every `period`, on the `EPOCH` clock.
    fn ticker(period: Duration, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let now = cx.background_executor().now();
                let wait = until_next_tick(period, now.saturating_duration_since(*EPOCH));
                cx.background_executor().timer(wait).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
    }

    /// Appends new rows to the list and remeasures `changed`. A row's room depends on what the next
    /// one shows (`render::gap_after`), so the rows of the agent's turn around it go too, and the
    /// row before them.
    pub(super) fn sync_rows(&mut self, changed: Option<usize>, cx: &mut Context<Self>) {
        let rows = self.model.items.len();
        let known = self.scroller.read(cx).item_count();
        if rows > known {
            self.scroller
                .update(cx, |list, cx| list.append(rows - known, cx));
        }
        let last = known.checked_sub(1).filter(|_| rows > known);
        for ix in last.into_iter().chain(changed.filter(|ix| *ix < known)) {
            self.remeasure(self.around(ix), cx);
        }
    }

    /// Row `ix`, those of the agent's turn it is in, and the row before them.
    fn around(&self, ix: usize) -> std::ops::Range<usize> {
        let run = match self.model.items[ix].of_agent() {
            true => self.model.run(ix, ChatItem::of_agent),
            false => ix..ix + 1,
        };
        run.start.saturating_sub(1)..run.end
    }

    /// Hands streamed text to the markdown views once per `STREAM_FLUSH`: one parse and one
    /// redraw for all the tokens that arrived meanwhile. No timer runs while nothing streams.
    fn schedule_flush(&mut self, cx: &mut Context<Self>) {
        if self.flush.is_some() {
            return;
        }
        self.flush = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STREAM_FLUSH).await;
            this.update(cx, |this, cx| {
                this.flush = None;
                let rows: Vec<usize> = this.texts.keys().copied().collect();
                for ix in rows {
                    this.sync_row(ix, cx);
                }
                if this.drawer.is_some() {
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Brings every row up to date after the screenshot harness filled the transcript by hand.
    #[cfg(feature = "screenshot")]
    pub(crate) fn sync_all(&mut self, cx: &mut Context<Self>) {
        self.sync_rows(None, cx);
        for ix in 0..self.model.items.len() {
            self.sync_row(ix, cx);
        }
    }

    /// Brings a row's derived state up to date: the markdown delta, or the diffs.
    fn sync_row(&mut self, ix: usize, cx: &mut Context<Self>) {
        match &self.model.items[ix] {
            ChatItem::Agent { text } | ChatItem::Thought { text } => {
                match self.texts.get_mut(&ix) {
                    // Even an empty update marks the view changed: its row would be drawn again.
                    Some(md) if md.pushed == text.len() => {}
                    Some(md) => {
                        let delta = &text[md.pushed..];
                        md.state.update(cx, |state, cx| state.push_str(delta, cx));
                        md.pushed = text.len();
                    }
                    None => {
                        let state = cx.new(|cx| TextViewState::markdown(text, cx).selectable(true));
                        let pushed = text.len();
                        self.texts.insert(ix, Markdown { state, pushed });
                    }
                }
            }
            ChatItem::Tool(tool) => {
                // Most updates only move the status: the views stay, nothing is diffed again.
                let key = diff_key(&tool.diffs, &tool.locations);
                if self.diff_keys.insert(ix, key) != Some(key) {
                    let diffs = diff_views(&tool.diffs, &tool.locations, &self.cwd);
                    self.diffs.insert(ix, diffs);
                }
                // A subagent's answer is shown as Markdown in its drawer.
                if tool.kind == "subagent" && !tool.text.is_empty() {
                    sync_markdown(&mut self.texts, ix, &tool.text, cx);
                }
            }
            ChatItem::Permission { .. } => {}
            ChatItem::User { .. }
            | ChatItem::Steered { .. }
            | ChatItem::Question { .. }
            | ChatItem::Prepare(_)
            | ChatItem::ScriptAsk(_)
            | ChatItem::Notice { .. }
            | ChatItem::Edits { .. } => {}
        }
    }

    /// R5: the request's own diff, else the diffs of its tool call.
    fn permission_diffs(&self, request: &PermissionRequest) -> Vec<DiffView> {
        let tool = self.model.items.iter().rev().find_map(|item| match item {
            ChatItem::Tool(t) if t.id == request.tool_call_id => Some(t),
            _ => None,
        });
        let locations = tool.map_or(&[][..], |t| &t.locations[..]);
        let diffs = match &request.diff {
            Some(diff) => std::slice::from_ref(diff),
            None => tool.map_or(&[][..], |t| &t.diffs[..]),
        };
        diff_views(diffs, locations, &self.cwd)
    }

    /// Whether the agent took the answer: else it had already resolved the request.
    pub(crate) fn answer(
        &mut self,
        request: u64,
        choice: &PermissionChoice,
        cx: &mut Context<Self>,
    ) -> bool {
        let sent = self
            .handle
            .answer_permission(request, Some(choice.id.clone()));
        let option = sent.is_ok().then(|| choice.id.clone());
        self.update_model(cx, |m| match sent {
            Ok(()) => m.on_permission_answered(request, &choice.name),
            // Already resolved on the agent's side (cancelled, say).
            Err(_) => m.on_permission_resolved(request),
        });
        let taken = option.is_some();
        cx.emit(ChatEvent::PermissionAnswered {
            id: request,
            option,
        });
        self.card_diffs.remove(&request);
        self.sync_rows(None, cx);
        cx.notify();
        taken
    }

    pub(crate) fn set_mode(&mut self, mode: String, cx: &mut Context<Self>) {
        let previous = self.model.current_mode.replace(mode.clone());
        let (handle, id) = (self.handle.clone(), self.id.clone());
        self.settling += 1;
        cx.spawn(async move |this, cx| {
            let set = handle.set_mode(id, mode).await;
            this.update(cx, |this, cx| {
                this.settling -= 1;
                if let Err(e) = set {
                    this.model.current_mode = previous;
                    this.model
                        .notice(format!("Could not switch mode: {e}"), NoticeKind::Error);
                    this.sync_rows(None, cx);
                }
                this.send_first(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Respawns the agent through the registry if it died, then loads this session into an
    /// empty list: Restart after a crash, a history row, and with `restore` a session of the last
    /// run. The replay arrives as events while `load_session` is pending, so the session must
    /// already be routed.
    /// Loads a session `unloaded` by the restore, once.
    pub fn load_restored(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.unloaded) {
            self.load(true, window, cx);
        }
    }

    pub fn load(&mut self, restore: bool, window: &mut Window, cx: &mut Context<Self>) {
        let agent = self.agent.clone();
        let started = self
            .registry
            .update(cx, |r, cx| Some((r.handle(&agent, cx)?, r.mcp_servers())));
        let Ok(Some((handle, mut mcp))) = started else {
            return;
        };
        crate::browser::with_browser(&mut mcp, &self.browser_token, cx);
        crate::agent_tools::with_tools(&mut mcp, &self.browser_token, cx);
        self.handle = handle.clone();
        self.bound = next_binding();
        cx.emit(ChatEvent::Bound);
        self.model.items.clear();
        self.model.subagents.clear();
        self.model.waiting.clear();
        self.model.steering.clear();
        self.model.usage = None;
        self.texts.clear();
        self.sub_texts.clear();
        self.diffs.clear();
        self.diff_keys.clear();
        self.card_diffs.clear();
        self.open_thoughts.clear();
        self.open_steps.clear();
        self.open_groups.clear();
        self.questions.clear();
        self.drawer = None;
        self.agent_cursor = None;
        self.scroller.update(cx, |list, cx| list.reset(0, cx));
        self.update_model(cx, |m| m.state = TurnState::Working);
        // Loading is no change of the session's own: its row shows no time until one.
        self.since = None;
        self.loading = true;
        let (id, cwd, registry) = (self.id.clone(), self.cwd.clone(), self.registry.clone());
        let meta = super::context::context_meta(self.long_context);
        cx.spawn_in(window, async move |this, cx| {
            let loaded = handle.load_session(id, cwd, mcp, meta).await;
            this.update_in(cx, |this, _, cx| {
                this.loading = false;
                if let Some(dir) = this.replayed.take() {
                    this.follow(&dir, cx);
                }
                let agent = this.agent.clone();
                let after = this.after_load.take();
                match loaded {
                    Ok(started) => {
                        registry.update(cx, |r, cx| r.mark_ready(&agent, cx)).ok();
                        this.take_started(started);
                        this.update_model(cx, |m| m.state = TurnState::Idle);
                        this.since = None;
                        if let Some(text) = after
                            && this.send_text(&text, cx)
                            && let Some(sent) = this.after_load_comments.take()
                        {
                            // Those added while it loaded stay.
                            for c in sent {
                                if let Some(i) = this.review_comments.iter().position(|k| *k == c) {
                                    this.review_comments.remove(i);
                                }
                            }
                            cx.emit(ChatEvent::CommentsChanged);
                        }
                    }
                    Err(AgentError::AuthRequired) => {
                        this.update_model(cx, |m| m.on_auth_required(&agent));
                    }
                    // A death was already reported by the registry.
                    Err(_) if matches!(this.model.state, TurnState::Error(_)) => {}
                    // The agent answered: it no longer has the session. The pane says so and
                    // takes no prompt; the workspace forgets the session.
                    Err(AgentError::Protocol(e)) if restore => {
                        eprintln!("wai: could not restore session {}: {e}", this.id);
                        let name = this.model.shown_title().unwrap_or(&this.id);
                        let text = format!("Could not restore session {name}");
                        this.update_model(cx, |m| {
                            m.state = TurnState::Error(text.clone());
                            m.notice(text, NoticeKind::Info);
                        });
                        cx.emit(ChatEvent::RestoreFailed);
                    }
                    Err(e) => this.update_model(cx, |m| {
                        let error = format!("Could not load the session: {e}");
                        m.state = TurnState::Error(error.clone());
                        m.notice(error, NoticeKind::Error);
                    }),
                }
                // Not sent: the comments never left; Review may send them again.
                if this.after_load_comments.take().is_some() {
                    cx.emit(ChatEvent::CommentsChanged);
                }
                this.sync_rows(None, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

/// The clock every session's ticks align to, so they all land in the same frame.
static EPOCH: LazyLock<Instant> = LazyLock::new(Instant::now);

/// The wait to the next multiple of `period` on the `EPOCH` clock, `since` being its reading.
fn until_next_tick(period: Duration, since: Duration) -> Duration {
    let period = period.as_nanos().max(1);
    Duration::from_nanos((period - since.as_nanos() % period) as u64)
}

/// The working mark's angle now (`render::working_icon`).
pub(super) fn spin() -> Radians {
    spin_angle(EPOCH.elapsed())
}

/// A full turn in 3 s: 15 degrees a tick, under half the 45 between the icon's spokes, or it
/// would look still or turn backwards.
fn spin_angle(since: Duration) -> Radians {
    let turns = (since.as_millis() % 3_000) as f32 / 3_000.;
    radians(turns * std::f32::consts::TAU)
}

/// How often the status line's clock ticks: fast enough to turn the working mark while the agent
/// works, once a second while a card waits for you, never when no turn runs.
pub(super) fn tick_period(state: &TurnState) -> Option<Duration> {
    match state {
        TurnState::Working => Some(Duration::from_millis(125)),
        TurnState::NeedsYou => Some(Duration::from_secs(1)),
        _ => None,
    }
}

/// A hash of what a tool row's diff views are built from: its diffs, and the locations that
/// place their Open.
fn diff_key(diffs: &[FileDiff], locations: &[Location]) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    for d in diffs {
        (&d.path, &d.old_text, &d.new_text).hash(&mut hasher);
    }
    for l in locations {
        (&l.path, l.line).hash(&mut hasher);
    }
    hasher.finish()
}

/// A tool call's diffs, each opening at its line (`open_line`).
fn diff_views(diffs: &[FileDiff], locations: &[Location], cwd: &Path) -> Vec<DiffView> {
    let view = |k| DiffView::new(&diffs[k], cwd, open_line(locations, diffs, k));
    (0..diffs.len()).map(view).collect()
}

#[cfg(test)]
mod tests;
