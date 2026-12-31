//! Source control's parts of Review: the commit area, a group's heading and a file's buttons.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Textarea;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::SourceControl;
use super::rules::{self, Group, GroupKind};
use crate::agents_view::{GLYPH_GAP, icon_glyph};
use crate::appearance::fonts;
use crate::campo::menu::Menu as _;
use crate::{aurora, campo};

/// How wide the split button's chevron half is.
const CHEVRON: f32 = 32.;

/// A half of the split button: filled, or grey.
fn half(id: &'static str, filled: bool, cx: &App) -> Button {
    match filled {
        true => campo::primary(Button::new(id), cx),
        false => campo::button(Button::new(id), cx),
    }
}

impl SourceControl {
    /// The commit area: the branch, the message box and the split button, filled when the page has
    /// no other filled button (`filled`).
    pub(crate) fn commit_area(
        &mut self,
        filled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(status) = &self.status else {
            // No status yet: Review draws the area once a read ends, so that one failed.
            let why = self.unread();
            return div()
                .id("sc-error")
                .test_support()
                .aria_label(why.clone().unwrap_or_default())
                .text_size(fonts::ui(cx, 12.))
                .text_color(aurora::erro(cx))
                .children(why)
                .into_any_element();
        };
        let line = rules::branch_line(status);
        let muted = aurora::nevoa(cx);
        let count = |icon: Lucide, n: usize| {
            h_flex()
                .gap(px(2.))
                .child(Icon::new(icon).size(px(11.)).text_color(muted))
                .child(n.to_string())
        };
        let tip = "Commits ahead and behind origin";
        let branch = h_flex()
            .id("sc-branch")
            .test_support()
            .aria_label(line.label.clone())
            .gap(px(GLYPH_GAP))
            .mb_2()
            .items_center()
            .text_size(fonts::ui(cx, 12.))
            .text_color(aurora::tinta(cx))
            .child(icon_glyph(Lucide::GitBranch, muted))
            .child(
                div()
                    .id("sc-branch-name")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .tooltip(campo::tip(&line.label))
                    .child(line.label),
            )
            .child(
                h_flex()
                    .id("sc-sync")
                    .test_support()
                    .aria_label(format!("{} ahead, {} behind", line.ahead, line.behind))
                    .aria_description(tip)
                    .tooltip(campo::tip(tip))
                    .flex_none()
                    .gap_2()
                    .text_size(fonts::ui(cx, 11.))
                    .text_color(muted)
                    .children((line.ahead > 0).then(|| count(Lucide::ArrowUp, line.ahead)))
                    .children((line.behind > 0).then(|| count(Lucide::ArrowDown, line.behind))),
            );
        let message = message_view(self, window, cx);
        let facts = self.facts(cx);
        let primary = facts.as_ref().map(rules::primary);
        let menu = facts.as_ref().map(rules::menu).unwrap_or_default();
        let hint = hint_view(self, primary.as_ref(), cx);
        let split = primary.map(|p| primary_view(p, &menu, self.split_width, filled, cx));
        v_flex()
            .child(branch)
            .child(message)
            .child(hint)
            .children(split)
            .into_any_element()
    }
}

/// The message box with the sparkles button at its top right corner.
fn message_view(
    sc: &mut SourceControl,
    window: &mut Window,
    cx: &mut Context<SourceControl>,
) -> impl IntoElement + use<> {
    let input = sc.message(window, cx);
    let focused = input.focus_handle(cx).is_focused(window);
    let agent = wai_settings::agent_label(&sc.agent);
    let staged = sc.has_staged();
    let tip = match staged {
        true => format!("Draft with {agent}"),
        false => "Stage changes to draft a message".to_string(),
    };
    let draft = Button::new("sc-draft")
        .ghost()
        .xsmall()
        .icon(Lucide::Sparkles)
        .tooltip(tip.clone())
        .accessibility_label(tip)
        .disabled(!staged || sc.drafting)
        .on_click(cx.listener(|this, _, window, cx| this.draft(window, cx)));
    div()
        .relative()
        .child(
            div()
                .id("sc-message")
                .test_support()
                .aria_label("Commit message")
                .min_h(px(56.))
                .max_h(px(168.))
                .overflow_hidden()
                .py_2()
                .pl_1()
                .pr(px(24.))
                .rounded(px(10.))
                .bg(aurora::noite_2(cx))
                .border_1()
                .border_color(aurora::borda(cx))
                .when(focused, |el| {
                    el.border_color(cx.theme().ring).shadow(campo::halo(cx))
                })
                .text_size(fonts::ui(cx, 12.))
                .child(
                    Textarea::new(&input)
                        .appearance(false)
                        .xsmall()
                        .aria_label("Commit message"),
                ),
        )
        .child(div().absolute().top(px(4.)).right(px(4.)).child(draft))
}

/// The line under the box: what the draft is doing, or why it, the last action or the last read
/// failed.
fn hint_view(
    sc: &SourceControl,
    primary: Option<&rules::Primary>,
    cx: &mut Context<SourceControl>,
) -> impl IntoElement + use<> {
    let (text, ink) = match (sc.drafting, sc.draft_error, &sc.error) {
        (true, ..) => (
            format!(
                "{} is drafting from the staged diff\u{2026}",
                wai_settings::agent_label(&sc.agent)
            ),
            aurora::nevoa(cx),
        ),
        (_, Some(e), _) => (e.to_string(), aurora::erro(cx)),
        (_, _, Some(e)) => (e.clone(), aurora::erro(cx)),
        _ => match sc.unread() {
            Some(why) => (why, aurora::erro(cx)),
            None => (
                primary.map_or(String::new(), |p| p.hint.clone()),
                aurora::nevoa(cx),
            ),
        },
    };
    div()
        .id("sc-hint")
        .test_support()
        .aria_label(text.clone())
        .mt_1()
        .min_h(px(14.))
        .text_size(fonts::ui(cx, 11.))
        .text_color(ink)
        .child(text)
}

/// The split button: the primary action, with a spinner and the action's label while it runs, and
/// the chevron of the other actions. The two are one capsule: each half is square at the seam.
/// Grey while the page's filled button is another one.
fn primary_view(
    primary: rules::Primary,
    groups: &[rules::MenuGroup],
    width: Pixels,
    filled: bool,
    cx: &mut Context<SourceControl>,
) -> impl IntoElement + use<> {
    let action = primary.action;
    let label = primary.label.clone();
    // Off and idle, both halves go grey; the chevron still opens the menu.
    let filled = (primary.enabled || primary.spinner) && filled;
    let theme = cx.theme();
    let (fill, on_fill) = match filled {
        true => (theme.button_primary, theme.button_primary_foreground),
        false => (theme.button, theme.button_foreground),
    };
    let icon = (!primary.spinner).then(|| primary_icon(&label)).flatten();
    let button = half("sc-primary", filled, cx)
        .rounded_r_none()
        .flex_1()
        .min_w_0()
        // Off, it keeps the fill of the chevron's half: the two are one capsule. While it runs its
        // words too, as the spinner tells the rest.
        .when(!primary.enabled, |b| b.bg(fill))
        .when(primary.spinner, |b| b.text_color(on_fill))
        .accessibility_label(label.clone())
        .disabled(!primary.enabled)
        .on_click(cx.listener(move |this, _, window, cx| this.perform(action, window, cx)))
        .child(
            h_flex()
                .gap_1()
                .items_center()
                .when(primary.spinner, |row| {
                    row.child(
                        div()
                            .id("sc-primary-spinner")
                            .test_support()
                            .aria_label("Working")
                            .child(Spinner::new().xsmall().color(on_fill)),
                    )
                })
                .children(icon.map(|icon| Icon::new(icon).size(px(13.))))
                .child(label),
        );
    let this = cx.entity().downgrade();
    let groups = groups.to_vec();
    let (ink, note) = (aurora::tinta(cx), aurora::nevoa(cx));
    let note_size = fonts::ui(cx, 11.);
    // The menu is as wide as the split, under it.
    let measure = {
        let this = this.clone();
        canvas(
            move |bounds, _, cx| {
                let w = bounds.size.width;
                this.update(cx, |sc, cx| {
                    if sc.split_width != w {
                        sc.split_width = w;
                        cx.notify();
                    }
                })
                .ok();
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    };
    let more = half("popup", filled, cx)
        .dropdown_caret(true)
        .accessibility_label("More commit and remote actions")
        .rounded_l_none()
        .border_l_0()
        .w(px(CHEVRON))
        .px_0()
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
            let mut menu = match width > px(0.) {
                true => menu.dressed().min_w(width).max_w(width),
                false => menu.dressed(),
            };
            for (ix, group) in groups.iter().enumerate() {
                if ix > 0 {
                    menu = menu.separator();
                }
                for item in &group.items {
                    let (label, hint, action) = (item.label, item.note, item.action);
                    let ink = if item.enabled { ink } else { note };
                    let this = this.clone();
                    let entry = PopupMenuItem::element(move |_, _| {
                        h_flex()
                            .w_full()
                            .gap_3()
                            .child(
                                div()
                                    .id(format!("sc-menu-{label}"))
                                    .test_support()
                                    .aria_label(label)
                                    .flex_none()
                                    .text_color(ink)
                                    .child(label),
                            )
                            .when_some(hint, |row, hint| {
                                row.child(
                                    div()
                                        .id(format!("sc-menu-{label}-note"))
                                        .test_support()
                                        .aria_label(hint)
                                        // The menu is as wide as the button: a long note gives way.
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_right()
                                        .text_size(note_size)
                                        .opacity(0.7)
                                        .text_color(note)
                                        .child(hint),
                                )
                            })
                    })
                    .disabled(!item.enabled)
                    .on_click(move |_, window, cx| {
                        this.update(cx, |this, cx| this.pick(action, window, cx))
                            .ok();
                    });
                    menu = menu.row(entry);
                }
            }
            menu
        });
    let seam = div()
        .absolute()
        .top(px(7.))
        .bottom(px(7.))
        .right(px(CHEVRON))
        .w(px(1.))
        .bg(match filled {
            true => on_fill.opacity(0.25),
            false => aurora::borda_forte(cx),
        });
    let split = h_flex()
        .id("sc-split")
        .w_full()
        .child(button)
        .child(more)
        .child(seam);
    div().relative().w_full().mt_2().child(measure).child(split)
}

/// The primary button's icon, from its label: Commit's check, Stage all's plus, the arrows of
/// Pull, Push and Publish branch, Create PR's pull request.
fn primary_icon(label: &str) -> Option<Lucide> {
    Some(match label.split(' ').next()? {
        "Commit" => Lucide::Check,
        "Stage" => Lucide::Plus,
        "Pull" => Lucide::ArrowDown,
        "Push" | "Publish" => Lucide::ArrowUp,
        "Create" => Lucide::GitPullRequest,
        _ => return None,
    })
}

/// A group's heading: its name, how many files it has and what acts on all of them; under it,
/// what an empty group reads.
pub(crate) fn heading(
    group: &Group,
    sc: &Entity<SourceControl>,
    cx: &App,
) -> impl IntoElement + use<> {
    let id = format!("sc-group-{}", group.title);
    let said = |part: &str, text: String| {
        div()
            .id(format!("{id}-{part}"))
            .test_support()
            .aria_label(text.clone())
            .child(text)
    };
    let row = h_flex()
        .h(px(campo::H))
        .gap(px(6.))
        .child(said("name", group.title.to_string()))
        // An empty group says so in its line.
        .children((group.count > 0).then(|| said("count", group.count.to_string())))
        .child(div().flex_1())
        .children(heading_actions(group, &id, sc));
    let empty = group.empty.filter(|_| group.count == 0);
    v_flex()
        .id(id.clone())
        .test_support()
        .text_size(fonts::ui(cx, 12.5))
        .text_color(aurora::nevoa(cx))
        .child(row)
        .children(empty.map(|text| said("empty", text.to_string()).py_1()))
}

/// A heading's buttons: Unstage all, Discard all and Stage all. They act on every file they can,
/// past the listed ones too.
fn heading_actions(group: &Group, id: &str, sc: &Entity<SourceControl>) -> Vec<Button> {
    let button = |suffix: &str, icon: Lucide, tip: &'static str| {
        Button::new(format!("{id}-{suffix}"))
            .ghost()
            .xsmall()
            .icon(icon)
            .tooltip(tip)
            .accessibility_label(tip)
    };
    let mut out = Vec::new();
    if group.unstages {
        let sc = sc.clone();
        let unstage = button("unstage-all", Lucide::Minus, "Unstage all");
        out.push(unstage.on_click(move |_, _, cx| {
            sc.update(cx, |sc, cx| {
                let paths = sc.paths(|f| f.staged.is_some());
                sc.unstage(paths, cx);
            });
        }));
    }
    if group.stages {
        let (discarding, staging) = (sc.clone(), sc.clone());
        let discard = button("discard-all", Lucide::Undo2, "Discard all\u{2026}");
        out.push(discard.on_click(move |_, window, cx| {
            discarding.update(cx, |sc, cx| {
                let paths = sc.paths(|f| f.unstaged.is_some());
                sc.ask_discard(paths, window, cx);
            });
        }));
        let stage = button("stage-all", Lucide::Plus, "Stage all");
        out.push(stage.on_click(move |_, _, cx| {
            staging.update(cx, |sc, cx| {
                let paths = sc.paths(|f| f.unstaged.is_some());
                sc.stage(paths, cx);
            });
        }));
    }
    out
}

/// What a file's button does.
#[derive(Clone, Copy)]
enum Act {
    Discard,
    Unstage,
    Stage,
}

fn acts(kind: GroupKind) -> &'static [Act] {
    match kind {
        GroupKind::Conflicts => &[Act::Stage],
        GroupKind::Staged => &[Act::Unstage],
        GroupKind::Partly => &[Act::Discard, Act::Unstage, Act::Stage],
        GroupKind::Changes => &[Act::Discard, Act::Stage],
        GroupKind::Diff => &[],
    }
}

/// How wide a file's buttons are, and the gap between two.
const ACT: f32 = 20.;
const ACT_GAP: f32 = 2.;

/// The room the buttons of a file in a `kind` group take: its counts and letter keep it.
pub(crate) fn acts_width(kind: GroupKind) -> Pixels {
    let n = acts(kind).len() as f32;
    px(n * ACT + (n - 1.).max(0.) * ACT_GAP)
}

/// The buttons of the file at `path`, whose row is `id` and the hover group `row`: over its counts
/// and letter while the row is hovered, and each while it has the keyboard's focus.
pub(crate) fn file_actions(
    kind: GroupKind,
    id: &str,
    row: &'static str,
    path: &str,
    sc: &Entity<SourceControl>,
    cx: &App,
) -> Div {
    // Opaque: with the keyboard the counts stay under it.
    let fill = aurora::noite(cx).blend(aurora::vidro_forte(cx));
    let button = |act: Act| {
        let (suffix, icon, tip) = match act {
            Act::Discard => ("discard", Lucide::Undo2, "Discard changes\u{2026}"),
            Act::Unstage => ("unstage", Lucide::Minus, "Unstage"),
            Act::Stage => ("stage", Lucide::Plus, "Stage"),
        };
        let (sc, path) = (sc.clone(), path.to_string());
        Button::new(format!("{id}-{suffix}"))
            .ghost()
            .xsmall()
            .icon(icon)
            .tooltip(tip)
            .accessibility_label(tip)
            .opacity(0.)
            .group_hover(row, |style| style.opacity(1.))
            .focus_visible(move |style| style.opacity(1.).bg(fill))
            .on_click(move |_, window, cx| {
                // The row under it folds.
                cx.stop_propagation();
                sc.update(cx, |sc, cx| {
                    let paths = vec![path.clone()];
                    match act {
                        Act::Discard => sc.ask_discard(paths, window, cx),
                        Act::Unstage => sc.unstage(paths, cx),
                        Act::Stage => sc.stage(paths, cx),
                    }
                });
            })
    };
    h_flex()
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .gap(px(ACT_GAP))
        .children(acts(kind).iter().map(|act| button(*act)))
}
