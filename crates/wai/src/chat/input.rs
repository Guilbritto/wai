//! The prompt box: a multi-line input whose files (dropped, pasted, picked or mentioned with `@`)
//! sit in its text as tokens, the messages queued during a turn, Send and Stop.

use std::ops::Range;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{
    InlineToken, InlineTokenContext, InlineTokenSpan, InputContent, InputToken, MoveDown, MoveUp,
    Position, TextareaState,
};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::{
    AgentCaps, ChoiceKind, ConfigCategory, ConfigOption, PermissionChoice, PermissionRequest,
    PromptBlock, QuestionAnswer,
};

use super::choices::{self, Choice};
use super::context::{CONTEXT, SIZES};
use super::model::{ChatItem, NoticeKind, TurnState, clock};
use super::permission::CardKeys;
use super::render::{UNDER_PROMPT, first_line, working_icon};
use super::view::{ChatEvent, ChatSession};
use super::{composer, mentions};
use crate::agents::AgentStatus;
use crate::app::CancelTurn;
use crate::appearance::fonts;
use crate::campo::menu::Menu as _;
use crate::hover::Part;
use crate::sidebar::{disc_glyph, glyph_box};
use crate::workspace::folder_name;
use crate::{aurora, campo};

const IMAGE_MAX_BYTES: u64 = 5 * 1024 * 1024;

/// A message: the prompt box's text with a token per file in it, each token's id the file's path.
pub(super) type Message = InputContent;

/// Where a session works and with whom, as its header says it.
#[derive(Debug, PartialEq)]
pub(crate) struct SessionFacts {
    pub folder: String,
    /// `None` outside a repository.
    pub branch: Option<String>,
    /// The folder is a worktree of its repository.
    pub worktree: bool,
    pub agent: String,
}

/// Where pasted images are written.
fn pasted_dir() -> PathBuf {
    std::env::temp_dir().join("wai-pasted")
}

/// A pasted image, written to a file of its own so an agent without images can read it; its path.
/// What agents take as an image is kept as it is; an SVG stays a file; any other format becomes a
/// PNG.
pub(super) fn save_pasted(image: &gpui_kit::Image) -> anyhow::Result<PathBuf> {
    use gpui_kit::ImageFormat as F;
    let kept = match image.format {
        F::Png => Some("png"),
        F::Jpeg => Some("jpg"),
        F::Gif => Some("gif"),
        F::Webp => Some("webp"),
        F::Svg => Some("svg"),
        F::Bmp | F::Tiff | F::Ico | F::Pnm => None,
    };
    let (ext, bytes) = match kept {
        Some(ext) => (ext, image.bytes.clone()),
        None => {
            let mut png = std::io::Cursor::new(Vec::new());
            image::load_from_memory(&image.bytes)?.write_to(&mut png, image::ImageFormat::Png)?;
            ("png", png.into_inner())
        }
    };
    // ponytail: never deleted; the system clears its temporary folder.
    let dir = pasted_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{:x}.{ext}", image.id));
    std::fs::write(&path, bytes)?;
    Ok(path)
}

/// The mime type of a png/jpeg/gif/webp up to 5 MB: a file that goes to agents as an image.
fn image_mime(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    };
    (std::fs::metadata(path).ok()?.len() <= IMAGE_MAX_BYTES).then_some(mime)
}

/// What the file at `path` sends: an image to an agent that takes them, else a resource link.
fn file_block(path: &Path, images: bool) -> PromptBlock {
    let resource = || PromptBlock::Resource {
        path: path.to_path_buf(),
    };
    let Some(mime) = image_mime(path).filter(|_| images) else {
        return resource();
    };
    // ponytail: read on the UI thread; bounded by the 5 MB cap.
    match std::fs::read(path) {
        Ok(bytes) => PromptBlock::Image {
            mime: mime.into(),
            base64: base64::engine::general_purpose::STANDARD.encode(bytes),
        },
        Err(_) => resource(),
    }
}

/// What `message` sends, in its order: the text between its files, each file where it stands.
/// Blank runs of text are left out.
pub(super) fn prompt_blocks(message: &Message, images: bool) -> Vec<PromptBlock> {
    let text = message.text();
    let mut blocks = Vec::new();
    let push_text = |blocks: &mut Vec<PromptBlock>, run: &str| {
        if !run.trim().is_empty() {
            blocks.push(PromptBlock::Text(run.to_string()));
        }
    };
    let mut at = 0;
    for span in (message.tokens().iter()).filter(|s| !mentions::is_mention_token(s.token())) {
        push_text(&mut blocks, &text[at..span.range().start]);
        blocks.push(file_block(Path::new(span.token().id().as_ref()), images));
        at = span.range().end;
    }
    push_text(&mut blocks, &text[at..]);
    blocks
}

/// `text` with `tokens` laid on it; a token that does not fit is left out.
fn with_tokens(
    text: impl Into<SharedString>,
    tokens: impl IntoIterator<Item = (Range<usize>, InlineToken)>,
) -> Message {
    (tokens.into_iter()).fold(InputContent::new(text), |content, (range, token)| {
        content.clone().with_token(range, token).unwrap_or(content)
    })
}

/// `message` without its leading and trailing blanks.
pub(super) fn trimmed(message: &Message) -> Message {
    let text = message.text();
    let start = text.len() - text.trim_start().len();
    let spans = message.tokens().iter().map(|span| {
        let range = span.range();
        (range.start - start..range.end - start, span.token().clone())
    });
    with_tokens(text.trim().to_string(), spans)
}

/// The `messages` that hold anything, trimmed, a blank line apart.
pub(super) fn joined(messages: impl IntoIterator<Item = Message>) -> Message {
    let (mut text, mut spans) = (String::new(), Vec::new());
    for message in messages.into_iter().map(|m| trimmed(&m)) {
        if message.text().is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        let at = text.len();
        text.push_str(message.text());
        spans.extend(message.tokens().iter().map(|span| {
            let range = span.range();
            (range.start + at..range.end + at, span.token().clone())
        }));
    }
    with_tokens(text, spans)
}

/// The messages sent, oldest first, as typed.
fn sent<'a>(items: &'a [ChatItem], mentions: &'a [(usize, String)]) -> Vec<&'a str> {
    let mut mentions = mentions.iter().peekable();
    let mut sent = Vec::new();
    let mut agent = 0;
    let mut flush = |sent: &mut Vec<&'a str>, agent: usize| {
        while let Some((_, text)) = mentions.next_if(|(n, _)| *n <= agent) {
            sent.push(text.as_str());
        }
    };
    for item in items {
        match item {
            ChatItem::User { text } | ChatItem::Steered { text } if !text.is_empty() => {
                agent += 1;
                flush(&mut sent, agent - 1);
                sent.push(text);
            }
            _ => {}
        }
    }
    flush(&mut sent, usize::MAX);
    sent
}

/// The number after the highest `[Image #n]` among `tokens`, from 1.
fn next_image(tokens: &[InlineTokenSpan]) -> usize {
    let number = |span: &InlineTokenSpan| {
        let text = span.token().text();
        let n = text.strip_prefix("[Image #")?.strip_suffix(']')?;
        n.parse::<usize>().ok()
    };
    tokens.iter().filter_map(number).max().unwrap_or(0) + 1
}

/// The token for the file or folder at `path` in a box already holding `tokens`. Its text: an
/// image's `[Image #n]`, else `@` and the path from `folder` (just its name outside it), a folder's
/// with a trailing `/`. Its label: `Image #n` for a pasted image, else the name.
pub(super) fn file_token(path: &Path, folder: &Path, tokens: &[InlineTokenSpan]) -> InlineToken {
    let name = path.file_name().map_or_else(
        || wai_settings::shown(path),
        |n| n.to_string_lossy().into_owned(),
    );
    let id = path.to_string_lossy().into_owned();
    if image_mime(path).is_some() {
        let image = format!("Image #{}", next_image(tokens));
        let label = match path.starts_with(pasted_dir()) {
            true => image.clone(),
            false => name,
        };
        return InlineToken::new(id, format!("[{image}]")).with_label(label);
    }
    let inside = (path.strip_prefix(folder).ok()).filter(|p| !p.as_os_str().is_empty());
    let shown = inside.map_or_else(|| name.clone(), slashed);
    let slash = if path.is_dir() { "/" } else { "" };
    InlineToken::new(id, format!("@{shown}{slash}")).with_label(name)
}

/// `path` with `/` between its parts on every system, as mentions are typed.
pub(super) fn slashed(path: &Path) -> String {
    let parts = path.components().map(|c| c.as_os_str().to_string_lossy());
    parts.collect::<Vec<_>>().join("/")
}

/// Puts a token for each of `paths` at the caret of `input`, each followed by a space.
pub(super) fn insert_files(
    input: &Entity<TextareaState>,
    paths: &[PathBuf],
    folder: &Path,
    window: &mut Window,
    cx: &mut App,
) {
    input.update(cx, |input, cx| {
        for path in paths {
            off_the_word(input, window, cx);
            let token = file_token(path, folder, input.tokens());
            if input.replace_with_token(token, window, cx).is_ok() {
                input.insert(" ", window, cx);
            }
        }
    });
}

/// A space at the caret when a word is right before it: a mention starts off it.
fn off_the_word(input: &mut TextareaState, window: &mut Window, cx: &mut Context<TextareaState>) {
    let before = &input.value()[..input.selected_range().start];
    if before.ends_with(|c: char| !c.is_whitespace()) {
        input.insert(" ", window, cx);
    }
}

/// Types `sign` (`@` or `/`) at the caret as the keyboard would: its menu opens.
pub(super) fn type_sign(
    input: &Entity<TextareaState>,
    sign: &'static str,
    window: &mut Window,
    cx: &mut App,
) {
    input.update(cx, |input, cx| {
        input.focus(window, cx);
        off_the_word(input, window, cx);
        input.insert(sign, window, cx);
    });
}

/// A token as a pill: its kind's icon, then its label.
pub(super) fn token_pill(token: &InlineTokenContext) -> InputToken {
    let text = token.token().text();
    let icon = if text.starts_with("[Image #") {
        Lucide::Image
    } else if text.ends_with('/') {
        Lucide::Folder
    } else {
        Lucide::File
    };
    InputToken::new(token).icon(Icon::new(icon))
}

/// ⌘V of files copied in Finder or of an image puts them in `input` at the caret; `false` lets
/// text paste.
pub(super) fn paste_into(
    input: &Entity<TextareaState>,
    folder: &Path,
    item: &ClipboardItem,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    for entry in item.entries() {
        match entry {
            ClipboardEntry::ExternalPaths(paths) => {
                insert_files(input, paths.paths(), folder, window, cx);
                return true;
            }
            ClipboardEntry::Image(image) => {
                match save_pasted(image) {
                    Ok(path) => insert_files(input, &[path], folder, window, cx),
                    Err(e) => window.push_notification(
                        campo::toast::warn(format!("Could not attach the image: {e}"), cx),
                        cx,
                    ),
                }
                return true;
            }
            ClipboardEntry::String(_) => {}
        }
    }
    false
}

/// What the one button at the box's right does now.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Go {
    Send,
    /// Into the running turn, of an agent that takes messages in it.
    Steer,
    /// After the running turn.
    Queue,
    /// `quiet` while a card waits: its own button is the filled one.
    Stop {
        quiet: bool,
    },
}

/// The box's one button, 32 x 30, filled; the caller sets its click.
pub(super) fn go_button(go: Go, disabled: bool, cx: &App) -> Button {
    let (id, icon, label, tip) = match go {
        Go::Send => ("send", Some(Lucide::ArrowUp), "Send", "Send"),
        Go::Steer => (
            "send",
            Some(Lucide::ArrowUp),
            "Send",
            "Send into the running turn",
        ),
        Go::Queue => (
            "send",
            Some(Lucide::ListPlus),
            "Queue",
            "Queue: it goes out when the turn ends",
        ),
        Go::Stop { .. } => ("stop", None, "Stop", "Stop"),
    };
    let quiet = go == Go::Stop { quiet: true };
    let button = Button::new(id)
        .tooltip(tip)
        .accessibility_label(label)
        .disabled(disabled);
    let ink = aurora::tinta(cx);
    let button = match (disabled, quiet) {
        // A disabled button replays these over its own disabled colors.
        (true, _) => button.bg(campo::glass(cx)).text_color(aurora::nevoa(cx)),
        // Grey, not red: nothing failed.
        (_, true) => aurora::filled(button, aurora::vidro_forte(cx), ink.alpha(0.16), ink, cx),
        _ => campo::primary(button, cx),
    };
    let button = match icon {
        Some(icon) => button.icon(icon),
        // Lucide's square is an outline.
        None => button.child(div().size(px(10.)).rounded(px(2.5)).bg(match quiet {
            true => ink,
            false => aurora::on_boreal(cx),
        })),
    };
    button
        .w(px(32.))
        .h(px(30.))
        .p_0()
        .border_0()
        .rounded(px(9.))
}

/// What "Attach files" opens: the system's file picker, files and folders, several at once.
pub(super) fn pick_paths(cx: &mut App) -> impl Future<Output = Option<Vec<PathBuf>>> + use<> {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: true,
        multiple: true,
        prompt: None,
    });
    async move { picked.await.ok()?.ok()? }
}

/// The choice Esc answers `request` with.
fn rejection(request: &PermissionRequest) -> Option<&PermissionChoice> {
    (request.options.iter()).find(|c| c.kind == ChoiceKind::RejectOnce)
}

impl ChatSession {
    /// With the box empty, `1`-`9` answer the top card's n-th choice when it is a permission and
    /// Return allows it once; any other key, or a question on top, goes through to the box. Esc
    /// is `cancel`'s.
    fn answer_key(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        // Only while the caret is in the prompt: a bar picker's keys are its own.
        if !self.input.read(cx).focus_handle(cx).is_focused(window) {
            return;
        }
        if key.modifiers.modified() || !self.input.read(cx).value().is_empty() {
            return;
        }
        let Some(ChatItem::Permission { request, .. }) = self.model.waiting.first() else {
            return;
        };
        let choice = match key.key.as_str() {
            "enter" => (request.options.iter()).find(|c| c.kind == ChoiceKind::AllowOnce),
            digit => (digit.parse::<usize>().ok())
                .filter(|n| (1..=9).contains(n))
                .and_then(|n| request.options.get(n - 1)),
        };
        let Some(choice) = choice.cloned() else {
            return;
        };
        let id = request.id;
        cx.stop_propagation();
        // Return still down from sending a message allows nothing.
        if !event.is_held {
            self.answer(id, &choice, cx);
        }
    }

    /// Sends the prompt, its files with it: from an idle session as a prompt; during a turn into
    /// it when the agent steers, else into the queue until it ends.
    pub(super) fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let message = trimmed(&self.input.read(cx).content());
        let live = cx.try_global::<mentions::ExtMentions>();
        let to = live.and_then(|l| {
            let (m, rest) = mentions::addressed(&message, &l.0)?;
            Some((m.ext.clone(), m.id.clone(), rest))
        });
        if let Some((ext, id, text)) = to {
            if text.is_empty() {
                // Enter's own newline landed before this ran: the box keeps just the mention.
                self.input
                    .update(cx, |input, cx| input.set_value(message, window, cx));
                return;
            }
            self.input
                .update(cx, |input, cx| input.set_value("", window, cx));
            super::composer::set_typing(cx.entity_id(), self.prompt_typed(cx), cx);
            let agent = sent(&self.model.items, &[]).len();
            self.sent_mentions.push((agent, message.text().to_string()));
            cx.emit(ChatEvent::Mention { ext, id, text });
            return;
        }
        if self.is_starting() || (!self.model.in_turn && self.model.state != TurnState::Idle) {
            return;
        }
        if message.text().is_empty() {
            return;
        }
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        super::composer::set_typing(cx.entity_id(), self.prompt_typed(cx), cx);
        if message.text() == "/clear" && message.tokens().is_empty() {
            return cx.emit(ChatEvent::Clear);
        }
        self.deliver(message, cx);
    }

    /// Gives `message` to the session: a prompt when idle; during a turn into it when the agent
    /// steers, else into the queue until it ends.
    pub(super) fn deliver(&mut self, message: Message, cx: &mut Context<Self>) {
        match self.model.in_turn {
            false => self.send_message(message, cx),
            true if self.caps(cx).is_some_and(|c| c.steering) => self.steer(message, cx),
            true => {
                self.queued.push(message);
                cx.notify();
            }
        }
    }

    fn send_message(&mut self, message: Message, cx: &mut Context<Self>) {
        let blocks = self.blocks(&message, cx);
        self.submit(blocks, message.text(), cx);
    }

    /// What `message` sends: its text and files, in their order.
    pub(super) fn blocks(&self, message: &Message, cx: &App) -> Vec<PromptBlock> {
        prompt_blocks(message, self.caps(cx).is_some_and(|c| c.images))
    }

    /// Sends `message` into the running turn; it shows as the user's once the turn took it. With
    /// no turn running any more it goes as a prompt; if the agent fails it, it is queued.
    pub(super) fn steer(&mut self, message: Message, cx: &mut Context<Self>) {
        let blocks = self.blocks(&message, cx);
        let (handle, id) = (self.handle.clone(), self.id.clone());
        let shown = message.text().to_string();
        self.model.steer_sent(&shown);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let steered = handle.steer(id, blocks).await;
            this.update(cx, |this, cx| {
                match steered {
                    Ok(true) => {
                        this.update_model(cx, |m| m.steer_injected(&shown));
                        this.sync_rows(None, cx);
                    }
                    Ok(false) => {
                        this.model.steer_dropped(&shown);
                        this.send_message(message, cx)
                    }
                    Err(e) => {
                        this.model.steer_dropped(&shown);
                        let text = format!(
                            "Could not send the message into the turn ({e}); it is queued."
                        );
                        this.model.notice(text, NoticeKind::Error);
                        this.sync_rows(None, cx);
                        this.queued.push(message);
                        // The turn ended meanwhile: nothing would send the queue.
                        if !this.model.in_turn {
                            this.release_queue(false, cx);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The queue once a turn ends: after a normal end it goes out as one prompt, its texts a blank
    /// line apart; else it goes back to the prompt box, unsent.
    pub(super) fn release_queue(&mut self, send: bool, cx: &mut Context<Self>) {
        if self.queued.is_empty() {
            return;
        }
        self.close_queued(cx);
        let message = joined(std::mem::take(&mut self.queued));
        if send {
            return self.send_message(message, cx);
        }
        self.take_back(message);
        cx.notify();
    }

    /// Puts a queued message back in the prompt box, after any already taken back, a blank line
    /// apart.
    pub(super) fn take_back(&mut self, message: Message) {
        self.unsent = Some(joined(self.unsent.take().into_iter().chain([message])));
    }

    /// Puts what was taken back from the queue in the prompt box, before what was typed since.
    pub(super) fn sync_unsent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(held) = self.unsent.take() else {
            return;
        };
        let content = joined([held, self.input.read(cx).content()]);
        let last = content.text().split('\n').count() as u32 - 1;
        self.input.update(cx, |input, cx| {
            input.set_value(content, window, cx);
            // Typing goes on after what was typed since.
            input.set_cursor_position(Position::new(last, u32::MAX), window, cx);
        });
        super::composer::set_typing(cx.entity_id(), self.prompt_typed(cx), cx);
    }

    /// The composer's placeholder: a snoozed session says a message wakes it. It never wraps:
    /// where it does not fit, its first words only.
    pub(super) fn sync_placeholder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let snoozed = matches!(
            self.model.lifecycle,
            crate::lifecycle::Lifecycle::Snoozed { .. }
        );
        let agent = wai_settings::agent_label(&self.agent);
        let (long, short) = match snoozed {
            true => (
                "A new message wakes this session".to_string(),
                "Send to wake".to_string(),
            ),
            false => (
                format!("Steer {agent}, or type / for commands and @ for files"),
                format!("Steer {agent}"),
            ),
        };
        let text = match composer::one_line(&long, cx.entity_id(), self.prompt_width, cx) {
            true => long,
            false => short,
        };
        if self.placeholder != text {
            self.placeholder = text.clone();
            self.input
                .update(cx, |input, cx| input.set_placeholder(text, window, cx));
        }
    }

    /// Sends `text` as a prompt, leaving the prompt box alone (an extension's `sessions/prompt`).
    /// `false` when the session is not idle.
    pub fn send_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let text = text.trim();
        // In the terminal the chat is closed: the prompt would go nowhere.
        if self.model.state != TurnState::Idle || text.is_empty() || self.terminal.is_some() {
            return false;
        }
        self.submit(vec![PromptBlock::Text(text.into())], text, cx);
        true
    }

    /// An agent's prompt: sent when idle, else queued until the turn ends (never steered).
    /// Answers whether it was queued.
    pub fn prompt_from_agent(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let message = Message::new(text.trim().to_string());
        if !self.model.in_turn {
            self.send_message(message, cx);
            return false;
        }
        self.queued.push(message);
        cx.notify();
        true
    }

    /// `send_text` for an extension: an unloaded session loads first and sends after the replay.
    pub fn prompt_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.unloaded {
            return self.send_text(text, cx);
        }
        if text.trim().is_empty() {
            return false;
        }
        self.after_load = Some(text.into());
        self.load_restored(window, cx);
        true
    }

    fn submit(&mut self, blocks: Vec<PromptBlock>, shown: &str, cx: &mut Context<Self>) {
        self.handle.prompt(self.id.clone(), blocks);
        let ix = self.update_model(cx, |m| m.push_user(shown));
        self.sync_rows(Some(ix), cx);
        cx.notify();
    }

    /// Puts `text` in the prompt box without sending it.
    pub fn prefill(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.set_value(text.to_string(), window, cx)
        });
        super::composer::set_typing(cx.entity_id(), self.prompt_typed(cx), cx);
    }

    /// The text waiting in the prompt box.
    #[cfg(test)]
    pub fn draft(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// Esc: out of the agent list and its drawer first, keeping the turn; then it turns down the
    /// card on top (a permission is rejected once, if it can be; a question cancelled); else Stop.
    pub(super) fn cancel(&mut self, _: &CancelTurn, window: &mut Window, cx: &mut Context<Self>) {
        self.prune_agents();
        if self.agents_have_keys() {
            (self.drawer, self.agent_cursor) = (None, None);
            self.focus(window, cx);
            return cx.notify();
        }
        if self.queue_pinned {
            self.focus(window, cx);
            return self.close_queued(cx);
        }
        match self.model.waiting.first() {
            Some(ChatItem::Permission { request, .. })
                if let Some(no) = rejection(request).cloned() =>
            {
                self.answer(request.id, &no, cx);
            }
            Some(ChatItem::Question { request, .. }) => {
                self.answer_question(request.id, QuestionAnswer::Cancel, "Cancelled".into(), cx);
            }
            _ => self.stop_turn(cx),
        }
    }

    /// Whether the status line says that Esc stops the turn: one runs, or the session is starting,
    /// and Esc does not answer the card on top. What a subagent asks after the turn has none.
    fn esc_stops(&self, cx: &App) -> bool {
        let answers = match self.model.waiting.first() {
            Some(ChatItem::Permission { request, .. }) => rejection(request).is_some(),
            Some(ChatItem::Question { .. }) => true,
            _ => false,
        };
        (self.model.in_turn || self.is_starting()) && !answers && self.has_esc(cx)
    }

    /// The keys the card on top answers to now: with text in the prompt box, only Esc.
    pub(super) fn card_keys(&self, cx: &App) -> CardKeys {
        let esc = self.has_esc(cx);
        CardKeys {
            esc,
            digits: esc && self.input.read(cx).value().is_empty(),
        }
    }

    /// Whether Esc is this session's, for its card or its turn: another pane, the agent list, a
    /// drawer, an open menu, a pill's panel, the queued messages' list and the title being renamed
    /// take it first.
    fn has_esc(&self, cx: &App) -> bool {
        self.in_front
            && !self.agents_have_keys()
            && self.menu(cx).is_none()
            && !self.mentions.read(cx).is_open(cx)
            && !self.queue_pinned
            && self.header_rename.is_none()
            && ![&self.mode_panel, &self.model_panel]
                .map(|p| p.read(cx).is_open())
                .contains(&true)
    }

    fn agents_have_keys(&self) -> bool {
        self.drawer.is_some() || self.agent_cursor.is_some()
    }

    fn stop_turn(&mut self, cx: &mut Context<Self>) {
        if self.is_starting() {
            self.script_reply = None;
            return cx.emit(ChatEvent::StopStart);
        }
        match self.model.state {
            TurnState::Working | TurnState::NeedsYou => self.handle.cancel(self.id.clone()),
            _ => cx.propagate(),
        }
    }

    /// Dropped or picked files go in at the caret.
    pub(crate) fn attach(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        insert_files(&self.input, paths, &self.cwd, window, cx);
    }

    fn paste(&mut self, item: &ClipboardItem, window: &mut Window, cx: &mut Context<Self>) -> bool {
        paste_into(&self.input, &self.cwd, item, window, cx)
    }

    fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = pick_paths(cx);
        cx.spawn_in(window, async move |this, cx| {
            let Some(paths) = picked.await else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.attach(&paths, window, cx);
                this.focus(window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// What this session's agent can do, once it is ready.
    fn caps(&self, cx: &App) -> Option<AgentCaps> {
        match self.registry.upgrade()?.read(cx).status(&self.agent) {
            Some(AgentStatus::Ready(caps)) => Some(*caps),
            _ => None,
        }
    }

    pub(super) fn render_prompt(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let go = self.go(cx);
        let nothing = self.input.read(cx).value().trim().is_empty();
        let ready = self.model.in_turn || self.model.state == TurnState::Idle;
        let stop = matches!(go, Go::Stop { .. });
        let button = go_button(go, !stop && (nothing || !ready), cx).on_click(cx.listener(
            move |this, event: &ClickEvent, window, cx| {
                match stop {
                    // The second click of a double click on Send, which Stop took the place of.
                    true if event.click_count() > 1 => return,
                    true => this.stop_turn(cx),
                    false => this.send(window, cx),
                }
                // The next button has another id: the keyboard's focus would be lost with this one.
                this.focus(window, cx);
            },
        ));
        // A press anywhere on the box, its padding included, puts the caret in the textarea.
        let focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        let field = v_flex()
            .id("prompt-box")
            .max_w(px(composer::WIDTH))
            .capture_key_down(
                cx.listener(|this, event, window, cx| this.answer_key(event, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.focus(window, cx)),
            );
        let field = composer::frame(field, focused, cx);
        // What the agent does, for how long, and how to stop it.
        let status = self.model.activity().map(|doing| {
            let secs = self.turn_started().map_or(0, |at| at.elapsed().as_secs());
            let waiting = self.model.state == TurnState::NeedsYou;
            let muted = aurora::nevoa(cx);
            let (mark, text) = match waiting {
                true => (
                    disc_glyph(aurora::brasa(cx), Lucide::Hand, cx),
                    aurora::brasa_text(cx),
                ),
                false => (glyph_box().child(working_icon(12., cx)), muted),
            };
            let h = fonts::chat(cx, 20.);
            let doing = doing.trim_end_matches('…').to_string();
            let words = campo::filling(h, 120.)
                .gap(px(8.))
                .child(
                    div()
                        .id("turn-status-words")
                        .min_w_0()
                        .truncate()
                        .aria_label(doing.clone())
                        .child(doing)
                        // Registers the id so tests can find it.
                        .test_support(),
                )
                .child(div().flex_none().text_color(muted).child(clock(secs)));
            let stop = self.esc_stops(cx).then(|| {
                h_flex()
                    .id("turn-status-time")
                    .flex_none()
                    .h(h)
                    .pl(px(8.))
                    .text_color(muted)
                    .child("Esc to stop")
                    // Registers the id so tests can find it.
                    .test_support()
            });
            h_flex()
                .id("turn-status")
                .gap(px(8.))
                .text_size(fonts::chat(cx, 12.))
                .text_color(text)
                .child(mark)
                .child(campo::dropping(h).flex_1().child(words).children(stop))
                // Registers the id so tests can find it.
                .test_support()
        });
        let this = cx.entity().downgrade();
        let text = composer::text(
            &self.input,
            move |item, window, cx| {
                let paste = |s: &mut Self, cx: &mut Context<Self>| s.paste(item, window, cx);
                this.update(cx, paste).unwrap_or(false)
            },
            cx,
        );
        let content = v_flex()
            // A taller prompt panel: the text takes the height, the bar stays at the bottom.
            .flex_grow(1.)
            .gap_2()
            .child(text)
            .child(self.render_bar(button, cx));
        let view = cx.entity().downgrade();
        let measured = move |width, cx: &mut App| {
            let set = |this: &mut Self, cx: &mut Context<Self>| {
                if this.prompt_width != width {
                    this.prompt_width = width;
                    cx.notify();
                }
            };
            view.update(cx, set).ok();
        };
        let (id, width) = (cx.entity_id(), self.prompt_width);
        let queued = self.render_queued(cx);
        let row = composer::prompt_row(id, queued, field, content, width, measured, cx);
        let column =
            |child: AnyElement, cx: &App| composer::column(id, width, composer::WIDTH, child, cx);
        // The menus open above the box, as wide as it.
        let menus = div()
            .relative()
            .children(self.render_menu(cx))
            .child(self.mentions.clone());
        let prompt = v_flex()
            .gap_2()
            .pt(px(UNDER_PROMPT))
            .pb_4()
            .children(status.map(|status| column(status.into_any_element(), cx)))
            .child(
                v_flex()
                    .child(column(menus.into_any_element(), cx))
                    .child(row),
            );
        let prompt = prompt
            .capture_action(
                cx.listener(|this, _: &MoveUp, window, cx| this.recall(true, window, cx)),
            )
            .capture_action(
                cx.listener(|this, _: &MoveDown, window, cx| this.recall(false, window, cx)),
            );
        let prompt = mentions::keys(self.menu_keys(prompt, cx), &self.mentions);
        self.agent_keys(prompt, cx)
    }

    /// ↑ in an empty prompt box puts the last message sent back in it, caret at its end, and each
    /// further ↑ the one before; ↓ walks forward again, past the newest to an empty box. Only
    /// while the box holds nothing or the recalled message unedited, the caret on its first (↑)
    /// or last (↓) line, and neither a menu nor the agent list has the keys.
    fn recall(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx);
        if !input.focus_handle(cx).is_focused(window)
            || self.agent_cursor.is_some()
            || self.menu(cx).is_some()
            || self.mentions.read(cx).is_open(cx)
        {
            return;
        }
        let value = input.value();
        let line = input.cursor_position().line as usize;
        let sent = sent(&self.model.items, &self.sent_mentions);
        let at = self
            .recalled
            .filter(|&ix| sent.get(ix) == Some(&value.as_ref()));
        let target = match (back, at) {
            (true, Some(ix)) if line == 0 => ix.checked_sub(1),
            (true, None) if value.is_empty() => sent.len().checked_sub(1),
            (false, Some(ix)) if line + 1 == value.split('\n').count() => Some(ix + 1),
            _ => None,
        };
        let Some(ix) = target else {
            return;
        };
        let text = sent.get(ix).map_or_else(String::new, |t| t.to_string());
        self.recalled = (ix < sent.len()).then_some(ix);
        // A recalled `/command` does not open the menu until the user types.
        self.menu_closed = true;
        let last = text.split('\n').count() as u32 - 1;
        self.input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.set_cursor_position(Position::new(last, u32::MAX), window, cx);
        });
        super::composer::set_typing(cx.entity_id(), self.prompt_typed(cx), cx);
        cx.stop_propagation();
        cx.notify();
    }

    /// What the one button does: Stop while a turn runs and the box is empty, and all the while the
    /// session starts, which nothing typed can go to yet; else Send.
    fn go(&self, cx: &App) -> Go {
        let busy = matches!(self.model.state, TurnState::Working | TurnState::NeedsYou);
        let empty = self.input.read(cx).value().trim().is_empty();
        match self.model.in_turn {
            _ if self.is_starting() || (busy && empty) => Go::Stop {
                quiet: !self.model.waiting.is_empty(),
            },
            true if self.caps(cx).is_some_and(|c| c.steering) => Go::Steer,
            true => Go::Queue,
            false => Go::Send,
        }
    }

    /// Where it works and with whom.
    pub(crate) fn session_facts(&self) -> SessionFacts {
        let (folder, head) = match &self.place {
            Some(p) => (folder_name(&p.folder), Some(p)),
            None => (folder_name(&self.cwd), self.head.as_ref()),
        };
        SessionFacts {
            folder,
            branch: head.and_then(|head| head.branch.clone()),
            worktree: head.is_some_and(|head| head.worktree),
            agent: wai_settings::agent_label(&self.agent),
        }
    }

    /// One line at the top of the prompt box for what waits for the turn to end: its first words, and
    /// × to take it back. With several, their count too, and the list on hover or click.
    fn render_queued(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let len = self.queued.len();
        let first = self.queued.first()?.text();
        let preview = first_line(first);
        let row = h_flex().w_full().gap(px(4.)).pr(px(4.)).pb(px(6.));
        if len == 1 {
            let words = div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(fonts::ui(cx, 13.))
                .text_color(aurora::tinta_2(cx))
                .child(format!("Queued: {preview}"));
            let bar = row
                .id("queued-bar")
                .pl(px(9.))
                .child(words)
                .child(self.unqueue_button(("queued-remove", 0usize), 0, cx))
                .when(first.contains('\n') || first.chars().count() > 60, |el| {
                    el.tooltip(campo::tip(first))
                });
            // Registers the id so tests can find it.
            return Some(bar.test_support().into_any_element());
        }
        let caption = format!("{len} queued: {preview}");
        let words = div().min_w_0().flex_1().truncate().text_left();
        let bar = Button::new("queued-bar")
            .ghost()
            .accessibility_label(caption.clone())
            .h(px(24.))
            .px(px(6.))
            .w_full()
            .justify_start()
            .rounded(px(campo::RADIUS - 1.))
            .text_color(aurora::tinta_2(cx))
            .child(words.text_size(fonts::ui(cx, 13.)).child(caption))
            .on_click(cx.listener(|this, _, _, cx| {
                // Open under the pointer already: the click keeps it.
                this.queue_pinned = !this.queue_pinned;
                if !this.queue_pinned {
                    this.queue_hover.update(cx, |h, cx| h.close(cx));
                }
                cx.notify();
            }));
        let open = self.queue_pinned || self.queue_hover.read(cx).shown().is_some();
        let hover = self.queue_hover.clone();
        let bar = div()
            .id("queued-hover")
            .relative()
            .flex_1()
            .min_w_0()
            .on_hover(move |over, _, cx| {
                hover.update(cx, |h, cx| h.hovered((), Part::Anchor, *over, cx));
            })
            .child(bar)
            .children(open.then(|| deferred(self.queued_list(cx))));
        let remove = self.unqueue_button("queued-remove-top", 0, cx);
        let row = row
            .pl(px(3.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        Some(row.child(bar).child(remove).into_any_element())
    }

    /// The queued messages over their line, each with its ×. It never takes the caret: it may open
    /// while the user types.
    fn queued_list(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let rows = self.queued.iter().enumerate().map(|(ix, message)| {
            h_flex()
                .id(("queued", ix))
                .flex_none()
                .items_start()
                .gap(px(8.))
                .px(px(10.))
                .py(px(6.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .line_clamp(3)
                        .text_ellipsis()
                        .child(message.text().to_string()),
                )
                .child(self.unqueue_button(("queued-remove", ix), ix, cx))
                // Registers the id so tests can find it.
                .test_support()
        });
        let hover = self.queue_hover.clone();
        aurora::float(cx)
            .id("queued-list")
            .absolute()
            .bottom_full()
            .left_0()
            .mb(px(4.))
            .occlude()
            .flex()
            .flex_col()
            .gap(px(2.))
            .w_full()
            .max_w(px(360.))
            .max_h(px(280.))
            .overflow_y_scroll()
            .p(px(6.))
            .rounded(px(13.))
            .text_size(fonts::ui(cx, 13.))
            .text_color(aurora::tinta(cx))
            .on_hover(move |over, _, cx| {
                hover.update(cx, |h, cx| h.hovered((), Part::Card, *over, cx));
            })
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                // A press on its line is that button's, which closes it itself.
                if this.queue_hover.read(cx).part() != Some(Part::Anchor) {
                    this.close_queued(cx);
                }
            }))
            .children(rows)
            // Registers the id so tests can find it.
            .test_support()
    }

    fn close_queued(&mut self, cx: &mut Context<Self>) {
        self.queue_pinned = false;
        self.queue_hover.update(cx, |h, cx| h.close(cx));
        cx.notify();
    }

    /// The × of the `ix`-th queued message, which goes back to the prompt box.
    fn unqueue_button(&self, id: impl Into<ElementId>, ix: usize, cx: &Context<Self>) -> Div {
        let len = self.queued.len();
        let button = Button::new(id)
            .ghost()
            .icon(Icon::new(Lucide::Close).with_size(px(13.)))
            .tooltip("Back to the prompt box")
            .accessibility_label("Back to the prompt box")
            .size(px(24.))
            .rounded(px(campo::RADIUS - 1.))
            .on_click(cx.listener(move |this, _, window, cx| {
                // The queue moved on since this × was drawn.
                if this.queued.len() != len {
                    return;
                }
                let message = this.queued.remove(ix);
                if this.queued.len() <= 1 {
                    this.close_queued(cx);
                }
                this.take_back(message);
                // This × goes away with its message.
                this.focus(window, cx);
                cx.notify();
            }));
        div().flex_none().child(button)
    }

    /// What the row under the text's right pill sets: the model, the effort and, for Claude, the
    /// context size.
    pub(super) fn model_choices(&self) -> Vec<Choice> {
        let of = |category| {
            let options = self.model.config.iter();
            options.filter(move |o| o.category == category && !o.values.is_empty())
        };
        (of(ConfigCategory::Model).chain(of(ConfigCategory::ThoughtLevel)))
            .map(Choice::from)
            .chain(self.context_choice())
            .collect()
    }

    pub(super) fn choose(
        &mut self,
        id: &str,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match id {
            CONTEXT => self.set_long_context(value == SIZES[1], window, cx),
            _ => self.set_option(id, value, cx),
        }
    }

    fn mode_option(&self) -> Option<&ConfigOption> {
        let mut options = self.model.config.iter();
        options.find(|o| o.category == ConfigCategory::Mode && !o.values.is_empty())
    }

    /// The permission mode, for the pill with the shield: an option of the agent's, else one of
    /// its modes. Empty for an agent with neither.
    pub(super) fn mode_choice(&self) -> Vec<Choice> {
        if let Some(option) = self.mode_option() {
            return vec![Choice::from(option)];
        }
        let modes = &self.model.modes;
        let current = self.model.current_mode.clone();
        let choice = Choice::mode(modes.iter().map(|m| (&m.id, &m.name)), current);
        choice.into_iter().collect()
    }

    pub(super) fn choose_mode(&mut self, value: String, cx: &mut Context<Self>) {
        match self.mode_option().map(|o| o.id.clone()) {
            Some(option) => self.set_option(&option, value, cx),
            None => self.set_mode(value, cx),
        }
    }

    /// Whether Claude Code can go on with this session in a terminal: once it has a transcript on
    /// disk for `claude --resume` to open. A loaded session with nothing said has none.
    pub(crate) fn resumes_in_terminal(&self) -> bool {
        let fresh = !self.unloaded
            && self.model.items.is_empty()
            && matches!(self.model.state, TurnState::Idle | TurnState::Working);
        self.agent == "claude" && !self.is_starting() && !self.in_terminal() && !fresh
    }

    /// What the "+" opens: files, a mention, a command.
    fn plus_menu(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let session = cx.weak_entity();
        let build = move |menu: PopupMenu, _: &mut Window, cx: &mut Context<PopupMenu>| {
            let Some(this) = session.upgrade() else {
                return menu;
            };
            type Act = fn(&mut ChatSession, &mut Window, &mut Context<ChatSession>);
            let item = |item: PopupMenuItem, act: Act| {
                let session = session.clone();
                item.on_click(move |_, window, cx| {
                    session.update(cx, |this, cx| act(this, window, cx)).ok();
                })
            };
            let this = this.read(cx);
            // A command is the whole message: `/` opens its menu at the start only.
            let empty = !this.prompt_typed(cx);
            let command = composer::plus_item(
                "plus-command",
                Lucide::Slash,
                "Commands",
                if empty { "/" } else { "In an empty box" },
                cx,
            );
            menu.row(item(composer::attach_item(cx), Self::pick_files))
                .row(item(composer::mention_item(cx), |this, window, cx| {
                    type_sign(&this.input, "@", window, cx)
                }))
                .row(item(command.disabled(!empty), |this, window, cx| {
                    type_sign(&this.input, "/", window, cx)
                }))
        };
        composer::plus_menu(build, cx)
    }

    /// The row under the text: "+", the permission mode, then the model and the one button.
    fn render_bar(&self, go: Button, cx: &Context<Self>) -> impl IntoElement + use<> {
        let narrow = self.narrow();
        let mode = choices::pill(&self.mode_panel, &self.mode_choice(), narrow, cx);
        let model = choices::pill(&self.model_panel, &self.model_choices(), narrow, cx);
        let tiny = composer::tiny(self.prompt_width);
        composer::bar(self.plus_menu(cx), mode, model, go, tiny)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{
        IMAGE_MAX_BYTES, Message, file_token, joined, next_image, prompt_blocks, save_pasted,
        trimmed, with_tokens,
    };
    use base64::Engine as _;
    use gpui_kit::component::input::InlineToken;
    use gpui_kit::{Image, ImageFormat};
    use wai_agent::PromptBlock;

    fn decoded(block: &PromptBlock) -> (String, Vec<u8>) {
        let PromptBlock::Image { mime, base64 } = block else {
            panic!("not an image: {block:?}");
        };
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(base64)
            .unwrap();
        (mime.clone(), bytes)
    }

    /// `text` with a token for each `(its text, its id)`, found in order.
    fn message(text: &str, tokens: &[(&str, &str)]) -> Message {
        let mut at = 0;
        let mut spans = Vec::new();
        for &(token, id) in tokens {
            let start = at + text[at..].find(token).unwrap();
            at = start + token.len();
            spans.push((start..at, InlineToken::new(id, token)));
        }
        with_tokens(text.to_string(), spans)
    }

    fn spans(message: &Message) -> Vec<(usize, usize, String)> {
        (message.tokens().iter())
            .map(|s| (s.range().start, s.range().end, s.token().id().to_string()))
            .collect()
    }

    #[test]
    fn prompt_blocks_keep_mention_tokens_as_text() {
        let message = message("@Bolota oi", &[("@Bolota", "wai-mention:wai-bichinho:pet")]);
        let blocks = prompt_blocks(&message, false);
        assert!(matches!(&blocks[..], [PromptBlock::Text(t)] if t == "@Bolota oi"));
    }

    /// A pasted PNG is kept as it is, in a file of its own, and goes as an image.
    #[test]
    fn pasted_png_goes_as_an_image() {
        let png = vec![0x89, b'P', b'N', b'G', 1, 2, 3];
        let path = save_pasted(&Image::from_bytes(ImageFormat::Png, png.clone())).unwrap();
        assert_eq!(path.extension().unwrap(), "png");
        let token = file_token(&path, Path::new("/elsewhere"), &[]);
        assert_eq!(
            (token.text().as_ref(), token.label().as_ref()),
            ("[Image #1]", "Image #1")
        );
        let id = path.to_string_lossy();
        let blocks = prompt_blocks(&message("[Image #1]", &[("[Image #1]", &id)]), true);
        assert_eq!(decoded(&blocks[0]), ("image/png".into(), png));
    }

    /// A TIFF (what Preview and Safari copy) is not an image agents take: it is saved as a PNG.
    #[test]
    fn pasted_tiff_is_saved_as_png() {
        let mut tiff = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(2, 2)
            .write_to(&mut tiff, image::ImageFormat::Tiff)
            .unwrap();
        let path = save_pasted(&Image::from_bytes(ImageFormat::Tiff, tiff.into_inner())).unwrap();
        assert_eq!(path.extension().unwrap(), "png");
        assert_eq!(&std::fs::read(&path).unwrap()[..4], b"\x89PNG");
    }

    /// Text and files go in the order they were typed; an agent that takes no images gets an
    /// image as its file, as does an image past 5 MB.
    #[test]
    fn files_go_where_they_stand() {
        let dir = tempfile::tempdir().unwrap();
        let (small, big, notes) = (
            dir.path().join("a.PNG"),
            dir.path().join("b.png"),
            dir.path().join("c.md"),
        );
        std::fs::write(&small, [1, 2, 3]).unwrap();
        std::fs::write(&big, vec![0; IMAGE_MAX_BYTES as usize + 1]).unwrap();
        std::fs::write(&notes, "x").unwrap();
        let id = |p: &Path| p.to_string_lossy().into_owned();
        let (small_id, big_id, notes_id) = (id(&small), id(&big), id(&notes));
        let text = "compare [Image #1] with [Image #2] \n @c.md and";
        let tokens = [
            ("[Image #1]", &*small_id),
            ("[Image #2]", &big_id),
            ("@c.md", &notes_id),
        ];
        let message = message(text, &tokens);
        assert_eq!(message.tokens().len(), 3);
        let image = PromptBlock::Image {
            mime: "image/png".into(),
            base64: "AQID".into(),
        };
        let resource = |path: &Path| PromptBlock::Resource {
            path: path.to_path_buf(),
        };
        assert_eq!(
            prompt_blocks(&message, true),
            [
                PromptBlock::Text("compare ".into()),
                image,
                PromptBlock::Text(" with ".into()),
                resource(&big),
                resource(&notes),
                PromptBlock::Text(" and".into()),
            ]
        );
        assert_eq!(prompt_blocks(&message, false)[1], resource(&small));
    }

    #[test]
    fn trimming_and_joining_keep_tokens_on_their_text() {
        let a = message("  see @a.rs  ", &[("@a.rs", "/p/a.rs")]);
        let a = trimmed(&a);
        assert_eq!(
            (a.text().as_ref(), spans(&a)),
            ("see @a.rs", vec![(4, 9, "/p/a.rs".into())])
        );
        let b = message("@b.rs", &[("@b.rs", "/p/b.rs")]);
        let both = joined([message(" ", &[]), a, b]);
        assert_eq!(both.text().as_ref(), "see @a.rs\n\n@b.rs");
        assert_eq!(
            spans(&both),
            [(4, 9, "/p/a.rs".into()), (11, 16, "/p/b.rs".into())]
        );
    }

    #[test]
    fn tokens_read_as_images_paths_or_names() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/main.rs"), "").unwrap();
        std::fs::write(root.join("shot.png"), [1]).unwrap();
        let text = |path: &Path, tokens: &[_]| file_token(path, root, tokens).text().to_string();
        assert_eq!(text(&root.join("src/main.rs"), &[]), "@src/main.rs");
        assert_eq!(text(&root.join("src"), &[]), "@src/");
        assert_eq!(text(Path::new("/other/notes.md"), &[]), "@notes.md");
        let image = file_token(&root.join("shot.png"), root, &[]);
        assert_eq!(
            (image.text().as_ref(), image.label().as_ref()),
            ("[Image #1]", "shot.png")
        );
        let tokens = [("[Image #4]", "/a.png"), ("[Image #2]", "/b.png")];
        let held = message("[Image #4] [Image #2]", &tokens);
        assert_eq!(next_image(held.tokens()), 5);
        assert_eq!(text(&root.join("shot.png"), held.tokens()), "[Image #5]");
    }
}
