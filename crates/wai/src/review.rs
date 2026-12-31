//! Review: what a session changed, on one page: what to commit, its pull request, and its files
//! with the lines of each.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Escape, InputEvent, Textarea, TextareaState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::agents_view::{EDGE, GLYPH_GAP, icon_glyph, link_row, plus_minus, pull_request_section};
use crate::appearance::fonts;
use crate::aurora;
use crate::campo;
use crate::chat::{ChatEvent, ChatItem, ChatSession};
use crate::git::{self, ReviewBase};
use crate::sidebar::Spinning;
use crate::source_control::rules::{self, Group, GroupKind, Row, Status};
use crate::source_control::{SourceControl, view};
use wai_settings::ReviewComment;

pub(crate) mod diff;

use crate::chat::edits::DiffRow;
use diff::{Body, Item, Listing, ReviewFile, Tab, Words};

pub(crate) const NO_SESSION: &str = "Open a session to review its changes.";
const CLOSE: &str = "Close review, \u{2318}\u{2325}R";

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

/// How wide `text` is in the interface's 12 px semibold: a button's label, the chosen tab.
fn text_width(text: &str, window: &Window, cx: &App) -> Pixels {
    let run = TextRun {
        len: text.len(),
        font: Font {
            weight: FontWeight::SEMIBOLD,
            ..font(cx.theme().font_family.clone())
        },
        color: aurora::tinta(cx),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let text = text.to_string().into();
    let size = fonts::ui(cx, 12.);
    let line = window.text_system().shape_line(text, size, &[run], None);
    line.width()
}

const TABS: [Tab; 3] = [Tab::ThisTurn, Tab::Uncommitted, Tab::Against];
/// A tab's side padding with its hairline, and the least it takes in a narrow pane.
const TAB_PAD: f32 = 16.;
const TAB_PAD_MIN: f32 = 7.;
/// Between a tab's name and its count.
const TAB_GAP: f32 = 4.;
/// The tabs' track around and between them.
const TRACK: f32 = 2.;
/// A `campo::button`'s two side paddings, with some slack.
const BUTTON_PAD: f32 = 28.;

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
    /// The tab the listing is of: the asked one, or This turn when that is disabled.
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

const ROW: f32 = 20.;

/// What the files need besides their items: the comments, the pointer and the box.
struct Shown {
    groups: Rc<Vec<Group>>,
    /// The tab's diff, once it is read.
    listing: Option<Rc<Listing>>,
    items: Rc<Vec<Item>>,
    /// The keyboard's place on each file, by path.
    files: Rc<HashMap<String, FocusHandle>>,
    source_control: Option<Entity<SourceControl>>,
    comments: Vec<ReviewComment>,
    root: PathBuf,
    /// The row the pointer is on.
    hover: Option<usize>,
    /// The lines tinted as the range being commented on: path, first, last.
    range: Option<(String, u32, u32)>,
    /// The box's field and the comment it edits.
    field: Option<(Entity<TextareaState>, Option<usize>)>,
    /// Where the comments start.
    indent: Pixels,
    /// A card beside the pane waits for the user (`Workspace::card_waits`).
    card_waits: bool,
}

/// A file card's side padding.
const PAD: f32 = 12.;
/// The air over, between and under the comments of a file card.
const AIR: f32 = 8.;
/// Where a comment indents to: past the line numbers and the signs.
const INDENT: f32 = 62.;
/// The least room a comment keeps there.
const COMMENT: f32 = 240.;

/// Where the comments start in a pane `width` wide: at the code, or, in a narrow one, at the
/// file's name.
fn indent(width: Pixels) -> Pixels {
    match width - px(2. * EDGE + INDENT + PAD) < px(COMMENT) {
        true => px(PAD),
        false => px(INDENT),
    }
}

fn comment_box(
    ix: usize,
    editing: bool,
    input: &Entity<TextareaState>,
    shown: &Shown,
    this: &WeakEntity<ReviewPane>,
    cx: &App,
) -> AnyElement {
    let blank = input.read(cx).value().trim().is_empty();
    let (hint, ok) = match editing {
        true => ("\u{2318}\u{21a9} saves it", "Save"),
        false => ("\u{2318}\u{21a9} adds it", "Add comment"),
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
    let add = Button::new("review-box-add")
        .label(ok)
        .disabled(blank)
        .on_click(move |_, _, cx| {
            adding.update(cx, |p, cx| p.submit(cx)).ok();
        });
    let add = match shown.card_waits {
        true => campo::button(add, cx),
        false => campo::primary(add, cx),
    };
    v_flex()
        .id(("review-box", ix))
        .aria_label("Comment box")
        .test_support()
        .gap_2()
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
            // A pane too narrow for one line puts the buttons under the hint.
            h_flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    said("review-box-hint", hint)
                        .flex_1()
                        .min_w(px(72.))
                        .whitespace_nowrap()
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(aurora::nevoa(cx)),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .flex_wrap()
                        .justify_end()
                        .max_w_full()
                        .ml_auto()
                        .gap_2()
                        .child(cancel)
                        .child(add.max_w_full()),
                ),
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
        .tooltip("Edit comment")
        .accessibility_label("Edit comment")
        .on_click(move |_, window, cx| {
            editing.update(cx, |p, cx| p.edit(c, window, cx)).ok();
        });
    let delete = Button::new(("review-delete", c))
        .ghost()
        .xsmall()
        .icon(Lucide::Trash)
        .tooltip("Delete comment")
        .accessibility_label("Delete comment")
        .on_click(move |_, _, cx| {
            deleting.update(cx, |p, cx| p.delete(c, cx)).ok();
        });
    v_flex()
        .id(("review-card", ix))
        .aria_label("Comment")
        .test_support()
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
                .gap_1()
                .items_center()
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .child(
                            said(("review-card-you", c), "You")
                                .flex_none()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(aurora::tinta(cx)),
                        )
                        .child(
                            said(
                                ("review-card-lines", c),
                                diff::range_words(comment.start, comment.end),
                            )
                            .min_w_0()
                            .truncate()
                            .text_color(aurora::nevoa(cx)),
                        ),
                )
                .child(h_flex().flex_none().child(edit).child(delete)),
        )
        .child(
            said(("review-card-text", c), comment.text.clone())
                .whitespace_normal()
                .text_color(aurora::tinta(cx)),
        )
        .into_any_element()
}

/// The hover group of a file's row: its buttons follow it.
const FILE_ROW: &str = "review-file";

/// A file's row, at `ix`: a click opens or folds the lines under it. Of the files that Source
/// control sorts it has the letter, and the buttons over its counts.
fn file_row(
    ix: usize,
    group: &Group,
    file: &Row,
    shown: &Shown,
    this: &WeakEntity<ReviewPane>,
    cx: &App,
) -> AnyElement {
    let open = shown.items.get(ix + 1).is_some_and(Item::in_file);
    let id = format!("sc-row-{}-{}", group.title, file.path);
    let [row, path, name, folder, counts, icon]: [ElementId; 6] = match group.kind {
        GroupKind::Diff => [
            "review-file",
            "review-title",
            "review-name",
            "review-folder",
            "review-counts",
            "review-chevron",
        ]
        .map(|name| (name, ix).into()),
        _ => ["", "-path", "-name", "-folder", "-counts", "-icon"]
            .map(|part| format!("{id}{part}").into()),
    };
    let title = diff::title(file);
    let place = match &file.from {
        Some(from) if file.folder.is_empty() => format!("was {from}"),
        Some(from) => format!("{}, was {from}", file.folder),
        None => file.folder.clone(),
    };
    let muted = aurora::nevoa(cx);
    let small = fonts::ui(cx, 12.);
    let line = campo::file_line([name, folder], &file.name, &place, px(28.), small, cx)
        .id(path)
        .when(title != file.name, |el| el.aria_label(title.clone()))
        .test_support()
        .tooltip(campo::tip(&match &file.parts {
            Some(parts) => format!("{title}, {parts}"),
            None => title.clone(),
        }));
    // A folded file says that it has comments.
    let said = (shown.comments.iter()).filter(|c| !open && c.path == file.path);
    let comments = Some(said.count()).filter(|n| *n > 0).map(|n| {
        h_flex()
            .id(("review-comments", ix))
            .aria_label(diff::comments(n))
            .test_support()
            .flex_none()
            .gap(px(3.))
            .text_size(small)
            .text_color(muted)
            .child(Icon::new(Lucide::MessageSquare).size(px(12.)))
            .child(n.to_string())
    });
    // The buttons take the place of the counts and the letter.
    let sorted = group.kind != GroupKind::Diff;
    let lines = plus_minus((file.added, file.removed), cx)
        .id(counts)
        .aria_label(format!("+{} \u{2212}{}", file.added, file.removed))
        .test_support()
        .when(sorted, |el| el.group_hover(FILE_ROW, |el| el.opacity(0.)));
    let letter = file.letter.map(|letter| {
        div()
            .id(format!("{id}-letter"))
            .aria_label(letter.to_string())
            .test_support()
            .group_hover(FILE_ROW, |el| el.opacity(0.))
            .w(px(16.))
            .text_right()
            .text_size(small)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(match letter {
                'A' | 'U' => aurora::ok(cx),
                _ => aurora::tinta_2(cx),
            })
            .child(letter.to_string())
    });
    let actions = shown
        .source_control
        .as_ref()
        .filter(|_| sorted)
        .map(|sc| view::file_actions(group.kind, &id, FILE_ROW, &file.path, sc, cx));
    let end = h_flex()
        .relative()
        .flex_none()
        .h_full()
        .justify_end()
        .min_w(view::acts_width(group.kind))
        .gap(px(6.))
        .child(lines)
        .children(letter)
        .children(actions);
    let (toggling, stepping, at) = (this.clone(), this.clone(), file.path.clone());
    let chevron = if open {
        Lucide::ChevronDown
    } else {
        Lucide::ChevronRight
    };
    link_row(row, cx)
        .when_some(shown.files.get(&file.path), |el, focus| {
            el.track_focus(focus)
        })
        .group(FILE_ROW)
        .aria_expanded(open)
        .aria_label(format!(
            "{title}, {} added, {} removed",
            file.added, file.removed
        ))
        .when_some(file.parts.clone(), |el, parts| el.aria_description(parts))
        .test_support()
        .gap(px(GLYPH_GAP))
        .text_color(aurora::tinta(cx))
        .child(icon_glyph(chevron, muted).id(icon).test_support())
        .child(line)
        .children(comments)
        .child(end)
        .on_click(move |_, _, cx| {
            toggling.update(cx, |p, cx| p.toggle(&at, cx)).ok();
        })
        .on_key_down(move |event, window, cx| {
            let key = &event.keystroke;
            let down = match key.key.as_str() {
                _ if key.modifiers.modified() => return,
                "down" => true,
                "up" => false,
                _ => return,
            };
            cx.stop_propagation();
            stepping
                .update(cx, |p, cx| p.step(ix, down, window, cx))
                .ok();
        })
        .into_any_element()
}

/// One item of the files: the lines of an open one sit on the recessed ground, as the chat's diff
/// does.
fn item(ix: usize, shown: &Shown, this: &WeakEntity<ReviewPane>, cx: &App) -> AnyElement {
    let (items, root) = (&shown.items[..], &shown.root);
    let files = shown.listing.as_ref().map_or(&[][..], |l| &l.files);
    let (added, removed) = (aurora::ok(cx), aurora::erro(cx));
    let code = |el: Div| {
        el.font_family(fonts::chat_code_family(cx))
            .font_features(fonts::mono_features(cx))
            .text_size(fonts::chat_code(cx, 12.))
            .line_height(px(ROW))
    };
    // Cards and boxes of a file sit in its card; those of "Not in this diff" do not.
    let in_card = match &items[ix] {
        Item::Row { .. } | Item::Notice(_) => true,
        Item::Card(_) | Item::Box => (items[..ix].iter().rev())
            .find_map(|i| match i {
                Item::File { .. } => Some(true),
                Item::NotInDiff => Some(false),
                _ => None,
            })
            .unwrap_or(false),
        _ => false,
    };
    let body = match &items[ix] {
        Item::Group(g) => {
            let Some(sc) = &shown.source_control else {
                return div().into_any_element();
            };
            return div()
                .px(px(EDGE))
                .when(ix > 0, |el| el.pt(px(12.)))
                .child(view::heading(&shown.groups[*g], sc, cx))
                .into_any_element();
        }
        Item::File { group, row } => {
            let group = &shown.groups[*group];
            let row = file_row(ix, group, &group.rows[*row], shown, this, cx);
            return div().px(px(EDGE)).child(row).into_any_element();
        }
        Item::More(g) => {
            let group = &shown.groups[*g];
            let id: ElementId = match group.kind {
                GroupKind::Diff => ("review-notice", ix).into(),
                _ => format!("sc-group-{}-more", group.title).into(),
            };
            return said(id, group.more_label().unwrap_or_default())
                .px(px(EDGE))
                // Under the names.
                .pl(px(EDGE + 18. + GLYPH_GAP))
                .py(px(6.))
                .text_size(fonts::ui(cx, 13.))
                .text_color(aurora::nevoa(cx))
                .into_any_element();
        }
        Item::Row { file, row } => {
            let rows = match &files[*file].body {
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
                    let numbered = matches!(files[*file].body, Body::Rows { .. });
                    // Removed rows carry old numbers, and `Unnumbered` rows none.
                    let eligible = numbered && *sign != '-';
                    let (file, n) = (*file, *number as u32);
                    let picked = shown.range.as_ref().is_some_and(|(path, a, b)| {
                        eligible && *path == files[file].path && (*a..=*b).contains(&n)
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
            (Some(_), Some((input, Some(e)))) if e == c => {
                comment_box(ix, true, input, shown, this, cx)
            }
            (Some(comment), _) => card(ix, *c, comment, this, cx),
            _ => div().into_any_element(),
        },
        Item::Box => match &shown.field {
            Some((input, None)) => comment_box(ix, false, input, shown, this, cx),
            _ => div().into_any_element(),
        },
        Item::NotInDiff => said("review-not-in-diff", diff::NOT_IN_DIFF)
            .pt(px(18.))
            .text_size(fonts::ui(cx, 12.5))
            .text_color(aurora::nevoa(cx))
            .into_any_element(),
        Item::MissingPath(path) => code(div())
            .child(said(("review-missing", ix), path.clone()).text_color(aurora::tinta_2(cx)))
            .into_any_element(),
        Item::Notice(text) => {
            let file = items[..ix].iter().rev().find_map(|i| i.file(&shown.groups));
            match (text.as_str(), file) {
                (diff::OPEN_FILE, Some(file)) => {
                    let read = files.iter().find(|f| f.path == file.path);
                    let (path, line) = (root.join(&file.path), read.map_or(1, first_change));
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
                        .px(px(PAD))
                        .py_1()
                        .text_size(fonts::chat(cx, 12.))
                        .text_color(aurora::ceu(cx))
                        .into_any_element()
                }
                _ => said(("review-notice", ix), text.clone())
                    .px(px(PAD))
                    .py_1()
                    .text_size(fonts::chat(cx, 12.))
                    .text_color(aurora::nevoa(cx))
                    .into_any_element(),
            }
        }
    };
    let comment = |item: &Item| matches!(item, Item::Card(_) | Item::Box);
    let body = match comment(&items[ix]) {
        // Its air is padding: a margin would leave a gap in the file card's fill.
        true => div()
            .pl(shown.indent)
            .pr(px(PAD))
            .when(in_card, |el| el.pb(px(AIR)))
            .when(in_card && !comment(&items[ix - 1]), |el| el.pt(px(AIR)))
            .child(body)
            .into_any_element(),
        false => body,
    };
    if !in_card {
        return div().px(px(EDGE)).pb_3().child(body).into_any_element();
    }
    let first = items[ix - 1].file(&shown.groups).is_some();
    let last = !items.get(ix + 1).is_some_and(Item::in_file);
    div()
        .px(px(EDGE))
        .when(first, |el| el.pt(px(4.)))
        .when(last, |el| el.pb_3())
        .child(
            div()
                .w_full()
                .bg(crate::terminal_view::ground(cx))
                .when(first, |el| el.rounded_t(px(10.)).pt(px(6.)))
                .when(last, |el| el.rounded_b(px(10.)))
                .when(last && !comment(&items[ix]), |el| el.pb(px(6.)))
                .child(body),
        )
        .into_any_element()
}

/// What the page's list holds before the files: the commit area, the pull request and the tabs.
const LEAD: usize = 3;
/// The clear space under each of them, and over the first.
const SECTION: f32 = 24.;
const TOP: f32 = 4.;
/// What the fold button takes of the tabs' row: its 20 px and the gap before it.
const FOLD: f32 = 28.;
/// The most changed lines that the first of many files opens by itself with.
const LONG: usize = 20;

pub(crate) struct ReviewPane {
    session: Option<Entity<ChatSession>>,
    /// The session's Source control, and what it last read.
    source_control: Option<Entity<SourceControl>>,
    status: Option<Rc<Status>>,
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
    /// The shown tab's files, and the items that list them.
    groups: Rc<Vec<Group>>,
    items: Rc<Vec<Item>>,
    /// The commit area, the pull request, the tabs (`LEAD`), then `items`.
    list: ListState,
    /// The files the user opened (true) or folded, by path: on every tab.
    folds: HashMap<String, bool>,
    /// What Expand all (true) or Collapse all did to the others.
    rest: Option<bool>,
    /// The tabs that had their first file opened (`open_first`).
    greeted: [bool; 3],
    /// The keyboard's place on each listed file, by path: it stays on one that changes group.
    files: Rc<HashMap<String, FocusHandle>>,
    /// The page's own, and the commit area's.
    focus: FocusHandle,
    commit: FocusHandle,
    /// What had the keyboard in the last frame (`reveal`).
    focused: Option<FocusHandle>,
    /// How high the commit area is: its place in the list while it stays on top of it.
    commit_height: Rc<Cell<Pixels>>,
    spinning: Entity<Spinning>,
    /// The row the pointer is on.
    hover: Option<usize>,
    /// A gutter drag in progress.
    drag: Option<Drag>,
    /// The comment box that is open.
    open_box: Option<CommentBox>,
    /// A pass's result kept back while the box is open.
    held: Option<Found>,
    /// Follows the session: its comments, and its Source control once it has one.
    watching: Option<[Subscription; 2]>,
    /// Follows its Source control.
    reading: Option<Subscription>,
    /// The file `show` asked for, until its row sits on top.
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
            source_control: None,
            status: None,
            tab: Tab::Uncommitted,
            base: None,
            counts: [None; 3],
            listings: [None, None, None],
            running: false,
            pending: false,
            settling: None,
            load: None,
            runs: 0,
            groups: Rc::default(),
            items: Rc::default(),
            list: ListState::new(LEAD, ListAlignment::Top, px(400.)),
            folds: HashMap::new(),
            rest: None,
            greeted: [false; 3],
            files: Rc::default(),
            focus: cx.focus_handle(),
            commit: cx.focus_handle(),
            focused: None,
            commit_height: Rc::default(),
            spinning: cx.new(|_| Spinning),
            hover: None,
            drag: None,
            open_box: None,
            held: None,
            watching: None,
            reading: None,
            top: None,
        };
        pane.watch(cx);
        pane.run(cx);
        pane
    }

    fn watch(&mut self, cx: &mut Context<Self>) {
        self.watching = self.session.as_ref().map(|session| {
            let comments = cx.subscribe(session, |this, _, event: &ChatEvent, cx| {
                if matches!(event, ChatEvent::CommentsChanged) {
                    this.comments_changed(cx);
                }
            });
            [comments, cx.observe(session, |this, _, cx| this.follow(cx))]
        });
        self.follow(cx);
    }

    /// Takes the session's Source control, which comes once its repository is found.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let session = self.session.as_ref();
        let sc = session.and_then(|s| s.read(cx).source_control.clone());
        if sc == self.source_control {
            return;
        }
        self.reading = (sc.as_ref()).map(|sc| cx.observe(sc, |this, _, cx| this.read(cx)));
        if let Some(sc) = &sc {
            sc.update(cx, |sc, cx| sc.refresh(cx));
        }
        self.source_control = sc;
        self.read(cx);
    }

    /// Source control changed: it read another status, or its message, its action or the pull
    /// request did.
    fn read(&mut self, cx: &mut Context<Self>) {
        let sc = self.source_control.as_ref();
        let status = sc.and_then(|sc| sc.read(cx).status.clone());
        let same = match (&self.status, &status) {
            (Some(old), Some(new)) => Rc::ptr_eq(old, new),
            (old, new) => old.is_none() && new.is_none(),
        };
        if !same {
            // A commit or a discard is seen here first, or only here: outside the project nothing
            // else tells that the diff is another one.
            let stale = (self.status.as_ref().zip(status.as_ref()))
                .is_some_and(|(old, new)| !old.same_changes(new));
            self.status = status;
            self.relayout(cx);
            if stale {
                self.refresh(cx);
            }
        }
        cx.notify();
    }

    /// The Source Control the page shows.
    pub(crate) fn source_control(&self) -> Option<&Entity<SourceControl>> {
        self.source_control.as_ref()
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
        self.relayout(cx);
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
        self.relayout(cx);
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
        self.relayout(cx);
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
        self.top = None;
        self.folds.clear();
        self.greeted = [false; 3];
        self.list.scroll_to(ListOffset::default());
        self.watch(cx);
        self.relayout(cx);
        self.run(cx);
        cx.notify();
    }

    /// Whether the file at `path` shows its lines. The one being commented on always does.
    fn is_open(&self, path: &str) -> bool {
        self.open_box.as_ref().is_some_and(|b| b.path == path)
            || (self.folds.get(path).copied()).unwrap_or(self.rest == Some(true))
    }

    /// Lists the files of the shown tab again, from what was last read. The page stays on the file
    /// it was at.
    fn relayout(&mut self, cx: &App) {
        let comments = self.comments(cx);
        if self.rest.is_none() {
            // A comment is not out of sight until the user folds its file.
            for comment in &comments {
                self.folds.entry(comment.path.clone()).or_insert(true);
            }
        }
        let listing = match &self.listings[slot(self.tab)] {
            Some(Ok(listing)) => Ok(&**listing),
            Some(Err(_)) => Err(diff::UNREAD),
            None => Err(diff::LOADING),
        };
        let groups = match &self.status {
            Some(status) if self.tab == Tab::Uncommitted => rules::groups(status),
            _ => listing.iter().map(|l| diff::ungrouped(l)).collect(),
        };
        let open_box =
            (self.open_box.as_ref().filter(|b| b.editing.is_none())).map(|b| diff::OpenBox {
                path: b.path.clone(),
                end: b.end,
            });
        let open = |path: &str| self.is_open(path);
        let items = diff::layout(&groups, listing, &comments, open_box.as_ref(), open);
        let files: HashMap<_, _> = (groups.iter().flat_map(|g| &g.rows))
            .map(|file| {
                let focus = self.files.get(&file.path).cloned();
                let focus = focus.unwrap_or_else(|| cx.focus_handle().tab_stop(true));
                (file.path.clone(), focus)
            })
            .collect();
        // What has the keyboard stays drawn when it is scrolled away: it would lose its keys.
        let field = self.open_box.as_ref();
        let field = field.map(|b| (b.input.read(cx).focus_handle(cx), b.editing));
        let focus: Vec<_> = (items.iter())
            .map(|item| match (item, &field) {
                (Item::Card(c), Some((field, Some(e)))) if c == e => Some(field.clone()),
                (Item::Box, Some((field, None))) => Some(field.clone()),
                (item, _) => (item.file(&groups)).and_then(|f| files.get(&f.path).cloned()),
            })
            .collect();
        let top = self.list.logical_scroll_top();
        let place = top.item_ix.checked_sub(LEAD);
        let place = place
            .filter(|ix| *ix < self.items.len())
            .and_then(|ix| diff::same_place((&self.groups, &self.items), (&groups, &items), ix));
        self.list
            .splice_focusable(LEAD..LEAD + self.items.len(), focus);
        if let Some(ix) = place {
            self.list.scroll_to(ListOffset {
                item_ix: LEAD + ix,
                ..top
            });
        }
        // The pointer is on another line now.
        self.hover = self.hover.filter(|&ix| self.items.get(ix) == items.get(ix));
        self.files = Rc::new(files);
        self.groups = Rc::new(groups);
        self.items = Rc::new(items);
        self.scroll_top();
    }

    /// The first file of a tab opens by itself, unless one of its files is open: once, until the
    /// tab is empty again. A long one would push the others out of sight.
    fn open_first(&mut self, cx: &App) {
        let tab = slot(self.tab);
        let files: Vec<_> = self.groups.iter().flat_map(|g| &g.rows).collect();
        let Some(first) = files.first() else {
            self.greeted[tab] = false;
            return;
        };
        if std::mem::replace(&mut self.greeted[tab], true) || self.rest.is_some() {
            return;
        }
        let long = files.len() > 1 && first.added + first.removed > LONG;
        if !long && !files.iter().any(|file| self.is_open(&file.path)) {
            self.folds.insert(first.path.clone(), true);
            self.relayout(cx);
        }
    }

    /// Opens the file at `path`, or folds it. One whose comment box holds text stays open.
    fn toggle(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.open_box.as_ref().is_some_and(|b| b.path == path) {
            if self.holds_text(cx) {
                return;
            }
            self.close_box(cx);
        }
        self.folds.insert(path.to_string(), !self.is_open(path));
        self.relayout(cx);
        cx.notify();
    }

    /// Opens every file, or folds them all but the one whose comment box holds text.
    fn fold_all(&mut self, open: bool, cx: &mut Context<Self>) {
        if !open && !self.holds_text(cx) {
            self.close_box(cx);
        }
        self.folds.clear();
        self.rest = Some(open);
        self.relayout(cx);
        cx.notify();
    }

    /// The arrows go from the item at `from` to the next or the last file: Tab cannot go back to
    /// one over the top of the page, which is not drawn. Over the first one is the page's start.
    fn step(&mut self, from: usize, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let file = |ix: usize| self.items[ix].file(&self.groups);
        let next = match down {
            true => (from + 1..self.items.len()).find_map(file),
            false => (0..from).rev().find_map(file),
        };
        match next.and_then(|file| self.files.get(&file.path)) {
            Some(focus) => window.focus(focus, cx),
            None if !down => self.list.scroll_to(ListOffset::default()),
            None => {}
        }
        cx.notify();
    }

    /// A file that the keyboard reaches comes into view.
    fn reveal(&mut self, window: &Window, cx: &App) {
        let focused = window.focused(cx);
        if focused == self.focused {
            return;
        }
        self.focused = focused;
        let on = |item: &Item| {
            let focus = item.file(&self.groups).map(|f| &self.files[&f.path]);
            focus.is_some_and(|focus| focus.contains_focused(window, cx))
        };
        if window.last_input_was_keyboard()
            && let Some(ix) = self.items.iter().position(on)
        {
            self.list.scroll_to_reveal_item(LEAD + ix);
        }
    }

    /// The keyboard goes to the page; what has it there keeps it.
    pub(crate) fn focus(&self, window: &mut Window, cx: &mut App) {
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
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
    #[cfg(feature = "screenshot")]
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

    /// How many items the files take.
    #[cfg(test)]
    pub(crate) fn rows(&self) -> usize {
        self.items.len()
    }

    /// Scrolls the page down by `distance`: the picture's rows sit below the fold.
    #[cfg(feature = "screenshot")]
    pub(crate) fn scroll_by(&self, distance: gpui_kit::Pixels) {
        self.list.scroll_by(distance);
    }

    /// Scrolls the page to its last item and gives its index.
    #[cfg(test)]
    pub(crate) fn scroll_to_last(&self) -> usize {
        let last = self.items.len().saturating_sub(1);
        self.list.scroll_to(ListOffset {
            item_ix: LEAD + last,
            offset_in_item: px(0.),
        });
        last
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn busy(&self) -> bool {
        self.running || self.pending || self.settling.is_some()
    }

    /// Reads the session's changes again once they settle. The workspace has its status read.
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
        self.base = found.base;
        self.counts = found.counts;
        self.tab = tab;
        self.listings[slot(found.tab)] = Some(listing);
        // Its lines are of the last listing.
        self.drag = None;
        self.relayout(cx);
        cx.notify();
    }

    /// Picks `tab` and puts `file` (relative to the repository), open, on top once it is listed.
    pub(crate) fn show(&mut self, tab: Tab, file: &str, cx: &mut Context<Self>) {
        self.pick(tab, cx);
        self.folds.insert(file.to_string(), true);
        self.top = Some(file.to_string());
        self.relayout(cx);
        cx.notify();
    }

    fn scroll_top(&mut self) {
        let Some(path) = &self.top else { return };
        let on = |item: &Item| item.file(&self.groups).is_some_and(|f| f.path == *path);
        if let Some(ix) = self.items.iter().position(on) {
            self.list.scroll_to(ListOffset {
                item_ix: LEAD + ix,
                offset_in_item: px(0.),
            });
        }
        // Until its lines are read the page may be too short to have it on top; a read tab that
        // does not have it never will.
        if self.listings[slot(self.tab)].is_some() {
            self.top = None;
        }
    }

    fn pick(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == self.tab || self.disabled(tab).is_some() {
            return;
        }
        if !self.holds_text(cx) {
            self.open_box = None;
        }
        self.drag = None;
        self.held = None;
        self.tab = tab;
        self.relayout(cx);
        self.run(cx);
        cx.notify();
    }

    /// Whether a card beside the pane waits for the user: the filled button is there, not here.
    fn card_waits(&self, cx: &App) -> bool {
        let owner = self.session.as_ref().and_then(|s| s.read(cx).owner.clone());
        let owner = owner.and_then(|o| o.upgrade());
        owner.is_some_and(|w| w.read(cx).card_waits(cx))
    }

    /// The bar that sends or discards the comments, when there are any, in a pane `width` wide.
    fn footer(
        &self,
        comments: &[ReviewComment],
        width: Pixels,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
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
        // Where the whole label does not fit beside Discard, the agent's name goes to the tooltip.
        let whole = diff::send_label(n, &agent);
        let button = |label: &str| text_width(label, window, cx) + px(BUTTON_PAD);
        let room = width - px(2. * EDGE);
        let fits = button("Discard") + px(AIR) + button(&whole) <= room;
        let send = Button::new("review-send")
            .label(match fits {
                true => whole.clone(),
                false => diff::send_short(n),
            })
            .accessibility_label(whole.clone())
            .when(!fits, |b| b.tooltip(whole))
            .disabled(!ready)
            .on_click(move |_, window, cx| {
                session.update(cx, |s, cx| s.send_comments(window, cx));
            });
        // One filled button per view: an open comment box or a waiting card has it.
        let send = match self.open_box.is_some() || self.card_waits(cx) {
            true => campo::button(send, cx),
            false => campo::primary(send, cx),
        }
        .max_w_full();
        Some(
            // A pane too narrow for one line puts the buttons under the words.
            h_flex()
                .flex_none()
                .flex_wrap()
                .items_center()
                .gap_2()
                .px(px(EDGE))
                .py_3()
                .border_t_1()
                .border_color(aurora::borda(cx))
                .child(
                    said("review-footer", diff::footer(n))
                        .flex_1()
                        .min_w(px(120.))
                        .whitespace_normal()
                        .text_size(fonts::ui(cx, 12.))
                        .text_color(aurora::nevoa(cx)),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .flex_wrap()
                        .justify_end()
                        .max_w_full()
                        .ml_auto()
                        .gap_2()
                        .child(discard)
                        .child(send),
                ),
        )
    }

    /// What stands over the files or in their place, and its colour: they load, there are none, or
    /// why they could not be read. Those that Source control lists are there before their lines.
    fn note(&self, cx: &App) -> Option<(String, Hsla)> {
        let muted = aurora::nevoa(cx);
        let listed = self.groups.iter().any(|g| g.count > 0);
        let sorted = self.status.is_some() && self.tab == Tab::Uncommitted;
        match &self.listings[slot(self.tab)] {
            Some(Err(e)) => Some((format!("Could not read the changes: {e}"), aurora::erro(cx))),
            _ if listed => None,
            None if !sorted => Some((diff::LOADING.into(), muted)),
            _ => Some((diff::empty(self.tab, self.default_branch()), muted)),
        }
    }

    fn default_branch(&self) -> &str {
        self.base.as_ref().map_or("main", |b| b.default.as_str())
    }

    /// Why `tab` is off; no tab is before the first pass, which finds what there is to compare.
    fn disabled(&self, tab: Tab) -> Option<String> {
        let read = self.listings.iter().any(Option::is_some);
        diff::disabled(tab, self.base.as_ref()).filter(|_| read)
    }

    /// The files of `tab`; none before the first pass and for a disabled tab.
    fn tab_count(&self, tab: Tab) -> Option<usize> {
        let enabled = self.disabled(tab).is_none();
        self.counts[slot(tab)].filter(|_| enabled)
    }

    /// The most the tabs can say in `room`, and whether they sit in equal columns there.
    fn tab_words(&self, room: Pixels, window: &Window, cx: &App) -> (Words, bool) {
        let default = self.default_branch();
        let widths = |words: Words| {
            TABS.map(|tab| {
                let name = text_width(&diff::tab_name(tab, default, words), window, cx);
                match self.tab_count(tab).filter(|_| words == Words::Counted) {
                    Some(n) => name + px(TAB_GAP) + text_width(&n.to_string(), window, cx),
                    None => name,
                }
            })
        };
        let around = |pad: f32| px(2. * pad * TABS.len() as f32 + 4. * TRACK);
        let widest = widths(Words::Counted).into_iter().max().unwrap_or_default();
        if widest * TABS.len() as f32 + around(TAB_PAD) <= room {
            return (Words::Counted, true);
        }
        let fits = |words: &Words| {
            let names: Pixels = widths(*words).into_iter().sum();
            names + around(TAB_PAD_MIN) <= room
        };
        let words = Words::ALL.into_iter().find(fits);
        (words.unwrap_or(Words::Shortest), false)
    }

    /// The tabs in `room`.
    fn tabs(&self, room: Pixels, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (words, equal) = self.tab_words(room, window, cx);
        let (track, off) = (aurora::vidro(cx), aurora::nevoa(cx));
        let default = self.default_branch().to_string();
        let side = |tab: Tab| {
            let shown = tab == self.tab;
            let tip = self.disabled(tab);
            let count = self.tab_count(tab);
            let whole = diff::tab_label(tab, &default);
            let label = match count {
                Some(n) => format!("{whole} {n}"),
                None => whole,
            };
            let hover = match words {
                Words::Counted => tip.clone(),
                _ => tip
                    .clone()
                    .or_else(|| Some(diff::tab_tip(tab, &default, count))),
            };
            // The hairline is part of the padding.
            let pad = if equal { TAB_PAD } else { TAB_PAD_MIN } - 1.;
            campo::side(div().id(tab_id(tab)), shown && tip.is_none(), cx)
                .when(!equal, |el| el.flex_auto().min_w_0())
                .px(px(pad))
                .gap(px(TAB_GAP))
                .whitespace_nowrap()
                .role(Role::Tab)
                .aria_label(label)
                .aria_selected(shown)
                .map(|el| match tip {
                    Some(_) => el.opacity(0.5),
                    None => el.cursor_pointer(),
                })
                .when_some(tip, |el, tip| el.aria_description(tip))
                .when_some(hover, |el, text| el.tooltip(campo::tip(&text)))
                .child(
                    div()
                        .id(("review-tab-name", slot(tab)))
                        .truncate()
                        .test_support()
                        .child(diff::tab_name(tab, &default, words)),
                )
                .when_some(count.filter(|_| words == Words::Counted), |el, n| {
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
        // The mockup's `.seg.is-auto`: three equal columns as wide as the widest tab. In a
        // narrow pane the track fills it and the tabs share the spare room.
        div()
            .map(|el| match equal {
                true => el.grid().grid_cols(TABS.len() as u16),
                false => el.flex().flex_auto(),
            })
            .min_w_0()
            .p(px(TRACK))
            .gap(px(TRACK))
            .rounded(px(campo::RADIUS + 1.))
            .bg(track)
            .children(TABS.map(side))
    }

    /// The button that opens every file, or folds them when all are open; none without files.
    fn fold_button(&self, cx: &Context<Self>) -> Option<Button> {
        let mut files = self.groups.iter().flat_map(|g| &g.rows).peekable();
        files.peek()?;
        let open = files.any(|file| !self.is_open(&file.path));
        let (icon, tip) = match open {
            true => (Lucide::ChevronsUpDown, "Expand all"),
            false => (Lucide::ChevronsDownUp, "Collapse all"),
        };
        let button = Button::new("review-fold")
            .ghost()
            .xsmall()
            .ml_auto()
            .icon(icon)
            .tooltip(tip)
            .accessibility_label(tip)
            .on_click(cx.listener(move |this, _, _, cx| this.fold_all(open, cx)));
        Some(button)
    }

    /// The commit area, once the repository is read. The filled button is its own only while the
    /// page has nothing else to finish: a comment, or a card beside it.
    fn commit_area(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let sc = (self.source_control.clone()).filter(|sc| sc.read(cx).loaded())?;
        let filled =
            self.open_box.is_none() && self.comments(cx).is_empty() && !self.card_waits(cx);
        let area = sc.update(cx, |sc, cx| sc.commit_area(filled, window, cx));
        let height = self.commit_height.clone();
        let probe = canvas(move |b, _, _| height.set(b.size.height), |_, _, _, _| {});
        Some(
            div().relative().child(
                v_flex()
                    .id("inspector-source-control")
                    .test_support()
                    .track_focus(&self.commit)
                    .child(area)
                    .child(probe.absolute().size_full()),
            ),
        )
    }

    /// What comes before the files, a section at each `ix` under `LEAD`. `pinned`: the commit area
    /// is over the list, and this is its place.
    fn lead(
        &mut self,
        ix: usize,
        width: Pixels,
        pinned: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let section = match ix {
            0 if pinned => Some(div().h(self.commit_height.get()).into_any_element()),
            0 => (self.commit_area(window, cx)).map(|area| area.into_any_element()),
            1 => (self.session.as_ref())
                .and_then(|s| pull_request_section(s.read(cx), &self.spinning, cx))
                .map(|pr| pr.into_any_element()),
            _ => {
                let fold = self.fold_button(cx);
                let room = width - px(2. * EDGE) - px(if fold.is_some() { FOLD } else { 0. });
                let tabs = self.tabs(room, window, cx);
                let note = self.note(cx).map(|(note, ink)| {
                    said("review-note", note)
                        .mt(px(12.))
                        .text_size(fonts::ui(cx, 13.))
                        .text_color(ink)
                });
                return v_flex()
                    .px(px(EDGE))
                    .pb_2()
                    // In the narrowest pane the button has a line of its own.
                    .child(h_flex().flex_wrap().gap_2().child(tabs).children(fold))
                    .children(note)
                    .into_any_element();
            }
        };
        let section = section.map(|section| div().px(px(EDGE)).pb(px(SECTION)).child(section));
        div().children(section).into_any_element()
    }

    /// The page, `width` wide: one list, with the comments' bar under it.
    fn body(
        &mut self,
        width: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // A row's own mouse-up takes the drag first; these catch a release anywhere else.
        let page = v_flex()
            .size_full()
            .track_focus(&self.focus)
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.end_drag(window, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.end_drag(window, cx)),
            );
        if self.session.is_none() {
            let note = said("review-note", NO_SESSION)
                .px(px(EDGE))
                .pt(px(TOP))
                .text_size(fonts::ui(cx, 13.))
                .text_color(aurora::nevoa(cx));
            return page.child(note);
        }
        self.open_first(cx);
        self.reveal(window, cx);
        let comments = self.comments(cx);
        let listing = match &self.listings[slot(self.tab)] {
            Some(Ok(listing)) => Some(listing.clone()),
            _ => None,
        };
        let range = match (&self.open_box, &self.drag, &listing) {
            (_, Some(d), Some(l)) => Some((
                l.files[d.file].path.clone(),
                d.from.min(d.to),
                d.from.max(d.to),
            )),
            (Some(b), None, _) => Some((b.path.clone(), b.start, b.end)),
            _ => None,
        };
        let shown = Shown {
            groups: self.groups.clone(),
            listing,
            items: self.items.clone(),
            files: self.files.clone(),
            source_control: self.source_control.clone(),
            root: self.root(cx),
            hover: self.hover,
            range,
            field: (self.open_box.as_ref()).map(|b| (b.input.clone(), b.editing)),
            indent: indent(width),
            card_waits: self.card_waits(cx),
            comments,
        };
        let footer = self.footer(&shown.comments, width, window, cx);
        // While the commit area has the keyboard it stays on top of what scrolls: the message is
        // written with the changes in sight, and its button in reach.
        let typing = self.commit.contains_focused(window, cx) && !self.commit.is_focused(window);
        let pinned = typing && self.list.logical_scroll_top() != ListOffset::default();
        let strip = pinned.then(|| self.commit_area(window, cx)).flatten();
        let strip = strip.map(|area| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .px(px(EDGE))
                .pt(px(TOP))
                .pb_3()
                .bg(aurora::noite(cx).blend(aurora::noite_2(cx)))
                .border_b_1()
                .border_color(aurora::borda(cx))
                .shadow_md()
                .block_mouse_except_scroll()
                .child(area)
        });
        let this = cx.weak_entity();
        let items = cx.processor(
            move |pane, ix: usize, window, cx| match ix.checked_sub(LEAD) {
                Some(ix) => item(ix, &shown, &this, cx),
                None => pane.lead(ix, width, pinned, window, cx),
            },
        );
        let list = list(self.list.clone(), items)
            .size_full()
            .pt(px(TOP))
            .pb(px(20.));
        page.child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(list)
                .children(strip),
        )
        .children(footer)
    }
}

/// Review in a pane: its name, `action` and the button that closes it, over the page.
pub(crate) fn column(review: &Entity<ReviewPane>, action: AnyElement, cx: &App) -> Div {
    let closing = review.clone();
    let close = Button::new("review-close")
        .ghost()
        .xsmall()
        .icon(IconName::Close)
        .tooltip(CLOSE)
        .accessibility_label(CLOSE)
        .on_click(move |_, _, cx| closing.update(cx, |_, cx| cx.emit(ReviewEvent::Close)));
    // The chat pane's header has the same height and padding.
    let header = h_flex()
        .flex_none()
        .justify_between()
        .h(px(40.))
        .pl(px(EDGE))
        .pr(px(8.))
        .child(
            said("review-title", "Review")
                .text_size(fonts::ui(cx, 13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(aurora::tinta(cx)),
        )
        .child(h_flex().gap_1().child(action).child(close));
    v_flex()
        .size_full()
        .child(header)
        .child(div().flex_1().min_h_0().child(review.clone()))
}

impl Render for ReviewPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // What the tabs, the comments and Send say or take depends on the pane's width.
        let this = cx.entity();
        container_query(move |size, window, cx| {
            this.update(cx, |this, cx| this.body(size.width, window, cx))
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;
