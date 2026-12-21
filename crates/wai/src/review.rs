//! Review: the changes of a session, as a diff pane shows them.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Escape, InputEvent, Textarea, TextareaState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::appearance::fonts;
use crate::aurora;
use crate::campo;
use crate::chat::{ChatEvent, ChatItem, ChatSession};
use crate::git::{self, ReviewBase};
use wai_settings::ReviewComment;

pub(crate) mod diff;

use crate::chat::edits::DiffRow;
use diff::{Body, Item, Listing, ReviewFile, Tab};

pub(crate) const NO_SESSION: &str = "Open a session to review its changes.";
const CLOSE: &str = "Close Review, \u{2318}\u{2325}R";

/// What the pane asks the workspace for.
pub(crate) enum ReviewEvent {
    Close,
    /// Open `path` (absolute) at `line` in the editor.
    OpenFile {
        path: PathBuf,
        line: u32,
    },
    /// Delete the session's comments, once the user confirms.
    Discard,
}

/// Words on screen that a window test can read back by `id`.
fn said(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
) -> impl IntoElement + Styled + StatefulInteractiveElement + ParentElement {
    let text: SharedString = text.into();
    div()
        .id(id)
        .aria_label(text.clone())
        .test_support()
        .child(text)
}

const TABS: [Tab; 3] = [Tab::ThisTurn, Tab::Uncommitted, Tab::Against];

fn slot(tab: Tab) -> usize {
    TABS.iter().position(|t| *t == tab).unwrap_or(0)
}

fn tab_id(tab: Tab) -> &'static str {
    match tab {
        Tab::ThisTurn => "review-tab-this-turn",
        Tab::Uncommitted => "review-tab-uncommitted",
        Tab::Against => "review-tab-against",
    }
}

/// Bursts of changes wait this long for the next one before Git runs.
const SETTLE: Duration = Duration::from_millis(300);

/// What one Git pass found for a session.
struct Found {
    base: Option<ReviewBase>,
    /// The tab the pass was asked for.
    asked: Tab,
    /// The tab the listing is of: the asked one, or This Turn when that is disabled.
    tab: Tab,
    counts: [Option<usize>; 3],
    listing: Result<Listing, String>,
}

/// Blocking: background executor.
fn find(cwd: &Path, items: &[ChatItem], asked: Tab) -> Found {
    let base = git::review_base(cwd);
    let root = base
        .as_ref()
        .map_or_else(|| cwd.to_path_buf(), |b| b.root.clone());
    let turn = diff::this_turn(items, &root, |p| std::fs::read_to_string(p).ok());
    let tab = match diff::disabled(asked, base.as_ref()) {
        Some(_) => Tab::ThisTurn,
        None => asked,
    };
    let mut counts = [Some(turn.files.len() + turn.more), None, None];
    let mut listing = Ok(Listing {
        files: Vec::new(),
        more: 0,
    });
    let mut turn = Some(turn);
    if let Some(base) = &base {
        let against = base.merge_base.as_deref().filter(|_| base.has_head);
        for (tab_, from) in [(Tab::Uncommitted, Some("HEAD")), (Tab::Against, against)] {
            let Some(from) = from else { continue };
            counts[slot(tab_)] = git::tab_count(&base.root, from).ok();
            if tab == tab_ {
                listing = git::diff_tab(&base.root, from);
            }
        }
    }
    if tab == Tab::ThisTurn {
        listing = Ok(turn.take().unwrap_or(Listing {
            files: Vec::new(),
            more: 0,
        }));
    }
    Found {
        base,
        asked,
        tab,
        counts,
        listing,
    }
}

/// The line Open puts the caret on: the file's first change.
fn first_change(file: &ReviewFile) -> u32 {
    let (Body::Rows { rows, .. } | Body::Unnumbered(rows)) = &file.body else {
        return 1;
    };
    rows.iter()
        .find_map(|row| match row {
            DiffRow::Line { number, sign, .. } if *sign != ' ' => Some(*number as u32),
            _ => None,
        })
        .unwrap_or(1)
}

/// The end of the notice under the last file: "N more files not shown".
const MORE_FILES: &str = "not shown";
const ROW: f32 = 20.;

/// Whether the card of the file goes on after an item that is followed by `next`.
fn continues(next: Option<&Item>) -> bool {
    match next {
        Some(Item::Row { .. } | Item::Card(_) | Item::Box) => true,
        Some(Item::Notice(text)) => !text.ends_with(MORE_FILES),
        _ => false,
    }
}

/// What the list needs besides the rows: the comments, the pointer and the box.
struct Shown {
    listing: Rc<Listing>,
    items: Rc<Vec<Item>>,
    comments: Vec<ReviewComment>,
    root: PathBuf,
    /// The row the pointer is on.
    hover: Option<usize>,
    /// The lines tinted as the range being commented on: path, first, last.
    range: Option<(String, u32, u32)>,
    /// The box's field and the comment it edits.
    field: Option<(Entity<TextareaState>, Option<usize>)>,
}

/// Where a card or box indents to: past the gutter.
const INDENT: f32 = 62.;

fn comment_box(
    ix: usize,
    editing: bool,
    input: &Entity<TextareaState>,
    this: &WeakEntity<ReviewPane>,
    cx: &App,
) -> AnyElement {
    let blank = input.read(cx).value().trim().is_empty();
    let (hint, ok) = match editing {
        true => ("\u{2318}\u{21a9} saves it", "Save"),
        false => ("\u{2318}\u{21a9} adds it", "Add Comment"),
    };
    let (closing, adding, escaping) = (this.clone(), this.clone(), this.clone());
    let cancel = campo::button(
        Button::new("review-box-cancel")
            .label("Cancel")
            .on_click(move |_, _, cx| {
                closing.update(cx, |p, cx| p.close_box(cx)).ok();
            }),
        cx,
    );
    let add = campo::primary(
        Button::new("review-box-add")
            .label(ok)
            .disabled(blank)
            .on_click(move |_, _, cx| {
                adding.update(cx, |p, cx| p.submit(cx)).ok();
            }),
        cx,
    );
    v_flex()
        .id(("review-box", ix))
        .aria_label("Comment box")
        .test_support()
        .gap_2()
        .p_2()
        .ml(px(INDENT))
        .mr_3()
        .mb_2()
        .on_action(move |_: &Escape, _, cx| {
            escaping.update(cx, |p, cx| p.close_box(cx)).ok();
        })
        .child(
            div()
                .id("review-box-field")
                .aria_label("Comment")
                .test_support()
                .child(Textarea::new(input).aria_label("Comment")),
        )
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    said("review-box-hint", hint)
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(aurora::nevoa(cx)),
                )
                .child(h_flex().gap_2().child(cancel).child(add)),
        )
        .into_any_element()
}

fn card(
    ix: usize,
    c: usize,
    comment: &ReviewComment,
    this: &WeakEntity<ReviewPane>,
    cx: &App,
) -> AnyElement {
    let (editing, deleting) = (this.clone(), this.clone());
    let edit = Button::new(("review-edit", c))
        .ghost()
        .xsmall()
        .icon(Lucide::Pencil)
        .tooltip("Edit Comment")
        .accessibility_label("Edit Comment")
        .on_click(move |_, window, cx| {
            editing.update(cx, |p, cx| p.edit(c, window, cx)).ok();
        });
    let delete = Button::new(("review-delete", c))
        .ghost()
        .xsmall()
        .icon(Lucide::Trash)
        .tooltip("Delete Comment")
        .accessibility_label("Delete Comment")
        .on_click(move |_, _, cx| {
            deleting.update(cx, |p, cx| p.delete(c, cx)).ok();
        });
    v_flex()
        .id(("review-card", ix))
        .aria_label("Comment")
        .test_support()
        .ml(px(INDENT))
        .mr_3()
        .mb_2()
        .px_3()
        .py_2()
        .gap_2()
        .rounded(px(8.))
        .border_1()
        .border_color(aurora::borda(cx))
        .bg(aurora::noite(cx))
        .text_size(fonts::chat(cx, 13.))
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            said(("review-card-you", c), "You")
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(aurora::tinta(cx)),
                        )
                        .child(
                            said(
                                ("review-card-lines", c),
                                diff::range_words(comment.start, comment.end),
                            )
                            .text_color(aurora::nevoa(cx)),
                        ),
                )
                .child(h_flex().child(edit).child(delete)),
        )
        .child(
            said(("review-card-text", c), comment.text.clone())
                .whitespace_normal()
                .text_color(aurora::tinta(cx)),
        )
        .into_any_element()
}

/// One row of the list: the file cards sit on the recessed ground, as the chat's diff does.
fn item(ix: usize, shown: &Shown, this: &WeakEntity<ReviewPane>, cx: &App) -> AnyElement {
    let (listing, items, root) = (&shown.listing, &shown.items[..], &shown.root);
    let (added, removed) = (aurora::ok(cx), aurora::erro(cx));
    let code = |el: Div| {
        el.font_family(fonts::chat_code_family(cx))
            .font_features(fonts::mono_features(cx))
            .text_size(fonts::chat_code(cx, 12.))
            .line_height(px(ROW))
    };
    // Cards and boxes of a file sit in its card; those of "Not in this diff" do not.
    let in_file = items[..=ix]
        .iter()
        .rev()
        .find_map(|i| match i {
            Item::Header(_) => Some(true),
            Item::NotInDiff => Some(false),
            _ => None,
        })
        .unwrap_or(false);
    let in_card = match &items[ix] {
        Item::Header(_) | Item::Row { .. } => true,
        Item::Card(_) | Item::Box => in_file,
        Item::Notice(text) => !text.ends_with(MORE_FILES),
        _ => false,
    };
    let body = match &items[ix] {
        Item::Header(f) => {
            let file = &listing.files[*f];
            let counts = h_flex()
                .id(("review-counts", ix))
                .aria_label(format!("+{} \u{2212}{}", file.added, file.removed))
                .test_support()
                .gap_2()
                .child(div().text_color(added).child(format!("+{}", file.added)))
                .child(
                    div()
                        .text_color(removed)
                        .child(format!("\u{2212}{}", file.removed)),
                );
            code(h_flex())
                .gap_2()
                .pl_3()
                .pr_3()
                .py_1()
                .border_b_1()
                .border_color(aurora::borda(cx))
                .child(
                    said(("review-title", ix), diff::title(file))
                        .min_w_0()
                        .truncate()
                        .text_color(aurora::tinta(cx)),
                )
                .child(counts)
                .into_any_element()
        }
        Item::Row { file, row } => {
            let rows = match &listing.files[*file].body {
                Body::Rows { rows, .. } | Body::Unnumbered(rows) => rows.as_slice(),
                Body::Binary => &[],
            };
            match &rows[*row] {
                DiffRow::Gap => code(div())
                    .pl(px(44.))
                    .text_color(aurora::nevoa(cx))
                    .child("\u{22ef}")
                    .into_any_element(),
                DiffRow::Line { number, sign, text } => {
                    let numbered = matches!(listing.files[*file].body, Body::Rows { .. });
                    // Removed rows carry old numbers, and `Unnumbered` rows none.
                    let eligible = numbered && *sign != '-';
                    let (file, n) = (*file, *number as u32);
                    let picked = shown.range.as_ref().is_some_and(|(path, a, b)| {
                        eligible && *path == listing.files[file].path && (*a..=*b).contains(&n)
                    });
                    let (tint, ink) = match sign {
                        _ if picked => (Some(aurora::boreal(cx).alpha(0.2)), aurora::tinta_2(cx)),
                        '+' => (Some(added.alpha(0.16)), added),
                        '-' => (Some(removed.alpha(0.14)), removed),
                        _ => (None, aurora::tinta_2(cx)),
                    };
                    let sign_ink = match (*sign, picked) {
                        ('+', _) => added,
                        ('-', _) => removed,
                        _ => aurora::nevoa(cx),
                    };
                    let plus = div()
                        .id(("review-plus", ix))
                        .aria_label(format!("Comment on line {n}"))
                        .test_support()
                        .absolute()
                        .top(px(2.))
                        .right(px(6.))
                        .size(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(aurora::boreal(cx))
                        .child(
                            Icon::new(Lucide::Plus)
                                .size(px(11.))
                                .text_color(aurora::on_boreal(cx)),
                        );
                    let (starting, hovering, moving, dropping) =
                        (this.clone(), this.clone(), this.clone(), this.clone());
                    code(h_flex())
                        .id(("review-row", ix))
                        .test_support()
                        .items_start()
                        .min_h(px(ROW))
                        .when_some(tint, |el, tint| el.bg(tint))
                        .when(eligible, |el| {
                            el.on_hover(move |on, _, cx| {
                                hovering.update(cx, |p, cx| p.hover(ix, *on, cx)).ok();
                            })
                            .on_mouse_move(move |e, _, cx| {
                                let down = e.pressed_button == Some(MouseButton::Left);
                                moving
                                    .update(cx, |p, cx| p.drag_over(file, n, down, cx))
                                    .ok();
                            })
                            .on_mouse_up(
                                MouseButton::Left,
                                move |_, window, cx| {
                                    dropping
                                        .update(cx, |p, cx| p.drop_at(file, n, window, cx))
                                        .ok();
                                },
                            )
                        })
                        .child(
                            said(
                                ("review-number", ix),
                                if numbered {
                                    number.to_string()
                                } else {
                                    String::new()
                                },
                            )
                            .relative()
                            .w(px(44.))
                            .flex_none()
                            .pr_2()
                            .text_right()
                            .text_color(aurora::nevoa(cx))
                            .when(eligible, |el| {
                                el.cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                        starting.update(cx, |p, cx| p.begin(file, n, cx)).ok();
                                    })
                                    .when(shown.hover == Some(ix), |el| el.child(plus))
                            }),
                        )
                        .child(
                            said(("review-sign", ix), sign.to_string())
                                .w(px(18.))
                                .flex_none()
                                .text_color(sign_ink),
                        )
                        .child(
                            said(("review-text", ix), text.clone())
                                .flex_1()
                                .min_w_0()
                                .whitespace_normal()
                                .text_color(ink),
                        )
                        .into_any_element()
                }
            }
        }
        Item::Card(c) => match (shown.comments.get(*c), &shown.field) {
            (Some(_), Some((input, Some(e)))) if e == c => comment_box(ix, true, input, this, cx),
            (Some(comment), _) => card(ix, *c, comment, this, cx),
            _ => div().into_any_element(),
        },
        Item::Box => match &shown.field {
            Some((input, None)) => comment_box(ix, false, input, this, cx),
            _ => div().into_any_element(),
        },
        Item::NotInDiff => said("review-not-in-diff", diff::NOT_IN_DIFF)
            .px_3()
            .py_1()
            .text_size(fonts::ui(cx, 13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(aurora::tinta(cx))
            .into_any_element(),
        Item::MissingPath(path) => code(div())
            .px_3()
            .child(said(("review-missing", ix), path.clone()).text_color(aurora::tinta_2(cx)))
            .into_any_element(),
        Item::Notice(text) => {
            let file = items[..ix].iter().rev().find_map(|i| match i {
                Item::Header(f) => Some(*f),
                _ => None,
            });
            match (text.as_str(), file) {
                (diff::OPEN_FILE, Some(f)) => {
                    let file = &listing.files[f];
                    let (path, line) = (root.join(&file.path), first_change(file));
                    let this = this.clone();
                    div()
                        .id(("review-open-all", ix))
                        .on_click(move |_, _, cx| {
                            let event = ReviewEvent::OpenFile {
                                path: path.clone(),
                                line,
                            };
                            this.update(cx, |_, cx| cx.emit(event)).ok();
                        })
                        .aria_label(text.clone())
                        .test_support()
                        .child(text.clone())
                        .cursor_pointer()
                        .px_3()
                        .py_1()
                        .text_size(fonts::chat(cx, 12.))
                        .text_color(aurora::ceu(cx))
                        .into_any_element()
                }
                _ => said(("review-notice", ix), text.clone())
                    .px_3()
                    .py_1()
                    .text_size(fonts::chat(cx, 12.))
                    .text_color(aurora::nevoa(cx))
                    .into_any_element(),
            }
        }
    };
    let first = matches!(items[ix], Item::Header(_));
    let last = in_card && !continues(items.get(ix + 1));
    let wrapped = match in_card {
        true => div()
            .w_full()
            .bg(crate::terminal_view::ground(cx))
            .when(first, |el| el.rounded_t(px(10.)))
            .when(last, |el| el.rounded_b(px(10.)).pb_1())
            .child(body),
        false => div().w_full().child(body),
    };
    div()
        .px_4()
        .when(last || !in_card, |el| el.pb_3())
        .child(wrapped)
        .into_any_element()
}

pub(crate) struct ReviewPane {
    session: Option<Entity<ChatSession>>,
    tab: Tab,
    base: Option<ReviewBase>,
    counts: [Option<usize>; 3],
    listings: [Option<Result<Rc<Listing>, String>>; 3],
    /// A Git pass is running.
    running: bool,
    /// Something asked for a pass while one was running: one more follows it.
    pending: bool,
    settling: Option<Task<()>>,
    load: Option<Task<()>>,
    /// Passes started, for the tests.
    runs: usize,
    /// The shown tab's list rows.
    items: Rc<Vec<Item>>,
    list: ListState,
    /// The row the pointer is on.
    hover: Option<usize>,
    /// A gutter drag in progress.
    drag: Option<Drag>,
    /// The comment box that is open.
    open_box: Option<CommentBox>,
    /// A pass's result kept back while the box is open.
    held: Option<Found>,
    /// Follows the session's comments.
    watching: Option<Subscription>,
    /// The file `show` asked for, until its card sits on top.
    top: Option<String>,
}

/// A drag over the line numbers of one file.
struct Drag {
    file: usize,
    from: u32,
    to: u32,
}

struct CommentBox {
    path: String,
    start: u32,
    end: u32,
    /// The comment this box edits, or none for a new one.
    editing: Option<usize>,
    input: Entity<TextareaState>,
    _typing: Subscription,
}

impl EventEmitter<ReviewEvent> for ReviewPane {}

impl ReviewPane {
    pub(crate) fn new(
        session: Option<Entity<ChatSession>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut pane = Self {
            session,
            tab: Tab::Uncommitted,
            base: None,
            counts: [None; 3],
            listings: [None, None, None],
            running: false,
            pending: false,
            settling: None,
            load: None,
            runs: 0,
            items: Rc::new(Vec::new()),
            list: ListState::new(0, ListAlignment::Top, px(400.)),
            hover: None,
            drag: None,
            open_box: None,
            held: None,
            watching: None,
            top: None,
        };
        pane.watch(cx);
        pane.run(cx);
        pane
    }

    fn watch(&mut self, cx: &mut Context<Self>) {
        self.watching = self.session.as_ref().map(|session| {
            cx.subscribe(session, |this, _, event: &ChatEvent, cx| {
                if matches!(event, ChatEvent::CommentsChanged) {
                    this.comments_changed(cx);
                }
            })
        });
    }

    fn comments(&self, cx: &App) -> Vec<ReviewComment> {
        self.session
            .as_ref()
            .map(|s| s.read(cx).review_comments.clone())
            .unwrap_or_default()
    }

    fn set_comments(&self, comments: Vec<ReviewComment>, cx: &mut Context<Self>) {
        if let Some(session) = &self.session {
            session.update(cx, |s, cx| s.set_comments(comments, cx));
        }
    }

    /// The comments changed, here or elsewhere: the box may be stale, the cards moved.
    fn comments_changed(&mut self, cx: &mut Context<Self>) {
        let count = self.comments(cx).len();
        if self
            .open_box
            .as_ref()
            .is_some_and(|b| b.editing.is_some_and(|c| c >= count))
        {
            self.open_box = None;
        }
        self.relayout(true, cx);
        cx.notify();
    }

    /// Whether the open box holds text that closing would lose.
    fn holds_text(&self, cx: &App) -> bool {
        self.open_box
            .as_ref()
            .is_some_and(|b| !b.input.read(cx).value().trim().is_empty())
    }

    fn hover(&mut self, ix: usize, on: bool, cx: &mut Context<Self>) {
        let next = match on {
            true => Some(ix),
            false if self.hover == Some(ix) => None,
            false => self.hover,
        };
        if next != self.hover {
            self.hover = next;
            cx.notify();
        }
    }

    /// The gutter was pressed on line `n` of `file`.
    fn begin(&mut self, file: usize, n: u32, cx: &mut Context<Self>) {
        if self.holds_text(cx) {
            return;
        }
        self.drag = Some(Drag {
            file,
            from: n,
            to: n,
        });
        cx.notify();
    }

    fn drag_over(&mut self, file: usize, n: u32, down: bool, cx: &mut Context<Self>) {
        match (&mut self.drag, down) {
            (Some(d), true) if d.file == file && d.to != n => {
                d.to = n;
                cx.notify();
            }
            (Some(d), false) if d.from == d.to => {}
            (Some(_), false) => {
                self.drag = None;
                cx.notify();
            }
            _ => {}
        }
    }

    /// The button went up on line `n`: the box opens under the last line of the range.
    fn drop_at(&mut self, file: usize, n: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        let Some(Ok(listing)) = &self.listings[slot(self.tab)] else {
            return;
        };
        let to = if drag.file == file { n } else { drag.to };
        let path = listing.files[drag.file].path.clone();
        let (start, end) = (drag.from.min(to), drag.from.max(to));
        self.show_box(path, start, end, None, "", window, cx);
    }

    /// The button went up off the line numbers: the range ends where the drag last was.
    fn end_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(d) = &self.drag {
            let (file, n) = (d.file, d.to);
            self.drop_at(file, n, window, cx);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn show_box(
        &mut self,
        path: String,
        start: u32,
        end: u32,
        editing: Option<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 8));
        if !text.is_empty() {
            input.update(cx, |i, cx| i.set_value(text.to_string(), window, cx));
        }
        let typing =
            cx.subscribe_in(
                &input,
                window,
                |this, _, event: &InputEvent, _, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter {
                        secondary: true, ..
                    } => this.submit(cx),
                    _ => {}
                },
            );
        input.update(cx, |i, cx| i.focus(window, cx));
        self.open_box = Some(CommentBox {
            path,
            start,
            end,
            editing,
            input,
            _typing: typing,
        });
        self.relayout(true, cx);
        cx.notify();
    }

    /// Adds the typed comment, or saves the edit.
    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &self.open_box else {
            return;
        };
        let text = open.input.read(cx).value().trim().to_string();
        if text.is_empty() {
            return;
        }
        let mut comments = self.comments(cx);
        match open.editing {
            Some(c) if c < comments.len() => comments[c].text = text,
            Some(_) => return,
            None => comments.push(ReviewComment {
                path: open.path.clone(),
                start: open.start,
                end: open.end,
                text,
            }),
        }
        self.open_box = None;
        self.drag = None;
        self.set_comments(comments, cx);
        self.release(cx);
    }

    /// Closes the box without saving.
    fn close_box(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        self.open_box = None;
        self.relayout(true, cx);
        self.release(cx);
        cx.notify();
    }

    /// Applies the pass kept back while the box was open.
    fn release(&mut self, cx: &mut Context<Self>) {
        if let Some(held) = self.held.take() {
            self.found(held, cx);
        }
    }

    fn edit(&mut self, c: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.holds_text(cx) {
            return;
        }
        let Some(comment) = self.comments(cx).get(c).cloned() else {
            return;
        };
        self.show_box(
            comment.path,
            comment.start,
            comment.end,
            Some(c),
            &comment.text,
            window,
            cx,
        );
    }

    fn delete(&mut self, c: usize, cx: &mut Context<Self>) {
        let mut comments = self.comments(cx);
        if c >= comments.len() {
            return;
        }
        comments.remove(c);
        match self.open_box.as_ref().and_then(|b| b.editing) {
            Some(e) if e == c => self.open_box = None,
            Some(e) if e > c => {
                if let Some(b) = &mut self.open_box {
                    b.editing = Some(e - 1);
                }
            }
            _ => {}
        }
        self.set_comments(comments, cx);
        self.release(cx);
    }

    pub(crate) fn session(&self) -> Option<&Entity<ChatSession>> {
        self.session.as_ref()
    }

    pub(crate) fn set_session(
        &mut self,
        session: Option<Entity<ChatSession>>,
        cx: &mut Context<Self>,
    ) {
        if self.session == session {
            return;
        }
        self.session = session;
        self.base = None;
        self.counts = [None; 3];
        self.listings = [None, None, None];
        self.open_box = None;
        self.drag = None;
        self.held = None;
        self.hover = None;
        self.watch(cx);
        self.relayout(false, cx);
        self.run(cx);
        cx.notify();
    }

    /// The list rows of the shown tab; `keep` leaves the scroll where it is.
    fn relayout(&mut self, keep: bool, cx: &App) {
        let comments = self.comments(cx);
        let open = self
            .open_box
            .as_ref()
            .filter(|b| b.editing.is_none())
            .map(|b| diff::OpenBox {
                path: b.path.clone(),
                end: b.end,
            });
        let items = match &self.listings[slot(self.tab)] {
            Some(Ok(listing)) => diff::layout(listing, &comments, open.as_ref()),
            _ => Vec::new(),
        };
        let top = self.list.logical_scroll_top();
        self.list.reset(items.len());
        if keep && top.item_ix < items.len() {
            self.list.scroll_to(top);
        }
        self.items = Rc::new(items);
    }

    /// Where the shown files are, for opening them.
    fn root(&self, cx: &App) -> PathBuf {
        match (&self.base, &self.session) {
            (Some(base), _) => base.root.clone(),
            (None, Some(session)) => session.read(cx).cwd.clone(),
            (None, None) => PathBuf::new(),
        }
    }

    /// How many files the shown tab lists, once it has loaded.
    #[cfg(any(test, feature = "screenshot"))]
    pub(crate) fn count(&self) -> Option<usize> {
        match &self.listings[slot(self.tab)] {
            Some(Ok(listing)) => Some(listing.files.len() + listing.more),
            _ => None,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn runs(&self) -> usize {
        self.runs
    }

    /// How many rows the list has.
    #[cfg(test)]
    pub(crate) fn rows(&self) -> usize {
        self.items.len()
    }

    /// Scrolls the list down by `distance`: the picture's rows sit below the fold.
    #[cfg(feature = "screenshot")]
    pub(crate) fn scroll_by(&self, distance: gpui_kit::Pixels) {
        self.list.scroll_by(distance);
    }

    /// Scrolls the list to its last row and gives its index.
    #[cfg(test)]
    pub(crate) fn scroll_to_last(&self) -> usize {
        let last = self.items.len().saturating_sub(1);
        self.list.scroll_to(ListOffset {
            item_ix: last,
            offset_in_item: px(0.),
        });
        last
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn busy(&self) -> bool {
        self.running || self.pending || self.settling.is_some()
    }

    /// Reads the session's changes again once the changes settle.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.running {
            self.pending = true;
        } else if self.settling.is_none() {
            self.settling = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SETTLE).await;
                this.update(cx, |this, cx| this.run(cx)).ok();
            }));
        }
    }

    /// Runs Git now, or right after the run in progress.
    fn run(&mut self, cx: &mut Context<Self>) {
        self.settling = None;
        if self.running {
            self.pending = true;
            return;
        }
        let Some(session) = self.session.clone() else {
            self.load = None;
            return;
        };
        self.running = true;
        self.runs += 1;
        let (cwd, items) = session.read_with(cx, |s, _| (s.cwd.clone(), s.model.items.clone()));
        let asked = self.tab;
        let found = cx.background_spawn(async move { find(&cwd, &items, asked) });
        self.load = Some(cx.spawn(async move |this, cx| {
            let found = found.await;
            this.update(cx, |this, cx| {
                this.running = false;
                if this.session.as_ref() == Some(&session) {
                    this.found(found, cx);
                }
                if std::mem::take(&mut this.pending) {
                    this.run(cx);
                }
            })
            .ok();
        }));
    }

    fn found(&mut self, found: Found, cx: &mut Context<Self>) {
        // A box open over a tab already shown keeps its lines still; a first load is never held.
        if self.open_box.is_some() && self.listings[slot(found.tab)].is_some() {
            self.held = Some(found);
            return;
        }
        let listing = found.listing.map(Rc::new);
        let same = self.base == found.base
            && self.counts == found.counts
            && self.listings[slot(found.tab)]
                .as_ref()
                .is_some_and(|old| match (old, &listing) {
                    (Ok(old), Ok(new)) => old == new,
                    (Err(old), Err(new)) => old == new,
                    _ => false,
                });
        // A tab picked while the pass ran stays picked.
        let tab = match self.tab == found.asked {
            true => found.tab,
            false => self.tab,
        };
        if same && tab == self.tab {
            return;
        }
        let same_tab = tab == self.tab && found.tab == tab;
        self.base = found.base;
        self.counts = found.counts;
        self.tab = tab;
        self.listings[slot(found.tab)] = Some(listing);
        self.relayout(same_tab, cx);
        self.scroll_top();
        cx.notify();
    }

    /// Picks `tab` and puts `file`'s card (relative to the repository) on top, once it loads.
    #[cfg_attr(not(test), allow(dead_code))] // ponytail: Phase 5's file rows call it.
    pub(crate) fn show(&mut self, tab: Tab, file: &str, cx: &mut Context<Self>) {
        self.pick(tab, cx);
        self.top = Some(file.to_string());
        self.scroll_top();
        cx.notify();
    }

    fn scroll_top(&mut self) {
        let Some(file) = &self.top else { return };
        let Some(Ok(listing)) = &self.listings[slot(self.tab)] else {
            return;
        };
        let at = self
            .items
            .iter()
            .position(|item| matches!(item, Item::Header(i) if listing.files[*i].path == *file));
        if let Some(item_ix) = at {
            self.list.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.),
            });
            self.top = None;
        }
    }

    fn pick(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == self.tab || diff::disabled(tab, self.base.as_ref()).is_some() {
            return;
        }
        if !self.holds_text(cx) {
            self.open_box = None;
        }
        self.drag = None;
        self.held = None;
        self.tab = tab;
        self.relayout(false, cx);
        self.run(cx);
        cx.notify();
    }

    /// The bar that sends or discards the comments, when there are any.
    fn footer(&self, comments: &[ReviewComment], cx: &Context<Self>) -> Option<impl IntoElement> {
        let session = self.session.clone()?;
        if comments.is_empty() {
            return None;
        }
        let n = comments.len();
        let (agent, ready) = session.read_with(cx, |s, _| {
            (wai_settings::agent_label(&s.agent), s.can_send_comments())
        });
        let discard = campo::button(
            Button::new("review-discard")
                .label("Discard")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(ReviewEvent::Discard))),
            cx,
        );
        let send = campo::primary(
            Button::new("review-send")
                .label(diff::send_label(n, &agent))
                .disabled(!ready)
                .on_click(move |_, window, cx| {
                    session.update(cx, |s, cx| s.send_comments(window, cx));
                }),
            cx,
        );
        Some(
            h_flex()
                .flex_none()
                .justify_between()
                .items_center()
                .gap_2()
                .px_4()
                .py_3()
                .border_t_1()
                .border_color(aurora::borda(cx))
                .child(
                    said("review-footer", diff::footer(n))
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal()
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(aurora::nevoa(cx)),
                )
                .child(h_flex().flex_none().gap_2().child(discard).child(send)),
        )
    }

    fn default_branch(&self) -> &str {
        self.base.as_ref().map_or("main", |b| b.default.as_str())
    }

    fn tabs(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (track, raised) = (aurora::vidro(cx), aurora::noite_2(cx));
        let (on, off) = (aurora::tinta(cx), aurora::nevoa(cx));
        let default = self.default_branch().to_string();
        let side = |tab: Tab| {
            let shown = tab == self.tab;
            let tip = diff::disabled(tab, self.base.as_ref());
            let name = diff::tab_label(tab, &default);
            let count = self.counts[slot(tab)].filter(|_| tip.is_none());
            let label = match count {
                Some(n) => format!("{name} {n}"),
                None => name.clone(),
            };
            div()
                .id(tab_id(tab))
                .px_4()
                .h(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .gap_1()
                .whitespace_nowrap()
                .rounded_full()
                .text_size(fonts::ui(cx, 12.))
                .role(Role::Tab)
                .aria_label(label)
                .aria_selected(shown)
                .map(|el| match (&tip, shown) {
                    (Some(_), _) => el.text_color(off).opacity(0.5),
                    (None, true) => el
                        .bg(raised)
                        .text_color(on)
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer(),
                    (None, false) => el.text_color(off).cursor_pointer(),
                })
                .when_some(tip, |el, tip| {
                    el.aria_description(tip.clone())
                        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                })
                .child(
                    div()
                        .id(("review-tab-name", slot(tab)))
                        .truncate()
                        .test_support()
                        .child(name),
                )
                .when_some(count, |el, n| {
                    el.child(
                        div()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(off)
                            .child(n.to_string()),
                    )
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick(tab, cx)))
                .test_support()
        };
        // The mockup's `.seg.is-auto`: three equal columns as wide as the widest tab,
        // shrinking with a narrow pane, where the names get cut.
        h_flex().flex_none().px_4().mb_2().child(
            div()
                .grid()
                .grid_cols(TABS.len() as u16)
                .p(px(2.))
                .gap(px(2.))
                .rounded_full()
                .bg(track)
                .children(TABS.map(side)),
        )
    }
}

impl Render for ReviewPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let close = Button::new("review-close")
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip(CLOSE)
            .accessibility_label(CLOSE)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ReviewEvent::Close)));
        let header = h_flex()
            .flex_none()
            .justify_between()
            .px_4()
            .py_3()
            .child(
                said("review-title", "Review")
                    .text_size(fonts::ui(cx, 13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(aurora::tinta(cx)),
            )
            .child(close);
        let default = self.default_branch().to_string();
        let note = match &self.listings[slot(self.tab)] {
            None => Some("Loading changes\u{2026}".to_string()),
            Some(Err(e)) => Some(format!("Could not read the changes: {e}")),
            Some(Ok(l)) if l.files.is_empty() && l.more == 0 => {
                Some(diff::empty(self.tab, &default))
            }
            Some(Ok(_)) => None,
        };
        let comments = self.comments(cx);
        let range = match (&self.open_box, &self.drag, &self.listings[slot(self.tab)]) {
            (_, Some(d), Some(Ok(l))) => Some((
                l.files[d.file].path.clone(),
                d.from.min(d.to),
                d.from.max(d.to),
            )),
            (Some(b), None, _) => Some((b.path.clone(), b.start, b.end)),
            _ => None,
        };
        let field = self.open_box.as_ref().map(|b| (b.input.clone(), b.editing));
        let this = cx.weak_entity();
        let shown = match (&self.listings[slot(self.tab)], note.is_some()) {
            (Some(Ok(listing)), false) => Some(Rc::new(Shown {
                listing: listing.clone(),
                items: self.items.clone(),
                comments: comments.clone(),
                root: self.root(cx),
                hover: self.hover,
                range,
                field,
            })),
            _ => None,
        };
        let footer = self.footer(&comments, cx);
        // A row's own mouse-up takes the drag first; these catch a release anywhere else.
        v_flex()
            .size_full()
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.end_drag(window, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.end_drag(window, cx)),
            )
            .child(header)
            .when(self.session.is_none(), |el| {
                el.child(
                    said("review-note", NO_SESSION)
                        .px_4()
                        .text_size(fonts::ui(cx, 13.))
                        .text_color(aurora::nevoa(cx)),
                )
            })
            .when(self.session.is_some(), |el| {
                el.child(self.tabs(cx))
                    .when_some(note, |el, note| {
                        el.child(
                            said("review-note", note)
                                .px_4()
                                .text_size(fonts::ui(cx, 13.))
                                .text_color(aurora::nevoa(cx)),
                        )
                    })
                    .when_some(shown, |el, shown| {
                        el.child(
                            list(self.list.clone(), move |ix, _, cx| {
                                item(ix, &shown, &this, cx)
                            })
                            .flex_1()
                            .min_h_0(),
                        )
                    })
                    .children(footer)
            })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{TestAppContext, VisualTestContext};
    use wai_settings::Settings;

    use super::{NO_SESSION, ReviewEvent, ReviewPane, TABS, tab_id};
    use crate::app;
    use crate::chat::ChatSession;
    use crate::git::tests::{git, repo_with};
    use crate::workspace::Workspace;
    use crate::workspace::tests::click;
    use crate::workspace::tests::{review_sessions, wait_until};
    use gpui_kit::Entity;
    use gpui_kit::px;
    use std::path::{Path, PathBuf};

    use super::diff::Item;
    use gpui_kit::ElementId;
    use gpui_kit::test::ElementSnapshot;

    fn bare_pane(cx: &mut TestAppContext) -> (Entity<ReviewPane>, &mut VisualTestContext) {
        cx.update(|cx| app::init(&Settings::default(), cx));
        cx.add_window_view(|window, cx| ReviewPane::new(None, window, cx))
    }

    #[gpui_kit::test]
    fn rev_no_session_reads_open_a_session(cx: &mut TestAppContext) {
        let (_pane, cx) = bare_pane(cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find_by_label("Review");
            window.find_by_label(NO_SESSION);
        });
    }

    #[gpui_kit::test]
    fn rev_close_button_emits_close(cx: &mut TestAppContext) {
        let (pane, cx) = bare_pane(cx);
        let closed = Rc::new(RefCell::new(0));
        cx.update(|_, cx| {
            let closed = closed.clone();
            cx.subscribe(&pane, move |_, event: &ReviewEvent, _| {
                if matches!(event, ReviewEvent::Close) {
                    *closed.borrow_mut() += 1;
                }
            })
            .detach()
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find_by_label("Close Review, \u{2318}\u{2325}R");
        });
        click("review-close", cx);
        assert_eq!(*closed.borrow(), 1);
    }

    /// `n` sessions in `dirs` (the rest keep their folder) with Review open on the first.
    fn reviewing<'a>(
        n: usize,
        dirs: &[&Path],
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<ReviewPane>,
        Vec<Entity<ChatSession>>,
        &'a mut VisualTestContext,
    ) {
        let (workspace, cx) = review_sessions(n, cx);
        let sessions = workspace.read_with(cx, |w: &Workspace, _| w.sessions.clone());
        for (session, dir) in sessions.iter().zip(dirs) {
            session.update(cx, |s, _| s.cwd = dir.to_path_buf());
        }
        // Review shows the session last focused.
        workspace.update_in(cx, |w, window, cx| w.focus_pane(0, window, cx));
        crate::workspace::tests::toggle_review_pane(&workspace, cx);
        let pane = workspace.read_with(cx, |w, _| w.review().cloned().unwrap());
        (workspace, pane, sessions, cx)
    }

    fn seen(label: &str, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find_by_label(label).is_some()
        })
    }

    fn see(label: &str, cx: &mut VisualTestContext) {
        wait_until(cx, label, |cx| seen(label, cx));
    }

    fn tab(id: &'static str, cx: &mut VisualTestContext) -> gpui_kit::test::ElementSnapshot {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id)
        })
    }

    /// A repository on `feat` (one commit past `main`) with `a.txt` edited and `new.txt` untracked.
    fn feature_repo(tmp: &Path) -> PathBuf {
        let repo = repo_with(&tmp.join("repo"), &["feat"]);
        std::fs::write(repo.join("a.txt"), "changed").unwrap();
        std::fs::write(repo.join("new.txt"), "n").unwrap();
        repo
    }

    #[gpui_kit::test]
    fn rev_tabs_show_their_file_counts(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see("Against main 3", cx);
        see("Uncommitted 2", cx);
        see("This Turn 0", cx);
    }

    #[gpui_kit::test]
    fn rev_tabs_are_as_wide_as_the_widest_and_sit_left(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see("Against main 3", cx);
        let [turn, uncommitted, against] = TABS.map(|t| tab(tab_id(t), cx).bounds());
        for other in [uncommitted, against] {
            assert!((other.size.width - turn.size.width).abs() < px(0.5));
        }
        // Not stretched to the close button's column, and under the pane's title.
        let (close, title) = cx.update(|window, cx| {
            window.render_frame(cx);
            let title = window.find("review-title").bounds();
            (window.find("review-close").bounds(), title)
        });
        assert!(against.right() < close.left());
        assert!(
            (turn.left() - title.left()).abs() < px(4.),
            "{turn:?} {title:?}"
        );
    }

    #[gpui_kit::test]
    fn rev_tabs_shrink_into_a_narrow_review(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repos: Vec<_> = ["a", "b", "c"]
            .map(|name| feature_repo(&tmp.path().join(name)))
            .into();
        let (workspace, _pane, _sessions, cx) =
            reviewing(3, &[&repos[0], &repos[1], &repos[2]], cx);
        see("Against main 3", cx);
        let [turn, uncommitted, against] = TABS.map(|t| tab(tab_id(t), cx).bounds());
        let close = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("review-close").bounds()
        });
        assert!(
            against.right() <= close.right() + px(0.5),
            "{against:?} {close:?}"
        );
        for other in [uncommitted, against] {
            assert!((other.size.width - turn.size.width).abs() < px(0.5));
        }
        let name = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find(("review-tab-name", 2usize)).bounds()
            })
        };
        let cut = name(cx);
        assert!(cut.right() <= against.right());
        click("review-tab-against", cx);
        assert_eq!(tab("review-tab-against", cx).selected(), Some(true));
        // With the other sessions closed Review widens and the name gets its whole width back.
        workspace.update_in(cx, |w, window, cx| {
            w.close_pane(2, window, cx);
            w.close_pane(1, window, cx);
        });
        let whole = name(cx);
        assert!(
            cut.size.width + px(8.) < whole.size.width,
            "{cut:?} {whole:?}"
        );
    }

    #[gpui_kit::test]
    fn rev_review_opens_on_uncommitted(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see("Uncommitted 2", cx);
        assert_eq!(tab("review-tab-uncommitted", cx).selected(), Some(true));
        assert_eq!(tab("review-tab-this-turn", cx).selected(), Some(false));
        assert_eq!(tab("review-tab-against", cx).selected(), Some(false));
    }

    #[gpui_kit::test]
    fn rev_picking_a_tab_shows_its_diff(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see("new.txt", cx);
        assert!(
            !seen("feat.txt", cx),
            "Uncommitted does not list the branch's commit"
        );
        click("review-tab-against", cx);
        see("feat.txt", cx);
        assert_eq!(tab("review-tab-against", cx).selected(), Some(true));
    }

    #[gpui_kit::test]
    fn rev_switching_session_keeps_the_tab_or_falls_back(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (
            repo_with(&tmp.path().join("a"), &["feat"]),
            repo_with(&tmp.path().join("b"), &["other"]),
        );
        std::fs::write(b.join("extra.txt"), "x").unwrap();
        let plain = tmp.path().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        let (workspace, _pane, _sessions, cx) = reviewing(3, &[&a, &b, &plain], cx);
        see("Against main 1", cx);
        click("review-tab-against", cx);
        assert_eq!(tab("review-tab-against", cx).selected(), Some(true));
        workspace.update_in(cx, |w, window, cx| w.focus_pane(1, window, cx));
        see("Against main 2", cx);
        see("extra.txt", cx);
        assert_eq!(tab("review-tab-against", cx).selected(), Some(true), "kept");
        workspace.update_in(cx, |w, window, cx| w.focus_pane(2, window, cx));
        wait_until(cx, "This Turn", |cx| {
            tab("review-tab-this-turn", cx).selected() == Some(true)
        });
    }

    #[gpui_kit::test]
    fn rev_outside_git_selects_this_turn_and_disables_the_rest(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[tmp.path()], cx);
        wait_until(cx, "This Turn", |cx| {
            tab("review-tab-this-turn", cx).selected() == Some(true)
        });
        for id in ["review-tab-uncommitted", "review-tab-against"] {
            assert_eq!(
                tab(id, cx).description(),
                Some("Not a Git repository"),
                "{id}"
            );
        }
        click("review-tab-uncommitted", cx);
        assert_eq!(tab("review-tab-this-turn", cx).selected(), Some(true));
    }

    #[gpui_kit::test]
    fn rev_no_commits_lists_all_files_and_disables_against(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("fresh");
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-b", "main"]);
        std::fs::write(dir.join(".gitignore"), "skip.txt\n").unwrap();
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        std::fs::write(dir.join("b.txt"), "b").unwrap();
        std::fs::write(dir.join("skip.txt"), "s").unwrap();
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&dir], cx);
        see("Uncommitted 3", cx);
        let labels = |id: &'static str, cx: &mut VisualTestContext| -> Vec<_> {
            (0usize..6)
                .filter_map(|ix| {
                    cx.update(|window, cx| {
                        window.render_frame(cx);
                        window
                            .try_find((id, ix))
                            .map(|e| e.label().map(str::to_string))
                    })
                })
                .collect()
        };
        // The ignored skip.txt is not listed; `.gitignore` names it in its line.
        assert_eq!(
            labels("review-title", cx),
            [".gitignore", "a.txt", "b.txt"].map(|t| Some(t.to_string()))
        );
        let signs = labels("review-sign", cx);
        assert_eq!(signs.len(), 3, "one line per file");
        assert!(signs.iter().all(|s| s.as_deref() == Some("+")), "{signs:?}");
        assert_eq!(
            tab("review-tab-against", cx).description(),
            Some("No commits yet")
        );
    }

    #[gpui_kit::test]
    fn rev_unrelated_history_disables_against(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_with(&tmp.path().join("repo"), &[]);
        git(&repo, &["checkout", "--orphan", "other"]);
        git(&repo, &["commit", "-m", "unrelated"]);
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        wait_until(cx, "the tip", |cx| {
            tab("review-tab-against", cx).description().is_some()
        });
        assert_eq!(
            tab("review-tab-against", cx).description(),
            Some("No common commit with main")
        );
    }

    #[gpui_kit::test]
    fn rev_first_load_reads_loading_changes(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let other = repo_with(&tmp.path().join("other"), &[]);
        let (workspace, pane, sessions, cx) = reviewing(2, &[&other, &repo], cx);
        wait_until(cx, "idle", |cx| !pane.read_with(cx, |p, _| p.busy()));
        // Nothing runs between the switch and the frame: the tab has no result yet.
        let loading = cx.update(|window, cx| {
            pane.update(cx, |p, cx| p.set_session(Some(sessions[1].clone()), cx));
            window.render_frame(cx);
            window
                .try_find_by_label("Loading changes\u{2026}")
                .is_some()
        });
        assert!(loading, "it reads Loading changes\u{2026}");
        let _ = workspace;
        see("new.txt", cx);
        assert!(!seen("Loading changes\u{2026}", cx));
    }

    #[gpui_kit::test]
    fn rev_empty_tabs_read_their_words(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_with(&tmp.path().join("repo"), &[]);
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see("No uncommitted changes.", cx);
        click("review-tab-against", cx);
        see("No changes against main.", cx);
        click("review-tab-this-turn", cx);
        see("No turn has changed files yet.", cx);
    }

    #[gpui_kit::test]
    fn rev_git_failure_reads_its_first_error_line(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_with(&tmp.path().join("repo"), &[]);
        std::fs::write(repo.join(".git/index"), "not an index").unwrap();
        let out = std::process::Command::new("git")
            .args(["diff", "HEAD"])
            .current_dir(&repo)
            .output()
            .unwrap();
        let line = String::from_utf8_lossy(&out.stderr)
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap()
            .trim()
            .to_string();
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see(&format!("Could not read the changes: {line}"), cx);
    }

    #[gpui_kit::test]
    fn rev_refreshes_coalesce_into_one_run(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let (_workspace, pane, sessions, cx) = reviewing(2, &[&repo, &repo], cx);
        wait_until(cx, "idle", |cx| !pane.read_with(cx, |p, _| p.busy()));
        let before = pane.read_with(cx, |p, _| p.runs());
        cx.update(|_, cx| {
            pane.update(cx, |p, cx| {
                p.set_session(Some(sessions[1].clone()), cx);
                for _ in 0..5 {
                    p.refresh(cx);
                }
            });
        });
        wait_until(cx, "the runs", |cx| !pane.read_with(cx, |p, _| p.busy()));
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(pane.read_with(cx, |p, _| p.runs()) - before, 2);

        // Idle: refreshes inside the settling time make one run.
        let before = pane.read_with(cx, |p, _| p.runs());
        for _ in 0..5 {
            pane.update(cx, |p, cx| p.refresh(cx));
            cx.executor().advance_clock(super::SETTLE / 10);
            cx.run_until_parked();
        }
        wait_until(cx, "the run", |cx| !pane.read_with(cx, |p, _| p.busy()));
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(pane.read_with(cx, |p, _| p.runs()) - before, 1);
    }

    #[gpui_kit::test]
    fn rev_stale_result_is_dropped(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (
            repo_with(&tmp.path().join("a"), &[]),
            repo_with(&tmp.path().join("b"), &[]),
        );
        std::fs::write(a.join("a-only.txt"), "a").unwrap();
        std::fs::write(b.join("b-only.txt"), "b").unwrap();
        let c = repo_with(&tmp.path().join("c"), &[]);
        let (_workspace, pane, sessions, cx) = reviewing(3, &[&c, &a, &b], cx);
        wait_until(cx, "idle", |cx| !pane.read_with(cx, |p, _| p.busy()));
        cx.update(|_, cx| {
            pane.update(cx, |p, cx| {
                // A's run is in flight when the pane moves on to B.
                p.set_session(Some(sessions[1].clone()), cx);
                p.set_session(Some(sessions[2].clone()), cx);
            });
        });
        see("b-only.txt", cx);
        wait_until(cx, "idle", |cx| !pane.read_with(cx, |p, _| p.busy()));
        assert!(!seen("a-only.txt", cx), "A's result was dropped");
    }

    fn element(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> ElementSnapshot {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id)
        })
    }

    /// Review on a fresh repository holding `files` (name, bytes), none tracked.
    fn untracked<'a>(
        files: &[(String, Vec<u8>)],
        cx: &'a mut TestAppContext,
    ) -> (Entity<ReviewPane>, PathBuf, &'a mut VisualTestContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_with(&tmp.path().join("repo"), &[]);
        for (name, bytes) in files {
            std::fs::write(repo.join(name), bytes).unwrap();
        }
        let (_workspace, pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        std::mem::forget(tmp);
        (pane, repo, cx)
    }

    fn file(name: &str, text: &str) -> (String, Vec<u8>) {
        (name.to_string(), text.as_bytes().to_vec())
    }

    #[gpui_kit::test]
    fn cpr_show_picks_the_tab_and_puts_the_file_on_top(cx: &mut TestAppContext) {
        // Tall cards: a short list cannot scroll its last files to the top.
        let text: String = (0..80).map(|n| format!("line {n}\n")).collect();
        let files: Vec<_> = (0..8).map(|n| file(&format!("f{n}.txt"), &text)).collect();
        let (pane, _repo, cx) = untracked(&files, cx);
        see("f0.txt", cx);
        pane.update(cx, |p, cx| p.pick(super::Tab::ThisTurn, cx));
        pane.update(cx, |p, cx| p.show(super::Tab::Uncommitted, "f5.txt", cx));
        wait_until(cx, "the file on top", |cx| {
            pane.read_with(cx, |p, _| {
                let at = p.list.logical_scroll_top().item_ix;
                p.tab == super::Tab::Uncommitted
                    && matches!(p.items.get(at), Some(Item::Header(i))
                        if matches!(&p.listings[super::slot(super::Tab::Uncommitted)],
                            Some(Ok(l)) if l.files[*i].path == "f5.txt"))
            })
        });
    }

    #[gpui_kit::test]
    fn rev_file_header_reads_path_and_counts(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        std::fs::write(repo.join("a.txt"), "x\ny\n").unwrap();
        let (_workspace, _pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see("a.txt", cx);
        // a.txt lost its one line and gained two; new.txt is one added line.
        see("+2 \u{2212}1", cx);
        see("new.txt", cx);
        see("+1 \u{2212}0", cx);
    }

    #[gpui_kit::test]
    fn rev_rows_show_number_sign_and_text(cx: &mut TestAppContext) {
        let (_pane, _repo, cx) = untracked(&[file("f.txt", "alpha\nbeta\n")], cx);
        see("alpha", cx);
        let label = |id: &'static str, ix: usize, cx: &mut VisualTestContext| {
            element((id, ix), cx).label().map(str::to_string)
        };
        assert_eq!(label("review-number", 1, cx).as_deref(), Some("1"));
        assert_eq!(label("review-sign", 1, cx).as_deref(), Some("+"));
        assert_eq!(label("review-text", 1, cx).as_deref(), Some("alpha"));
        assert_eq!(label("review-number", 2, cx).as_deref(), Some("2"));
        assert_eq!(label("review-text", 2, cx).as_deref(), Some("beta"));
    }

    #[gpui_kit::test]
    fn rev_long_lines_wrap(cx: &mut TestAppContext) {
        let long = "word ".repeat(200);
        let (_pane, _repo, cx) = untracked(&[file("f.txt", &format!("{long}\nshort\n"))], cx);
        see("short", cx);
        let height = |ix: usize, cx: &mut VisualTestContext| {
            element(("review-row", ix), cx).bounds().size.height
        };
        assert!(height(1, cx) >= gpui_kit::px(40.), "the long line wraps");
        assert!(
            height(2, cx) <= gpui_kit::px(21.),
            "a short line stays on one row"
        );
    }

    #[gpui_kit::test]
    fn rev_binary_file_reads_binary_file_changed(cx: &mut TestAppContext) {
        let (_pane, _repo, cx) = untracked(&[("b.bin".to_string(), vec![0, 1, 2, 0, 255])], cx);
        see("b.bin", cx);
        see("Binary file changed", cx);
    }

    #[gpui_kit::test]
    fn rev_305_files_show_300_and_more_files_not_shown(cx: &mut TestAppContext) {
        let files: Vec<_> = (0..305)
            .map(|n| file(&format!("f{n:03}.txt"), "x\n"))
            .collect();
        let (pane, _repo, cx) = untracked(&files, cx);
        see("Uncommitted 305", cx);
        wait_until(cx, "the files", |cx| {
            pane.read_with(cx, |p, _| p.items.len()) > 300
        });
        let (headers, last, list) = pane.read_with(cx, |p, _| {
            let headers = p
                .items
                .iter()
                .filter(|i| matches!(i, Item::Header(_)))
                .count();
            (headers, p.items.len() - 1, p.list.clone())
        });
        assert_eq!(headers, 300);
        list.scroll_to(gpui_kit::ListOffset {
            item_ix: last,
            offset_in_item: gpui_kit::px(0.),
        });
        see("5 more files not shown", cx);
    }

    #[gpui_kit::test]
    fn rev_open_file_to_see_all_emits_open_file(cx: &mut TestAppContext) {
        let text: String = (1..=2500).map(|n| format!("line {n}\n")).collect();
        let (pane, repo, cx) = untracked(&[file("big.txt", &text)], cx);
        see("big.txt", cx);
        let opened = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let opened = opened.clone();
            cx.subscribe(&pane, move |_, event: &ReviewEvent, _| {
                if let ReviewEvent::OpenFile { path, line } = event {
                    opened.borrow_mut().push((path.clone(), *line));
                }
            })
            .detach()
        });
        let (last, list) = pane.read_with(cx, |p, _| (p.items.len() - 1, p.list.clone()));
        list.scroll_to(gpui_kit::ListOffset {
            item_ix: last,
            offset_in_item: gpui_kit::px(0.),
        });
        see(super::diff::OPEN_FILE, cx);
        click(("review-open-all", last), cx);
        assert_eq!(*opened.borrow(), vec![(repo.join("big.txt"), 1)]);
    }

    /// Where the open comment box sits in the list.
    fn box_ix(pane: &Entity<ReviewPane>, cx: &mut VisualTestContext) -> Option<usize> {
        pane.read_with(cx, |p, _| {
            p.items.iter().position(|i| matches!(i, Item::Box))
        })
    }

    fn hover(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.hover(id, cx);
            window.render_frame(cx);
        });
    }

    fn plus_seen(ix: usize, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(("review-plus", ix)).is_some()
        })
    }

    #[gpui_kit::test]
    fn rev_hover_shows_comment_plus_on_numbered_lines(cx: &mut TestAppContext) {
        let (_pane, _repo, cx) = untracked(&[file("f.txt", "alpha\nbeta\n")], cx);
        see("beta", cx);
        assert!(!plus_seen(1, cx) && !plus_seen(2, cx), "no plus at rest");
        hover(("review-row", 2usize), cx);
        assert!(plus_seen(2, cx), "the plus is on the hovered line");
        assert!(!plus_seen(1, cx), "and only there");
        assert_eq!(
            element(("review-plus", 2usize), cx).label(),
            Some("Comment on line 2")
        );
    }

    #[gpui_kit::test]
    fn rev_plus_opens_the_box_under_the_line(cx: &mut TestAppContext) {
        let (pane, _repo, cx) = untracked(&[file("f.txt", "alpha\nbeta\ngamma\n")], cx);
        see("gamma", cx);
        hover(("review-row", 2usize), cx);
        click(("review-plus", 2usize), cx);
        let ix = box_ix(&pane, cx).expect("the box is open");
        assert_eq!(ix, 3, "the box follows line 2");
        let (row, boxed) = (
            element(("review-row", 2usize), cx).bounds(),
            element(("review-box", ix), cx).bounds(),
        );
        assert!(boxed.top() >= row.bottom(), "the box sits under the line");
        assert!(
            element(("review-row", 4usize), cx).bounds().top() >= boxed.bottom(),
            "and the next line is below the box"
        );
    }

    #[gpui_kit::test]
    fn rev_drag_selects_a_range_and_opens_the_box_under_the_last(cx: &mut TestAppContext) {
        let (pane, _repo, cx) = untracked(&[file("f.txt", "a1\na2\na3\na4\n")], cx);
        see("a4", cx);
        // From the last line up to the first: the range is still 1 to 3 and ends at line 3.
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.drag_to(("review-number", 3usize), ("review-number", 1usize), cx);
        });
        let ix = box_ix(&pane, cx).expect("the box is open");
        assert_eq!(ix, 4, "the box follows line 3, the last of the range");
        let (row, boxed) = (
            element(("review-row", 3usize), cx).bounds(),
            element(("review-box", ix), cx).bounds(),
        );
        assert!(boxed.top() >= row.bottom());
        assert!(element(("review-row", 5usize), cx).bounds().top() >= boxed.bottom());
        let range = pane.read_with(cx, |p, _| p.open_box.as_ref().map(|b| (b.start, b.end)));
        assert_eq!(range, Some((1, 3)));
    }

    #[gpui_kit::test]
    fn rev_drag_released_off_the_numbers_still_opens_the_box(cx: &mut TestAppContext) {
        let (pane, _repo, cx) = untracked(&[file("f.txt", "a1\na2\na3\n")], cx);
        see("a3", cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.drag_to(("review-number", 2usize), "review-title", cx);
        });
        assert!(box_ix(&pane, cx).is_some(), "the box is open");
        // On its way up to the title the pointer crossed line 1.
        let range = pane.read_with(cx, |p, _| p.open_box.as_ref().map(|b| (b.start, b.end)));
        assert_eq!(range, Some((1, 2)));
    }

    #[gpui_kit::test]
    fn rev_no_gesture_on_removed_or_unnumbered_lines(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let (_workspace, pane, _sessions, cx) = reviewing(1, &[&repo], cx);
        see("changed", cx);
        let removed = (1..6)
            .find(|ix| element(("review-sign", *ix), cx).label() == Some("-"))
            .expect("a.txt lost its line");
        hover(("review-row", removed), cx);
        assert!(!plus_seen(removed, cx), "no plus on a removed line");
        cx.update(|window, cx| {
            window.drag_to(("review-number", removed), ("review-number", removed), cx);
        });
        assert!(box_ix(&pane, cx).is_none(), "a removed line takes no box");
        let added = removed + 1;
        assert_eq!(element(("review-sign", added), cx).label(), Some("+"));
        hover(("review-row", added), cx);
        assert!(plus_seen(added, cx), "the added line next to it does");

        // The rows of a file whose text moved carry no numbers.
        pane.update(cx, |p, cx| {
            let slot = super::slot(p.tab);
            if let Some(Ok(listing)) = &p.listings[slot] {
                use crate::chat::edits::DiffRow;
                let copy = |row: &DiffRow| match row {
                    DiffRow::Line { number, sign, text } => DiffRow::Line {
                        number: *number,
                        sign: *sign,
                        text: text.clone(),
                    },
                    DiffRow::Gap => DiffRow::Gap,
                };
                let files = (listing.files.iter())
                    .map(|f| super::ReviewFile {
                        path: f.path.clone(),
                        old_path: None,
                        added: f.added,
                        removed: f.removed,
                        body: match &f.body {
                            super::Body::Rows { rows, .. } => {
                                super::Body::Unnumbered(rows.iter().map(copy).collect())
                            }
                            _ => super::Body::Binary,
                        },
                    })
                    .collect();
                let moved = super::Listing { files, more: 0 };
                p.listings[slot] = Some(Ok(Rc::new(moved)));
            }
            p.relayout(false, cx);
            cx.notify();
        });
        let line = pane.read_with(cx, |p, _| {
            p.items
                .iter()
                .position(|i| matches!(i, Item::Row { .. }))
                .unwrap()
        });
        hover(("review-row", line), cx);
        assert!(!plus_seen(line, cx), "no plus without numbers");
        cx.update(|window, cx| {
            window.drag_to(("review-number", line), ("review-number", line), cx);
        });
        assert!(box_ix(&pane, cx).is_none());
    }

    /// Review on a repository of untracked `files`, with the session that is reviewed.
    fn commenting<'a>(
        files: &[(String, Vec<u8>)],
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<ReviewPane>,
        Entity<ChatSession>,
        PathBuf,
        &'a mut VisualTestContext,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_with(&tmp.path().join("repo"), &[]);
        for (name, bytes) in files {
            std::fs::write(repo.join(name), bytes).unwrap();
        }
        let (_workspace, pane, sessions, cx) = reviewing(1, &[&repo], cx);
        std::mem::forget(tmp);
        (pane, sessions[0].clone(), repo, cx)
    }

    /// Opens the box under list row `ix`, as the user does: hover it, click its "+".
    fn open_box(ix: usize, cx: &mut VisualTestContext) {
        hover(("review-row", ix), cx);
        click(("review-plus", ix), cx);
    }

    fn type_in(text: &str, cx: &mut VisualTestContext) {
        click("review-box-field", cx);
        cx.update(|window, cx| {
            window.input(text, cx);
            window.render_frame(cx);
        });
    }

    fn press(key: &str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.press(key, cx);
            window.render_frame(cx);
        });
    }

    fn comments(
        session: &Entity<ChatSession>,
        cx: &mut VisualTestContext,
    ) -> Vec<wai_settings::ReviewComment> {
        session.read_with(cx, |s, _| s.review_comments.clone())
    }

    #[gpui_kit::test]
    fn rev_box_shows_field_hint_and_buttons(cx: &mut TestAppContext) {
        let (pane, _session, _repo, cx) = commenting(&[file("f.txt", "alpha\nbeta\n")], cx);
        see("beta", cx);
        open_box(1, cx);
        assert!(box_ix(&pane, cx).is_some());
        element("review-box-field", cx);
        assert_eq!(
            element("review-box-hint", cx).label(),
            Some("\u{2318}\u{21a9} adds it")
        );
        assert_eq!(element("review-box-cancel", cx).label(), Some("Cancel"));
        assert_eq!(element("review-box-add", cx).label(), Some("Add Comment"));
    }

    #[gpui_kit::test]
    fn rev_blank_box_cannot_add(cx: &mut TestAppContext) {
        let (pane, session, _repo, cx) = commenting(&[file("f.txt", "alpha\nbeta\n")], cx);
        see("beta", cx);
        open_box(1, cx);
        assert_eq!(element("review-box-add", cx).disabled(), Some(true));
        press("cmd-enter", cx);
        type_in("   ", cx);
        assert_eq!(element("review-box-add", cx).disabled(), Some(true));
        press("cmd-enter", cx);
        assert!(comments(&session, cx).is_empty(), "blank text adds nothing");
        assert!(box_ix(&pane, cx).is_some(), "and the box stays");
        type_in("hi", cx);
        assert_ne!(element("review-box-add", cx).disabled(), Some(true));
    }

    #[gpui_kit::test]
    fn rev_add_shows_the_card_under_the_last_line(cx: &mut TestAppContext) {
        let (pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\na3\na4\n")], cx);
        see("a4", cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.drag_to(("review-number", 1usize), ("review-number", 2usize), cx);
        });
        type_in("rename this", cx);
        click("review-box-add", cx);
        let saved = comments(&session, cx);
        assert_eq!(saved.len(), 1);
        assert_eq!(
            (saved[0].path.as_str(), saved[0].start, saved[0].end),
            ("f.txt", 1, 2)
        );
        assert_eq!(saved[0].text, "rename this");
        assert!(box_ix(&pane, cx).is_none(), "the box closed");
        see("rename this", cx);
        let (row, card) = (
            element(("review-row", 2usize), cx).bounds(),
            element(("review-card", 3usize), cx).bounds(),
        );
        assert!(card.top() >= row.bottom(), "the card sits under line 2");
        assert!(element(("review-row", 4usize), cx).bounds().top() >= card.bottom());

        // ⌘↩ adds it the same way. Line 4 is list row 5, under the card.
        open_box(5, cx);
        type_in("and this", cx);
        press("cmd-enter", cx);
        let saved = comments(&session, cx);
        assert_eq!(saved.len(), 2);
        assert_eq!((saved[1].start, saved[1].end), (4, 4));
        assert_eq!(saved[1].text, "and this");
        assert!(
            box_ix(&pane, cx).is_none(),
            "\u{2318}\u{21a9} closed the box"
        );
        see("and this", cx);
    }

    #[gpui_kit::test]
    fn rev_cancel_and_escape_close_without_saving(cx: &mut TestAppContext) {
        let (pane, session, _repo, cx) = commenting(&[file("f.txt", "alpha\nbeta\n")], cx);
        see("beta", cx);
        open_box(1, cx);
        type_in("draft", cx);
        click("review-box-cancel", cx);
        assert!(box_ix(&pane, cx).is_none(), "Cancel closes the box");
        assert!(comments(&session, cx).is_empty());
        open_box(1, cx);
        type_in("draft", cx);
        press("escape", cx);
        assert!(box_ix(&pane, cx).is_none(), "Escape closes the box");
        assert!(comments(&session, cx).is_empty());
    }

    #[gpui_kit::test]
    fn rev_box_with_text_blocks_another(cx: &mut TestAppContext) {
        let (pane, _session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\na3\na4\n")], cx);
        see("a4", cx);
        open_box(1, cx);
        type_in("keep me", cx);
        // Line 2 is list row 3, under the box.
        hover(("review-row", 3usize), cx);
        click(("review-plus", 3usize), cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.drag_to(("review-number", 3usize), ("review-number", 4usize), cx);
        });
        let open = pane.read_with(cx, |p, _| p.open_box.as_ref().map(|b| (b.start, b.end)));
        assert_eq!(open, Some((1, 1)), "the box with text stays where it is");
        assert_eq!(box_ix(&pane, cx), Some(2));
    }

    #[gpui_kit::test]
    fn rev_empty_box_gives_way_to_a_new_one(cx: &mut TestAppContext) {
        let (pane, _session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\na3\na4\n")], cx);
        see("a4", cx);
        open_box(1, cx);
        // Line 2 is list row 3 now, under line 1's box.
        open_box(3, cx);
        let open = pane.read_with(cx, |p, _| p.open_box.as_ref().map(|b| (b.start, b.end)));
        assert_eq!(open, Some((2, 2)));
        assert_eq!(box_ix(&pane, cx), Some(3), "one box, under line 2");
    }

    #[gpui_kit::test]
    fn rev_open_box_holds_the_refresh(cx: &mut TestAppContext) {
        let (pane, _session, repo, cx) = commenting(&[file("f.txt", "alpha\nbeta\n")], cx);
        see("beta", cx);
        open_box(1, cx);
        std::fs::write(repo.join("f.txt"), "alpha\nbeta\ngamma\n").unwrap();
        pane.update(cx, |p, cx| p.refresh(cx));
        wait_until(cx, "the pass ends", |cx| {
            !pane.read_with(cx, |p, _| p.busy())
        });
        assert!(
            !seen("gamma", cx),
            "the new line waits while the box is open"
        );
        assert!(box_ix(&pane, cx).is_some());
        click("review-box-cancel", cx);
        see("gamma", cx);
    }

    #[gpui_kit::test]
    fn rev_picking_a_tab_drops_the_held_refresh(cx: &mut TestAppContext) {
        let (pane, _session, repo, cx) = commenting(&[file("f.txt", "alpha\nbeta\n")], cx);
        see("Uncommitted 1", cx);
        open_box(1, cx);
        type_in("keep me", cx);
        std::fs::write(repo.join("g.txt"), "g").unwrap();
        pane.update(cx, |p, cx| p.refresh(cx));
        wait_until(cx, "the held pass", |cx| {
            pane.read_with(cx, |p, _| p.held.is_some())
        });
        std::fs::write(repo.join("h.txt"), "h").unwrap();
        click("review-tab-against", cx);
        see("Uncommitted 3", cx);
        assert!(box_ix(&pane, cx).is_some(), "the box with text stays");
        click("review-box-cancel", cx);
        assert!(seen("Uncommitted 3", cx), "the older pass is not applied");
    }

    fn note(path: &str, start: u32, end: u32, text: &str) -> wai_settings::ReviewComment {
        wai_settings::ReviewComment {
            path: path.to_string(),
            start,
            end,
            text: text.to_string(),
        }
    }

    fn seed(
        session: &Entity<ChatSession>,
        comments: Vec<wai_settings::ReviewComment>,
        cx: &mut VisualTestContext,
    ) {
        session.update(cx, |s, cx| s.set_comments(comments, cx));
    }

    #[gpui_kit::test]
    fn rev_card_shows_you_lines_and_buttons(cx: &mut TestAppContext) {
        let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\na3\n")], cx);
        see("a3", cx);
        seed(&session, vec![note("f.txt", 1, 2, "rename it")], cx);
        see("rename it", cx);
        assert_eq!(
            element(("review-card-you", 0usize), cx).label(),
            Some("You")
        );
        assert_eq!(
            element(("review-card-lines", 0usize), cx).label(),
            Some(super::diff::range_words(1, 2).as_str())
        );
        assert_eq!(
            element(("review-edit", 0usize), cx).label(),
            Some("Edit Comment")
        );
        assert_eq!(
            element(("review-delete", 0usize), cx).label(),
            Some("Delete Comment")
        );
        let (row, card) = (
            element(("review-row", 2usize), cx).bounds(),
            element(("review-card", 3usize), cx).bounds(),
        );
        assert!(card.top() >= row.bottom(), "the card follows its last line");
    }

    #[gpui_kit::test]
    fn rev_edit_opens_the_box_with_the_text(cx: &mut TestAppContext) {
        let (pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
        see("a2", cx);
        seed(&session, vec![note("f.txt", 1, 1, "first draft")], cx);
        see("first draft", cx);
        click(("review-edit", 0usize), cx);
        let value = pane.read_with(cx, |p, cx| {
            p.open_box
                .as_ref()
                .map(|b| b.input.read(cx).value().to_string())
        });
        assert_eq!(value.as_deref(), Some("first draft"));
        assert_eq!(
            element("review-box-hint", cx).label(),
            Some("\u{2318}\u{21a9} saves it")
        );
        assert_eq!(element("review-box-add", cx).label(), Some("Save"));
        assert_eq!(element("review-box-cancel", cx).label(), Some("Cancel"));
        click("review-box-cancel", cx);
        assert_eq!(
            comments(&session, cx)[0].text,
            "first draft",
            "Cancel keeps it"
        );
        see("first draft", cx);

        // ⌘↩ saves it.
        click(("review-edit", 0usize), cx);
        click("review-box-field", cx);
        press("cmd-a", cx);
        cx.update(|window, cx| window.input("saved by keys", cx));
        press("cmd-enter", cx);
        assert_eq!(comments(&session, cx)[0].text, "saved by keys");
        assert!(pane.read_with(cx, |p, _| p.open_box.is_none()));
        see("saved by keys", cx);
    }

    #[gpui_kit::test]
    fn rev_saved_edit_shows_the_new_text(cx: &mut TestAppContext) {
        let (pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
        see("a2", cx);
        seed(&session, vec![note("f.txt", 1, 1, "first draft")], cx);
        see("first draft", cx);
        click(("review-edit", 0usize), cx);
        click("review-box-field", cx);
        press("cmd-a", cx);
        cx.update(|window, cx| window.input("second draft", cx));
        click("review-box-add", cx);
        assert_eq!(comments(&session, cx).len(), 1);
        assert_eq!(comments(&session, cx)[0].text, "second draft");
        assert!(pane.read_with(cx, |p, _| p.open_box.is_none()));
        see("second draft", cx);
        assert!(!seen("first draft", cx));
    }

    #[gpui_kit::test]
    fn rev_delete_removes_the_comment(cx: &mut TestAppContext) {
        let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
        see("a2", cx);
        seed(
            &session,
            vec![note("f.txt", 1, 1, "one"), note("f.txt", 2, 2, "two")],
            cx,
        );
        see("two", cx);
        click(("review-delete", 0usize), cx);
        let left = comments(&session, cx);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].text, "two");
        assert!(!seen("one", cx), "the card is gone at once");
        see("two", cx);
    }

    #[gpui_kit::test]
    fn rev_comments_show_in_every_tab_with_their_line(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = feature_repo(tmp.path());
        let (_workspace, _pane, sessions, cx) = reviewing(1, &[&repo], cx);
        see("new.txt", cx);
        seed(
            &sessions[0],
            vec![
                note("new.txt", 1, 1, "on the new file"),
                note("feat.txt", 1, 1, "on the branch file"),
            ],
            cx,
        );
        see("on the new file", cx);
        see(super::diff::NOT_IN_DIFF, cx);
        see("feat.txt", cx);
        see("on the branch file", cx);
        click("review-tab-against", cx);
        see("on the branch file", cx);
        assert!(
            !seen(super::diff::NOT_IN_DIFF, cx),
            "feat.txt is in this diff, under its line"
        );
        see("on the new file", cx);
    }

    fn user_messages(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> usize {
        session.read_with(cx, |s, _| {
            s.model
                .items
                .iter()
                .filter(|i| matches!(i, crate::chat::ChatItem::User { .. }))
                .count()
        })
    }

    #[gpui_kit::test]
    fn rev_footer_counts_and_names_the_agent(cx: &mut TestAppContext) {
        let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\na2\n")], cx);
        see("a2", cx);
        seed(
            &session,
            vec![note("f.txt", 1, 1, "one"), note("f.txt", 2, 2, "two")],
            cx,
        );
        see(&super::diff::footer(2), cx);
        let agent = session.read_with(cx, |s, _| wai_settings::agent_label(&s.agent));
        assert_eq!(
            element("review-send", cx).label(),
            Some(super::diff::send_label(2, &agent).as_str())
        );
        assert_eq!(element("review-discard", cx).label(), Some("Discard"));
        click(("review-delete", 0usize), cx);
        see(&super::diff::footer(1), cx);
        assert_eq!(
            element("review-send", cx).label(),
            Some(super::diff::send_label(1, &agent).as_str())
        );
    }

    #[gpui_kit::test]
    fn rev_no_comments_no_footer(cx: &mut TestAppContext) {
        let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\n")], cx);
        see("a1", cx);
        assert!(cx.update(|window, cx| {
            window.render_frame(cx);
            ["review-footer", "review-send", "review-discard"]
                .iter()
                .all(|id| window.try_find(*id).is_none())
        }));
        seed(&session, vec![note("f.txt", 1, 1, "one")], cx);
        see("one", cx);
        element("review-footer", cx);
    }

    #[gpui_kit::test]
    fn rev_send_is_disabled_while_the_session_cannot_take_it(cx: &mut TestAppContext) {
        let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\n")], cx);
        see("a1", cx);
        seed(&session, vec![note("f.txt", 1, 1, "one")], cx);
        see("one", cx);
        assert_ne!(element("review-send", cx).disabled(), Some(true));
        let before = user_messages(&session, cx);
        let id = session.read_with(cx, |s, _| s.id.clone());
        type Block = fn(&mut ChatSession, &mut gpui_kit::Context<ChatSession>);
        let cases: [(&str, Block); 4] = [
            ("starting", |s, _| s.id.clear()),
            ("an approval or a question", |s, _| {
                s.model.state = crate::chat::TurnState::NeedsYou
            }),
            ("in error", |s, _| {
                s.model.state = crate::chat::TurnState::Error("boom".into())
            }),
            ("in the terminal", |s, cx| {
                s.open_terminal(Some("/bin/cat".into()), true, cx)
            }),
        ];
        for (why, block) in cases {
            session.update(cx, |s, cx| {
                block(s, cx);
                cx.notify();
            });
            assert_eq!(element("review-send", cx).disabled(), Some(true), "{why}");
            click("review-send", cx);
            assert_eq!(comments(&session, cx).len(), 1, "nothing was sent: {why}");
            assert_eq!(user_messages(&session, cx), before, "{why}");
            session.update(cx, |s, cx| {
                s.id = id.clone();
                s.model.state = crate::chat::TurnState::Idle;
                cx.notify();
            });
        }
    }

    #[gpui_kit::test]
    fn rev_double_send_sends_one_message(cx: &mut TestAppContext) {
        let (_pane, session, _repo, cx) = commenting(&[file("f.txt", "a1\n")], cx);
        see("a1", cx);
        seed(&session, vec![note("f.txt", 1, 1, "one")], cx);
        see("one", cx);
        let before = user_messages(&session, cx);
        let at = element("review-send", cx).bounds().center();
        cx.simulate_click(at, Default::default());
        cx.simulate_click(at, Default::default());
        assert_eq!(user_messages(&session, cx), before + 1, "one message went");
        assert!(comments(&session, cx).is_empty(), "and the comments left");
    }
}
