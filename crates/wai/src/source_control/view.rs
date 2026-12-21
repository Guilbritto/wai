//! The Source Control section's body: the branch line and the groups of files.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _, DropdownButton};
use gpui_kit::component::input::Textarea;
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::SourceControl;
use super::rules::{self, Group, GroupKind, Row};
use crate::appearance::fonts;
use crate::aurora;

impl Render for SourceControl {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(status) = &self.status else {
            return div().id("sc-loading").into_any_element();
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
            .gap_1()
            .mb_2()
            .items_center()
            .text_size(fonts::ui(cx, 12.))
            .text_color(aurora::tinta(cx))
            .child(Icon::new(Lucide::GitBranch).size(px(13.)).text_color(muted))
            .child(div().flex_1().min_w_0().truncate().child(line.label))
            .child(
                h_flex()
                    .id("sc-sync")
                    .test_support()
                    .aria_label(format!("{} ahead, {} behind", line.ahead, line.behind))
                    .aria_description(tip)
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                    .flex_none()
                    .gap_2()
                    .text_size(fonts::ui(cx, 11.))
                    .text_color(muted)
                    .child(count(Lucide::ArrowUp, line.ahead))
                    .child(count(Lucide::ArrowDown, line.behind)),
            );
        let groups = rules::groups(status)
            .into_iter()
            .map(|group| group_view(group, cx))
            .collect::<Vec<_>>();
        let message = message_view(self, window, cx);
        let facts = self.facts(cx);
        let primary = facts.as_ref().map(rules::primary);
        let menu = facts.as_ref().map(rules::menu).unwrap_or_default();
        let hint = hint_view(self, primary.as_ref(), cx);
        let split = primary.map(|p| primary_view(p, &menu, self.split_width, cx));
        v_flex()
            .child(branch)
            .child(message)
            .child(hint)
            .children(split)
            .children(groups)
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

/// The line under the box: what the draft is doing, or why it failed.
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
        _ => (
            primary.map_or(String::new(), |p| p.hint.clone()),
            aurora::nevoa(cx),
        ),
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

/// The split button: the primary action, with a spinner and the action's label while it runs.
fn primary_view(
    primary: rules::Primary,
    groups: &[rules::MenuGroup],
    width: Pixels,
    cx: &mut Context<SourceControl>,
) -> impl IntoElement + use<> {
    let action = primary.action;
    let label = primary.label.clone();
    // Off and idle, both halves go grey; the chevron still opens the menu.
    let lit = primary.enabled || primary.spinner;
    let button = Button::new("sc-primary");
    let button = match lit {
        true => button.primary(),
        false => button.secondary(),
    };
    let icon = (!primary.spinner).then(|| primary_icon(&label)).flatten();
    let button = button
        .accessibility_label(label.clone())
        .disabled(!primary.enabled)
        .flex_1()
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
                            .child(Spinner::new().xsmall().color(aurora::on_boreal(cx))),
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
    let split = DropdownButton::new("sc-split")
        .button(button)
        .menu_accessibility_label("More commit and remote actions")
        .dropdown_menu(move |menu, _, _| {
            let mut menu = match width > px(0.) {
                true => menu.min_w(width).max_w(width),
                false => menu,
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
                    menu = menu.item(entry);
                }
            }
            menu
        })
        .w_full();
    div().relative().w_full().mt_2().child(measure).child(split)
}

/// The primary button's icon, from its label: Commit's check, Stage All's plus, the arrows of
/// Pull, Push and Publish Branch, Create PR's pull request.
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

fn group_view(group: Group, cx: &mut Context<SourceControl>) -> Stateful<Div> {
    let id = format!("sc-group-{}", group.title);
    let heading = h_flex()
        .h(px(24.))
        .items_center()
        .gap_1()
        .text_size(fonts::ui(cx, 12.))
        .child(
            div()
                .id(format!("{id}-name"))
                .test_support()
                .aria_label(group.title)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(aurora::tinta_2(cx))
                .child(group.title),
        )
        .child(
            div()
                .id(format!("{id}-count"))
                .test_support()
                .aria_label(group.count.to_string())
                .text_color(aurora::nevoa(cx))
                .child(group.count.to_string()),
        )
        .child(div().flex_1())
        .children(heading_actions(&group, &id, cx));
    let rows: Vec<_> = (group.rows.iter())
        .map(|row| row_view(&group, row, cx))
        .collect();
    let empty = group.empty.filter(|_| group.rows.is_empty()).map(|text| {
        div()
            .id(format!("{id}-empty"))
            .test_support()
            .aria_label(text)
            .py_1()
            .text_size(fonts::ui(cx, 12.))
            .text_color(aurora::nevoa(cx))
            .child(text)
    });
    let more = group.more_label().map(|text| {
        div()
            .id(format!("{id}-more"))
            .test_support()
            .aria_label(text.clone())
            .py_1()
            .text_size(fonts::ui(cx, 12.))
            .text_color(aurora::nevoa(cx))
            .child(text)
    });
    v_flex()
        .id(id)
        .mt_3()
        .child(heading)
        .children(rows)
        .children(empty)
        .children(more)
}

fn row_view(group: &Group, row: &Row, cx: &mut Context<SourceControl>) -> impl IntoElement + use<> {
    let id = format!("sc-row-{}-{}", group.title, row.path);
    let muted = aurora::nevoa(cx);
    let letter_ink = match row.letter {
        'A' | 'U' => aurora::ok(cx),
        _ => aurora::tinta_2(cx),
    };
    let leaf = |suffix: &str, text: String| {
        div()
            .id(format!("{id}-{suffix}"))
            .test_support()
            .aria_label(text)
    };
    let counts = h_flex()
        .id(format!("{id}-counts"))
        .test_support()
        .aria_label(format!("+{} -{}", row.added, row.removed))
        .flex_none()
        .gap_1()
        .text_size(fonts::ui(cx, 11.))
        .child(
            div()
                .text_color(aurora::ok(cx))
                .child(format!("+{}", row.added)),
        )
        .child(
            div()
                .text_color(aurora::erro(cx))
                .child(format!("\u{2212}{}", row.removed)),
        );
    let open = row.path.clone();
    let actions = row_actions(group.kind, &id, row, cx);
    h_flex()
        .id(id.clone())
        .test_support()
        .group(ROW_GROUP)
        .relative()
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, window, cx| {
            let owner = this.owner.as_ref().and_then(|o| o.upgrade());
            if let Some(owner) = owner {
                owner.update(cx, |w, cx| w.open_review_at(&open, window, cx));
            }
        }))
        .min_h(px(26.))
        .px_1()
        .mx(px(-4.))
        .gap_2()
        .items_center()
        .rounded(px(8.))
        .text_size(fonts::ui(cx, 12.))
        .text_color(aurora::tinta(cx))
        .hover(|row| row.bg(aurora::vidro(cx)))
        .child(
            leaf("icon", format!("Icon of {}", row.name))
                .flex_none()
                .child(
                    Icon::new(Lucide::FileText)
                        .with_size(px(14.))
                        .text_color(muted),
                ),
        )
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_baseline()
                .child(
                    // The name keeps its width and the folder gives way; a name longer than
                    // the row is cut at the row.
                    leaf("name", row.name.clone())
                        .flex_shrink_0()
                        .max_w_full()
                        .truncate()
                        .child(row.name.clone()),
                )
                .when(!row.folder.is_empty(), |el| {
                    el.child(
                        leaf("folder", row.folder.clone())
                            .ml_1()
                            .min_w_0()
                            .truncate()
                            .text_size(fonts::ui(cx, 11.))
                            .text_color(muted)
                            .child(row.folder.clone()),
                    )
                }),
        )
        .child(counts)
        .child(
            leaf("letter", row.letter.to_string())
                .w(px(12.))
                .flex_none()
                .text_size(fonts::ui(cx, 11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(letter_ink)
                .child(row.letter.to_string()),
        )
        .child(actions)
}

/// The group the rows' hover actions follow.
const ROW_GROUP: &str = "sc-row";

/// A row's hover actions: at its right end, shown while the row is hovered or one has focus.
fn row_actions(
    kind: GroupKind,
    id: &str,
    row: &Row,
    cx: &mut Context<SourceControl>,
) -> gpui_kit::AnyElement {
    let button = |suffix: &str, icon: Lucide, tip: &'static str| {
        Button::new(format!("{id}-{suffix}"))
            .ghost()
            .xsmall()
            .icon(icon)
            .tooltip(tip)
            .accessibility_label(tip)
            .opacity(0.)
            .group_hover(ROW_GROUP, |style| style.opacity(1.))
            .focus_visible(|style| style.opacity(1.))
    };
    let path = row.path.clone();
    let stage = button("stage", Lucide::Plus, "Stage").on_click(cx.listener({
        let path = path.clone();
        move |this, _, _, cx| {
            cx.stop_propagation();
            this.stage(vec![path.clone()], cx);
        }
    }));
    let unstage = button("unstage", Lucide::Minus, "Unstage").on_click(cx.listener({
        let path = path.clone();
        move |this, _, _, cx| {
            cx.stop_propagation();
            this.unstage(vec![path.clone()], cx);
        }
    }));
    let discard =
        button("discard", Lucide::Undo2, "Discard changes\u{2026}").on_click(cx.listener({
            let path = path.clone();
            move |this, _, window, cx| {
                cx.stop_propagation();
                this.ask_discard(vec![path.clone()], window, cx);
            }
        }));
    let fill = aurora::vidro(cx);
    h_flex()
        .absolute()
        .top(px(2.))
        .right(px(4.))
        .gap(px(2.))
        .rounded(px(6.))
        .group_hover(ROW_GROUP, |style| style.bg(fill))
        .children(match kind {
            GroupKind::Changes => vec![discard.into_any_element(), stage.into_any_element()],
            GroupKind::Staged => vec![unstage.into_any_element()],
            GroupKind::Conflicts => vec![stage.into_any_element()],
        })
        .into_any_element()
}

/// A heading's buttons: Unstage all, or Discard all and Stage all.
fn heading_actions(
    group: &Group,
    id: &str,
    cx: &mut Context<SourceControl>,
) -> Vec<gpui_kit::AnyElement> {
    let button = |suffix: &str, icon: Lucide, tip: &'static str| {
        Button::new(format!("{id}-{suffix}"))
            .ghost()
            .xsmall()
            .icon(icon)
            .tooltip(tip)
            .accessibility_label(tip)
    };
    if group.count == 0 {
        return Vec::new();
    }
    match group.kind {
        GroupKind::Conflicts => Vec::new(),
        GroupKind::Staged => vec![
            button("unstage-all", Lucide::Minus, "Unstage all")
                .on_click(cx.listener(|this, _, _, cx| {
                    let paths = this.paths(|f| f.staged.is_some());
                    this.unstage(paths, cx);
                }))
                .into_any_element(),
        ],
        GroupKind::Changes => vec![
            button("discard-all", Lucide::Undo2, "Discard all\u{2026}")
                .on_click(cx.listener(|this, _, window, cx| {
                    let paths = this.paths(|f| f.unstaged.is_some());
                    this.ask_discard(paths, window, cx);
                }))
                .into_any_element(),
            button("stage-all", Lucide::Plus, "Stage all")
                .on_click(cx.listener(|this, _, _, cx| {
                    let paths = this.paths(|f| f.unstaged.is_some());
                    this.stage(paths, cx);
                }))
                .into_any_element(),
        ],
    }
}
