//! A session's header: its face, its title (double-click renames, drag swaps panes in a split),
//! the buttons that open what has something to say (plan, uncommitted lines, pull request, menu,
//! and close in a split), and the card that opens while the pointer rests on the face or title.

use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wai_agent::ConfigCategory;
use wai_settings::PrState;

use super::input::SessionFacts;
use super::render::{cost_label, usage_label};
use super::view::{ChatEvent, ChatSession};
use crate::agents_view::{line_counts, plan_progress};
use crate::appearance::fonts;
use crate::campo::menu::{Menu as _, glyph};
use crate::hover::{Hover, Part, Waits};
use crate::tools::Tool;
use crate::workspace::{Dragged, DraggedSession, Workspace};
use crate::{aurora, campo, faces, pr};

/// Alone, the header has more room above the transcript; in a split, it lines up with Review's.
pub(super) const HEADER_H: f32 = 56.;
pub(super) const SPLIT_H: f32 = 40.;
const FACE_SIZE: f32 = 32.;
const SPLIT_FACE_SIZE: f32 = 24.;
const BUTTON_H: f32 = 30.;
/// From 700 px of pane down the buttons drop out whole: "#42", then lines, then plan.
const SHOW_PR: f32 = 700.;
const SHOW_LINES: f32 = 440.;
const SHOW_PLAN: f32 = 340.;
/// Narrower still (four panes in a small window) the title keeps the room: the face goes, then "…",
/// whose menu a right click on the header and the session's row open too.
const SHOW_FACE: f32 = 190.;
const SHOW_MENU: f32 = 150.;
const CARD_W: f32 = 272.;

/// Timing of the session card (`CONTRACT.md` section 6).
pub(super) const CARD_WAITS: Waits = Waits {
    open: 240,
    next: 80,
    close: 220,
};

/// What the hover card says about a session: where it works and with whom, its model, context and
/// cost.
struct CardFacts {
    place: SessionFacts,
    model: Option<String>,
    effort: Option<String>,
    usage: Option<(String, Option<String>)>,
    /// `(long_context, locked)` when the session offers the 200k / 1M switch (Claude).
    context: Option<(bool, bool)>,
}

pub(crate) fn current_choice(session: &ChatSession, category: ConfigCategory) -> Option<String> {
    let opt = session
        .model
        .config
        .iter()
        .find(|o| o.category == category)?;
    opt.values
        .iter()
        .find(|v| v.id == opt.current)
        .map(|v| v.name.clone())
        .or_else(|| (!opt.current.is_empty()).then(|| opt.current.clone()))
}

fn card_facts(session: &ChatSession) -> CardFacts {
    let usage = session
        .model
        .usage
        .as_ref()
        .map(|u| (usage_label(u), u.cost_usd.map(cost_label)));
    let context =
        (session.context_choice()).map(|choice| (session.long_context, choice.locked.is_some()));
    CardFacts {
        place: session.session_facts(),
        model: current_choice(session, ConfigCategory::Model),
        effort: current_choice(session, ConfigCategory::ThoughtLevel),
        usage,
        context,
    }
}

/// A 30 px button at the right of the header: `nevoa` at rest, `tinta` on hover or while what it
/// opens shows.
fn header_button(
    id: impl Into<ElementId>,
    on: bool,
    tip: String,
    aria: String,
    cx: &App,
) -> Stateful<Div> {
    let (ink, ring) = (aurora::tinta(cx), cx.theme().ring);
    let hover = match on {
        true => aurora::selected(cx),
        false => aurora::hover_over(cx),
    };
    h_flex()
        .id(id)
        .flex_none()
        .h(px(BUTTON_H))
        .px(px(9.))
        .gap(px(5.))
        .items_center()
        .rounded(px(8.))
        .border_1()
        .border_color(transparent_black())
        .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
        .text_size(fonts::ui(cx, 13.))
        .text_color(if on { ink } else { aurora::nevoa(cx) })
        .when(on, |el| el.bg(aurora::selected(cx)))
        .cursor_pointer()
        .hover(move |el| el.bg(hover).text_color(ink))
        .role(Role::Button)
        .aria_label(aria)
        .aria_selected(on)
        .tab_index(0)
        .focus_visible(move |el| el.border_color(ring))
        .tooltip(campo::tip(&tip))
}

/// Builds the header's `"…"` and right-click menu: the row's `session_menu` (Continue in terminal
/// is there) plus Open its browser.
fn header_menu(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    session: &Entity<ChatSession>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let menu = Workspace::session_menu(menu, workspace, session, window, cx);
    let (workspace, session) = (workspace.clone(), session.clone());
    menu.separator().row(
        PopupMenuItem::new("Open its browser")
            .icon(glyph(Lucide::Globe, cx))
            .on_click(move |_, window, cx| {
                let (workspace, session) = (workspace.clone(), session.clone());
                workspace.update(cx, |w, cx| {
                    w.show(session.clone(), true, window, cx);
                    w.open_tool(Tool::Browser, window, cx);
                });
            }),
    )
}

/// A 30×30 ghost icon button for `"…"` and `"×"`.
fn icon_button(id: &'static str, icon: impl Into<Icon>, label: &'static str, cx: &App) -> Button {
    Button::new(id)
        .ghost()
        .size(px(BUTTON_H))
        .rounded(px(8.))
        .text_color(aurora::nevoa(cx))
        .icon(icon.into().size(px(17.)))
        .tooltip(label)
        .accessibility_label(label)
}

/// One row inside the session's hover card.
fn fact_row(
    id: &'static str,
    icon: Lucide,
    tip: &str,
    aria: String,
    clickable: bool,
    cx: &App,
) -> Stateful<Div> {
    let (ink, hover, ring) = (aurora::tinta(cx), aurora::vidro(cx), cx.theme().ring);
    h_flex()
        .id(id)
        .min_h(px(26.))
        .px(px(6.))
        .gap(px(8.))
        .items_center()
        .rounded(px(7.))
        .border_1()
        .border_color(transparent_black())
        .text_size(fonts::ui(cx, 12.5))
        .text_color(aurora::tinta_2(cx))
        .when(clickable, |el| {
            el.cursor_pointer()
                .role(Role::Button)
                .tab_index(0)
                .focus_visible(move |el| el.border_color(ring))
                .hover(move |el| el.bg(hover).text_color(ink))
        })
        .aria_label(aria)
        .tooltip(campo::tip(tip))
        .child(
            Icon::new(icon)
                .size(px(14.))
                .flex_none()
                .text_color(aurora::nevoa(cx)),
        )
}

pub(super) fn new_hover(cx: &mut Context<ChatSession>) -> (Entity<Hover<()>>, Subscription) {
    let hover = cx.new(|_| Hover::new(CARD_WAITS));
    let sub = cx.observe(&hover, |_, _, cx| cx.notify());
    (hover, sub)
}

/// How tall the session's header is right now.
pub(super) fn height(in_split: bool) -> f32 {
    if in_split { SPLIT_H } else { HEADER_H }
}

impl ChatSession {
    fn close_header_hover(&self, cx: &mut Context<Self>) {
        self.header_hover.update(cx, |h, cx| h.close(cx));
    }

    /// Starts renaming the session's title in place (double-click on the title).
    pub(crate) fn start_header_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_header_hover(cx);
        let value = self.model.named_title().unwrap_or_default().to_string();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let sub = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.end_header_rename(true, window, cx),
            InputEvent::Blur => this.commit_header_rename(cx),
            _ => {}
        });
        self.header_rename = Some((input, sub));
        cx.notify();
    }

    fn end_header_rename(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        if commit {
            self.commit_header_rename(cx);
        } else {
            self.header_rename = None;
            cx.notify();
        }
        self.focus(window, cx);
    }

    fn commit_header_rename(&mut self, cx: &mut Context<Self>) {
        let Some((input, _)) = self.header_rename.take() else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        let new = (!name.is_empty() && self.model.title.as_ref() != Some(&name)).then_some(name);
        self.rename(new, cx);
    }

    /// The session's header, drawn in every pane with a session (alone 56 px, split 40 px).
    pub(super) fn render_header(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let h = height(self.in_split);
        div()
            .w_full()
            .h(px(h))
            .flex_none()
            .child(container_query(move |size, _, cx| {
                this.read(cx).header_body(f32::from(size.width), &this, cx)
            }))
    }

    fn header_body(&self, width: f32, entity: &Entity<ChatSession>, cx: &App) -> AnyElement {
        let h = height(self.in_split);
        let (pr, gap, face_size) = match self.in_split {
            true => (8., 8., SPLIT_FACE_SIZE),
            false => (12., 11., FACE_SIZE),
        };
        let title = self
            .model
            .shown_title()
            .unwrap_or("New session")
            .to_string();
        let owner = self.owner.as_ref().and_then(|o| o.upgrade());
        let menu_owner = owner.clone();
        let menu_entity = entity.clone();
        let ctx_owner = owner.clone();
        let ctx_entity = entity.clone();
        let hover = self.header_hover.clone();
        let hover_close = self.header_hover.clone();
        let show_pr = width >= SHOW_PR;
        let show_lines = width >= SHOW_LINES;
        let show_plan = width >= SHOW_PLAN;

        let face = (width >= SHOW_FACE).then(|| {
            div()
                .id("header-face")
                .flex_none()
                .child(faces::face(&self.id, faces::Mood::of(self), face_size, cx))
                .test_support()
        });

        let who = match &self.header_rename {
            Some((input, _)) => {
                let ent = entity.clone();
                h_flex()
                    .flex_1()
                    .min_w(px(80.))
                    .gap(px(gap))
                    .items_center()
                    .on_action(move |_: &Escape, window, cx| {
                        ent.update(cx, |this, cx| this.end_header_rename(false, window, cx));
                    })
                    .children(face)
                    .child(
                        div()
                            .id("session-title-input")
                            .flex_1()
                            .min_w_0()
                            .child(campo::field(
                                Input::new(input).appearance(false).small(),
                                false,
                                cx,
                            ))
                            .test_support(),
                    )
                    .into_any_element()
            }
            None => {
                let dragged = DraggedSession {
                    title: title.clone().into(),
                    source: Dragged::Open(entity.clone()),
                };
                let ink = match !self.in_split || self.in_front {
                    true => aurora::tinta(cx),
                    false => aurora::nevoa(cx),
                };
                let rename_ent = entity.clone();
                let title_el = div()
                    .id("session-title")
                    .min_w_0()
                    .truncate()
                    .text_size(fonts::ui(cx, 15.))
                    .line_height(relative(1.3))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink)
                    .aria_label(title.clone())
                    .aria_selected(self.in_front)
                    .when(self.in_split && owner.is_some(), |el| {
                        el.cursor_grab().on_drag(dragged, DraggedSession::preview)
                    })
                    .on_click(move |event: &ClickEvent, window, cx| {
                        if event.click_count() == 2 {
                            cx.stop_propagation();
                            rename_ent.update(cx, |this, cx| this.start_header_rename(window, cx));
                        }
                    })
                    .child(title)
                    .test_support();
                h_flex()
                    .id("header-who")
                    .flex_initial()
                    .min_w_0()
                    .gap(px(gap))
                    .items_center()
                    .on_hover(move |&over, _, cx| {
                        hover.update(cx, |h, cx| h.hovered((), Part::Anchor, over, cx));
                    })
                    .children(face)
                    .child(title_el)
                    .test_support()
                    .into_any_element()
            }
        };

        let open = |tool: Tool| {
            let session = entity.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                session.update(cx, |this, cx| {
                    this.close_header_hover(cx);
                    cx.emit(ChatEvent::Tool(tool));
                })
            }
        };
        let plan = show_plan
            .then(|| plan_progress(self))
            .flatten()
            .map(|(done, total)| {
                let text = format!("{done} of {total}");
                let aria = format!("{done} of {total} plan steps done. Open summary");
                let on = self.summary_open;
                let btn = header_button("header-plan", on, "Plan and subagents".into(), aria, cx)
                    .child(text);
                btn.on_click(open(Tool::Summary)).test_support()
            });

        let lines = show_lines
            .then(|| line_counts(self, cx))
            .flatten()
            .map(|(added, removed)| {
                let aria = format!("+{added}, \u{2212}{removed} lines. Open review");
                let on = self.review_open;
                let btn = header_button("header-lines", on, "Review changes".into(), aria, cx)
                    .when(added > 0, |el| {
                        el.child(div().text_color(aurora::ok(cx)).child(format!("+{added}")))
                    })
                    .when(removed > 0, |el| {
                        el.child(
                            div()
                                .text_color(aurora::erro(cx))
                                .child(format!("\u{2212}{removed}")),
                        )
                    });
                btn.on_click(open(Tool::Review)).test_support()
            });

        let pr_btn = self.pr.as_ref().filter(|_| show_pr).map(|pull| {
            let row = pr::row(pull);
            let color = match row.tone {
                pr::Tone::Red => aurora::erro(cx),
                pr::Tone::Green => aurora::ok(cx),
                pr::Tone::Grey => aurora::nevoa(cx),
            };
            let icon = match pull.state {
                PrState::Merged => Lucide::GitMerge,
                PrState::Closed => Lucide::GitPullRequestClosed,
                PrState::Open => Lucide::GitPullRequest,
            };
            let tip = format!("Open {} in browser", row.tag);
            let aria = format!("{}, {}. Open in browser", row.tag, row.subtitle);
            let url = pull.url.clone();
            header_button("header-pr", false, tip, aria, cx)
                .text_color(color)
                .child(Icon::new(icon).size(px(13.)).flex_none())
                .child(row.tag)
                .on_click(move |_, _, cx| {
                    if !url.is_empty() {
                        cx.open_url(&url);
                    }
                })
                .test_support()
        });

        let menu_hover = hover_close.clone();
        // A session that is starting is not in the workspace yet: it has no menu.
        let more = menu_owner.filter(|_| width >= SHOW_MENU).map(|workspace| {
            icon_button("session-menu", Lucide::Ellipsis, "More actions", cx).dropdown_menu(
                move |menu, window, cx| {
                    menu_hover.update(cx, |h, cx| h.close(cx));
                    header_menu(menu, &workspace, &menu_entity, window, cx)
                },
            )
        });

        let close_ent = entity.clone();
        let close = self.in_split.then(|| {
            icon_button(
                "session-close",
                IconName::Close,
                "Close pane (the session stays open)",
                cx,
            )
            .accessibility_label("Close pane")
            .on_click(move |_, _, cx| close_ent.update(cx, |_, cx| cx.emit(ChatEvent::Hide)))
        });

        let actions = h_flex()
            .id("header-actions")
            .flex_none()
            .gap(px(2.))
            .items_center()
            .children(plan)
            .children(lines)
            .children(pr_btn)
            .children(more)
            .children(close);

        let ctx_hover = hover_close.clone();
        let bar = h_flex()
            .id("session-header")
            .w_full()
            .h(px(h))
            .map(|el| match self.in_split {
                true => el.pl(px(12.)),
                false => el.pl(px(18.)),
            })
            .pr(px(pr))
            .gap(px(gap))
            .items_center()
            .child(who)
            .child(div().flex_1().min_w_0())
            .child(actions)
            .test_support();
        match ctx_owner {
            Some(workspace) => div()
                .id("session-header-menu")
                .size_full()
                .context_menu(move |menu, window, cx| {
                    ctx_hover.update(cx, |h, cx| h.close(cx));
                    header_menu(menu, &workspace, &ctx_entity, window, cx)
                })
                .child(bar)
                .into_any_element(),
            None => bar.into_any_element(),
        }
    }

    /// The card that opens after resting 240 ms on the face or title: folder, branch, agent and
    /// model, context and cost. Never takes focus.
    pub(super) fn render_header_card(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if self.header_hover.read(cx).shown().is_none() || self.header_rename.is_some() {
            return None;
        }
        let facts = card_facts(self);
        // One that is starting has no tools yet.
        let tools = self.owner.is_some();
        let open = |tool: Tool| {
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.close_header_hover(cx);
                cx.emit(ChatEvent::Tool(tool));
            })
        };
        let h = height(self.in_split);
        let left = if self.in_split { 8. } else { 12. };
        let title = self
            .model
            .shown_title()
            .unwrap_or("New session")
            .to_string();
        let hover = self.header_hover.clone();
        let place = facts.place;
        let folder_name = place.folder;
        let folder_tip = wai_settings::shown(match &self.place {
            Some(p) => &p.folder,
            None => &self.cwd,
        });
        let folder_row = fact_row(
            "header-card-folder",
            Lucide::Folder,
            &folder_tip,
            format!("Folder {folder_name}. Open files"),
            tools,
            cx,
        )
        .child(div().min_w_0().truncate().child(folder_name))
        .when(tools, |el| el.on_click(open(Tool::Files)))
        .test_support();
        let branch_row = place.branch.map(|name| {
            let icon = if place.worktree {
                Lucide::GitFork
            } else {
                Lucide::GitBranch
            };
            let aria = format!("Branch {name}. Open review");
            fact_row("header-card-branch", icon, &name, aria, tools, cx)
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_family(fonts::editor_family(cx))
                        .text_size(fonts::ui(cx, 12.))
                        .child(name),
                )
                .when(tools, |el| el.on_click(open(Tool::Review)))
                .test_support()
        });
        let model_detail: Vec<String> = [facts.model, facts.effort].into_iter().flatten().collect();
        let model_tail = model_detail.join(", ");
        let agent_tip = match model_tail.is_empty() {
            true => place.agent.clone(),
            false => format!("{}, {model_tail}", place.agent),
        };
        let agent_row = fact_row(
            "header-card-agent",
            Lucide::Bot,
            &agent_tip,
            agent_tip.clone(),
            false,
            cx,
        )
        .child(
            div()
                .flex_none()
                .text_color(aurora::tinta(cx))
                .child(place.agent),
        )
        .when(!model_tail.is_empty(), |el| {
            el.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(aurora::nevoa(cx))
                    .child(model_tail),
            )
        })
        .test_support();
        let context_row = (facts.usage.is_some() || facts.context.is_some()).then(|| {
            let (usage_text, cost_text) = match &facts.usage {
                Some((u, c)) => (Some(u.clone()), c.clone()),
                None => (None, None),
            };
            let summary_parts: Vec<&str> = [usage_text.as_deref(), cost_text.as_deref()]
                .into_iter()
                .flatten()
                .collect();
            let tip = match (summary_parts.is_empty(), facts.context) {
                (false, _) => summary_parts.join(", "),
                (true, Some((long, _))) => {
                    format!("Context window: {}", if long { "1M" } else { "200k" })
                }
                (true, None) => String::new(),
            };
            let clickable = tools && facts.usage.is_some();
            fact_row(
                "header-card-context",
                Lucide::Gauge,
                &tip,
                tip.clone(),
                clickable,
                cx,
            )
            .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
            .when_some(usage_text, |el, u| el.child(div().flex_none().child(u)))
            .when_some(cost_text, |el, c| {
                el.child(div().flex_none().text_color(aurora::nevoa(cx)).child(c))
            })
            .child(div().flex_1().min_w_0())
            .when_some(facts.context, |el, (long, locked)| {
                let next = if long { "200k" } else { "1M" };
                let now = if long { "1M" } else { "200k" };
                let chip = Button::new("header-card-window")
                    .ghost()
                    .xsmall()
                    .disabled(locked)
                    .label(now)
                    .tooltip(if locked {
                        "Context size cannot change during a turn".to_string()
                    } else {
                        format!("Switch context window to {next}")
                    })
                    .accessibility_label(format!("Context window {now}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_header_hover(cx);
                        this.set_long_context(!long, window, cx);
                    }));
                el.child(chip)
            })
            .when(clickable, |el| el.on_click(open(Tool::Summary)))
            .test_support()
        });
        // The whole title: the header cuts a long one.
        let head = div()
            .pb(px(8.))
            .mb(px(6.))
            .border_b_1()
            .border_color(aurora::borda(cx))
            .child(
                div()
                    .px(px(6.))
                    .line_clamp(3)
                    .text_size(fonts::ui(cx, 13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(aurora::tinta(cx))
                    .child(title),
            );
        let card = aurora::float(cx)
            .id("header-card")
            .w_full()
            .max_w(px(CARD_W))
            .px(px(12.))
            .py(px(10.))
            .occlude()
            .on_hover(move |&over, _, cx| {
                hover.update(cx, |h, cx| h.hovered((), Part::Card, over, cx));
            })
            .child(
                v_flex()
                    .gap(px(2.))
                    .child(head)
                    .child(folder_row)
                    .children(branch_row)
                    .child(agent_row)
                    .children(context_row),
            )
            .test_support();
        Some(
            h_flex()
                .absolute()
                .top(px(h - 2.))
                .left(px(left))
                .right(px(8.))
                .justify_start()
                .child(card)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{
        ElementId, Entity, Modifiers, MouseButton, Role, TestAppContext, VisualTestContext, px,
        size,
    };
    use wai_agent::{
        ConfigCategory, ConfigOption, ConfigValue, FileDiff, PlanEntry, SessionEvent, ToolCallView,
        ToolStatus,
    };
    use wai_settings::{PrState, PullRequest};

    use super::super::model::UsageInfo;
    use super::super::view::{ChatEvent, ChatSession};
    use crate::lifecycle::Lifecycle;
    use crate::tools::Tool;
    use crate::workspace::tests::{
        click, fake_settings, gated, launch, open, open_at, start_now, wait_until,
    };

    fn shows(id: &'static str, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some()
        })
    }

    fn give_plan(
        session: &Entity<ChatSession>,
        done: usize,
        total: usize,
        cx: &mut VisualTestContext,
    ) {
        session.update(cx, |s, cx| {
            let entries = (0..total)
                .map(|i| PlanEntry {
                    content: format!("Step {i}"),
                    status: if i < done {
                        "completed".into()
                    } else {
                        "pending".into()
                    },
                })
                .collect();
            s.handle_event(&SessionEvent::Plan(entries), cx);
        });
    }

    fn give_diff(session: &Entity<ChatSession>, cx: &mut VisualTestContext) {
        session.update(cx, |s, cx| {
            s.model.push_user("edit");
            let call = ToolCallView {
                id: "edit-1".into(),
                title: "Edit a.rs".into(),
                kind: "edit".into(),
                status: ToolStatus::Completed,
                content: vec![wai_agent::ToolContent::Diff(FileDiff {
                    path: s.cwd.join("a.rs"),
                    old_text: Some("old\n".into()),
                    new_text: "new\nline\n".into(),
                })],
                locations: Vec::new(),
                subagent: None,
            };
            s.handle_event(&SessionEvent::ToolCall(call), cx);
            s.model.on_turn_ended(&wai_agent::StopReason::EndTurn);
            s.sync_rows(None, cx);
            cx.notify();
        });
    }

    fn give_pr(
        session: &Entity<ChatSession>,
        number: u64,
        state: PrState,
        cx: &mut VisualTestContext,
    ) {
        session.update(cx, |s, cx| {
            s.set_pr(
                Some(PullRequest {
                    number,
                    url: format!("https://example.com/pull/{number}"),
                    state,
                    ..PullRequest::default()
                }),
                cx,
            );
        });
    }

    #[gpui_kit::test]
    fn header_shows_only_what_has_something_to_say(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        assert!(shows("header-face", cx));
        assert!(shows("session-title", cx));
        assert!(shows("session-menu", cx));
        assert!(!shows("header-plan", cx));
        assert!(!shows("header-lines", cx));
        assert!(!shows("header-pr", cx));
        assert!(!shows("session-close", cx));

        give_plan(&session, 3, 5, cx);
        assert!(shows("header-plan", cx));
        assert_eq!(
            crate::sidebar::tests::label("header-plan", cx).as_deref(),
            Some("3 of 5 plan steps done. Open summary")
        );
        give_diff(&session, cx);
        assert!(shows("header-lines", cx));
        give_pr(&session, 42, PrState::Merged, cx);
        assert!(shows("header-pr", cx));
        let pr_label = crate::sidebar::tests::label("header-pr", cx).unwrap();
        assert!(
            pr_label.contains("#42") && pr_label.contains("Merged"),
            "{pr_label}"
        );
    }

    #[gpui_kit::test]
    fn header_buttons_emit_tools_and_menu_has_browser_and_terminal(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        // Over the chat a tool would cover the buttons.
        workspace.update(cx, |w, _| {
            w.beside.insert("wai.agents-toggle".into(), true);
            w.beside.insert("wai.review-toggle".into(), true);
        });
        session.update(cx, |s, _| s.agent = "claude".into());
        cx.simulate_resize(size(px(1800.), px(900.)));
        give_plan(&session, 2, 4, cx);
        give_diff(&session, cx);
        let tools = Rc::new(RefCell::new(Vec::new()));
        let seen = tools.clone();
        cx.update(|_, cx| {
            cx.subscribe(&session, move |_, event: &ChatEvent, _| {
                if let ChatEvent::Tool(tool) = event {
                    seen.borrow_mut().push(*tool);
                }
            })
            .detach()
        });
        click("header-plan", cx);
        click("header-lines", cx);
        assert_eq!(*tools.borrow(), [Tool::Summary, Tool::Review]);
        let lit = cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            window.find("header-lines").selected()
        });
        assert_eq!(lit, Some(true), "lit while Review shows");

        // Both `"…"` and right-click open the row menu plus Open its browser.
        click("session-menu", cx);
        let items = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window
                    .find_all_by_role(Role::MenuItem)
                    .into_iter()
                    .filter_map(|e| e.label().map(str::to_owned))
                    .collect::<Vec<_>>()
            })
        };
        let menu = items(cx);
        assert!(menu.iter().any(|l| l.starts_with("Rename")), "{menu:?}");
        assert!(
            menu.iter().any(|l| l.starts_with("Continue in terminal")),
            "{menu:?}"
        );
        assert!(
            menu.iter().any(|l| l.starts_with("Open its browser")),
            "{menu:?}"
        );
        cx.simulate_keystrokes("escape");
        let at = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("session-header").bounds().center()
        });
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        let menu = items(cx);
        assert!(
            menu.iter().any(|l| l.starts_with("Open its browser")),
            "{menu:?}"
        );
    }

    #[gpui_kit::test]
    fn header_drops_pr_then_lines_then_plan_as_pane_shrinks(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        give_plan(&session, 3, 5, cx);
        give_diff(&session, cx);
        give_pr(&session, 42, PrState::Open, cx);

        let pane_at = |window_w: f32, cx: &mut VisualTestContext| {
            cx.simulate_resize(size(px(window_w), px(700.)));
            cx.run_until_parked();
            let width = cx.update(|window, cx| {
                window.render_frame(cx);
                window.render_frame(cx);
                f32::from(window.find("session-header").bounds().size.width)
            });
            (
                width,
                shows("header-pr", cx),
                shows("header-lines", cx),
                shows("header-plan", cx),
                shows("header-face", cx) && shows("session-title", cx) && shows("session-menu", cx),
            )
        };
        // Wide pane (>= 700 px): everything shows.
        let (w, pr, lines, plan, core) = pane_at(1512., cx);
        assert!(
            w >= 700. && pr && lines && plan && core,
            "{w} {pr} {lines} {plan} {core}"
        );
        // Find window widths that place the pane into each band.
        let chrome = 1512. - w;
        let (_, pr, lines, plan, core) = pane_at(chrome + 600., cx);
        assert!(!pr && lines && plan && core, "under 700: drops PR first");
        let (_, pr, lines, plan, core) = pane_at(chrome + 380., cx);
        assert!(!pr && !lines && plan && core, "under 440: drops lines next");

        // Open a second pane so `in_split` is true and check a ~290 px pane.
        let second = start_now(&workspace, cx);
        workspace.update_in(cx, |w, window, cx| {
            w.show(session.clone(), true, window, cx);
            w.show(second.clone(), true, window, cx);
        });
        let pane_in_split = |target_w: f32, cx: &mut VisualTestContext| {
            cx.simulate_resize(size(px(target_w), px(700.)));
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.render_frame(cx);
                let pane = window.within(ElementId::View(session.entity_id()));
                let w = f32::from(pane.find("session-header").bounds().size.width);
                (
                    w,
                    pane.try_find("header-pr").is_some(),
                    pane.try_find("header-lines").is_some(),
                    pane.try_find("header-plan").is_some(),
                    pane.try_find("header-face").is_some()
                        && pane.try_find("session-title").is_some()
                        && pane.try_find("session-menu").is_some()
                        && pane.try_find("session-close").is_some(),
                )
            })
        };
        let (sw, _, _, _, _) = pane_in_split(1200., cx);
        let (_, pr, lines, plan, core) = pane_in_split(1200. - 2. * (sw - 290.), cx);
        assert!(
            !pr && !lines && !plan && core,
            "290: only face, title, menu, and close"
        );

        // As narrow as four panes in a small window: the title still says something.
        session.update(cx, |s, cx| {
            s.model.name = Some("Write the release notes".into());
            cx.notify();
        });
        cx.simulate_resize(size(px(1200. - 2. * (sw - 120.)), px(700.)));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let pane = window.within(ElementId::View(session.entity_id()));
            let header = pane.find("session-header").bounds();
            assert!(header.size.width < px(150.), "{header:?}");
            assert!(pane.try_find("header-face").is_none());
            assert!(pane.try_find("session-menu").is_none());
            let title = pane.find("session-title").bounds();
            let close = pane.find("session-close").bounds();
            assert!(title.size.width >= px(40.), "{title:?}");
            assert!(title.right() <= close.left() && close.right() <= header.right());
            // The box's one button is whole, inside it.
            let send = pane.find("send").bounds();
            assert!(send.left() >= header.left() && send.right() <= header.right() - px(12.));
        });
    }

    #[gpui_kit::test]
    fn header_hover_card_opens_after_240ms_and_stays_on_card(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        session.update(cx, |s, cx| {
            s.head = Some(crate::git::Head {
                root: s.cwd.clone(),
                folder: s.cwd.clone(),
                branch: Some("feat/header".into()),
                worktree: false,
            });
            s.model.config.push(ConfigOption {
                id: "model".into(),
                name: "Model".into(),
                category: ConfigCategory::Model,
                current: "opus".into(),
                values: vec![ConfigValue {
                    id: "opus".into(),
                    name: "Opus".into(),
                }],
            });
            s.model.usage = Some(UsageInfo {
                used: 43_000,
                size: 200_000,
                cost_usd: Some(0.42),
            });
            cx.notify();
        });
        let who = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("header-who").bounds().center()
        });
        cx.simulate_mouse_move(who, None, Modifiers::none());
        cx.executor().advance_clock(Duration::from_millis(190));
        cx.run_until_parked();
        assert!(!shows("header-card", cx), "not open before 240 ms");

        cx.executor().advance_clock(Duration::from_millis(60));
        cx.run_until_parked();
        assert!(shows("header-card", cx), "open after 240 ms");
        assert!(shows("header-card-folder", cx));
        assert!(shows("header-card-branch", cx));
        assert!(shows("header-card-agent", cx));
        assert!(shows("header-card-context", cx));

        let card = cx.update(|window, _| window.find("header-card").bounds().center());
        cx.simulate_mouse_move(card, None, Modifiers::none());
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
        assert!(shows("header-card", cx), "stays open over the card");

        let tools = Rc::new(RefCell::new(Vec::new()));
        let seen = tools.clone();
        cx.update(|_, cx| {
            cx.subscribe(&session, move |_, event: &ChatEvent, _| {
                if let ChatEvent::Tool(tool) = event {
                    seen.borrow_mut().push(*tool);
                }
            })
            .detach()
        });
        click("header-card-branch", cx);
        assert_eq!(*tools.borrow(), [Tool::Review]);
        assert!(!shows("header-card", cx), "clicking a fact closes the card");
    }

    #[gpui_kit::test]
    fn header_double_click_renames_in_place(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.double_click("session-title", cx);
        });
        cx.run_until_parked();
        assert!(shows("session-title-input", cx));
        cx.simulate_input("Renamed header");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!shows("session-title-input", cx));
        assert_eq!(
            session.read_with(cx, |s, _| s.model.name.clone()),
            Some("Renamed header".into())
        );
    }

    #[gpui_kit::test]
    fn header_stays_for_snoozed_and_starting_sessions(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        session.update(cx, |s, cx| {
            s.set_lifecycle(
                Lifecycle::Snoozed {
                    at: 0,
                    until: chrono::Local::now().timestamp() + 3600,
                },
                cx,
            );
        });
        assert!(shows("session-header", cx));
        assert!(shows("header-face", cx));
        assert!(shows("session-title", cx));
        assert!(shows("session-menu", cx));

        // Starting session (empty id).
        session.update(cx, |s, cx| {
            s.id.clear();
            cx.notify();
        });
        assert!(shows("session-header", cx));
        assert!(shows("header-face", cx));
        assert!(shows("session-title", cx));
        assert!(shows("session-menu", cx));
    }

    /// The tools `session`'s header and card ask for from now on.
    fn asked(session: &Entity<ChatSession>, cx: &mut VisualTestContext) -> Rc<RefCell<Vec<Tool>>> {
        let tools = Rc::new(RefCell::new(Vec::new()));
        let seen = tools.clone();
        cx.update(|_, cx| {
            cx.subscribe(session, move |_, event: &ChatEvent, _| {
                if let ChatEvent::Tool(tool) = event {
                    seen.borrow_mut().push(*tool);
                }
            })
            .detach()
        });
        tools
    }

    /// Rests on the title until the card shows.
    fn rest_on_title(cx: &mut VisualTestContext) {
        let who = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("header-who").bounds().center()
        });
        cx.simulate_mouse_move(who, None, Modifiers::none());
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.run_until_parked();
        assert!(shows("header-card", cx));
    }

    /// Return and Space each press the plan once, and it is lit while Summary shows.
    #[gpui_kit::test]
    fn header_buttons_work_from_the_keyboard(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, fake_settings(""));
        cx.simulate_resize(size(px(1512.), px(900.)));
        let session = start_now(&workspace, cx);
        // Over the chat a tool would cover the buttons.
        workspace.update(cx, |w, _| w.beside.insert("wai.agents-toggle".into(), true));
        give_plan(&session, 3, 5, cx);
        let tools = asked(&session, cx);
        let plan = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.render_frame(cx);
                let plan = window.find("header-plan");
                (plan.bounds().center(), plan.selected())
            })
        };
        // A press that ends elsewhere leaves the focus on the button and is no click.
        let press = |key: &'static str, cx: &mut VisualTestContext| {
            let at = plan(cx).0;
            let away = gpui_kit::point(at.x, at.y + px(300.));
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
            cx.simulate_mouse_up(away, MouseButton::Left, Modifiers::none());
            cx.run_until_parked();
            plan(cx);
            let keystroke = gpui_kit::Keystroke::parse(key).unwrap();
            cx.simulate_event(gpui_kit::KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
            cx.run_until_parked();
        };
        assert_eq!(plan(cx).1, Some(false));
        press("enter", cx);
        assert_eq!(*tools.borrow(), [Tool::Summary]);
        assert_eq!(plan(cx).1, Some(true), "lit while Summary shows");
        press("space", cx);
        assert_eq!(*tools.borrow(), [Tool::Summary, Tool::Summary]);
        assert_eq!(plan(cx).1, Some(false));
    }

    /// A session that is starting beside another has a split's header, with its ×, and nothing
    /// that would do nothing: no menu, and a card whose facts are only read.
    #[gpui_kit::test]
    fn a_starting_session_has_only_what_works(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let tmp = tempfile::tempdir().unwrap();
        let (settings, gate) = gated("", tmp.path());
        std::fs::write(&gate, "").unwrap();
        let (workspace, cx) = open(cx, settings);
        cx.simulate_resize(size(px(1512.), px(900.)));
        let other = start_now(&workspace, cx);
        std::fs::remove_file(&gate).unwrap();
        cx.simulate_keystrokes("secondary-n");
        cx.simulate_input("build it");
        cx.simulate_keystrokes("enter");
        workspace.update_in(cx, |w, window, cx| w.show(other.clone(), true, window, cx));
        let chat = workspace.read_with(cx, |w, cx| {
            assert_eq!(w.panes.len(), 2);
            (w.drafts.iter())
                .find_map(|d| d.read(cx).starting.clone())
                .expect("starting")
        });
        let tools = asked(&chat, cx);
        let inside = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.render_frame(cx);
                let pane = window.within(ElementId::View(chat.entity_id()));
                pane.try_find(id).map(|el| el.bounds())
            })
        };
        assert_eq!(
            inside("session-header", cx).unwrap().size.height,
            px(super::SPLIT_H)
        );
        assert!(inside("session-menu", cx).is_none());
        let who = inside("header-who", cx).unwrap().center();
        cx.simulate_mouse_move(who, None, Modifiers::none());
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.run_until_parked();
        let folder = inside("header-card-folder", cx).unwrap().center();
        cx.simulate_click(folder, Modifiers::none());
        assert!(tools.borrow().is_empty());
        let close = inside("session-close", cx).unwrap().center();
        cx.simulate_click(close, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(workspace.read_with(cx, |w, _| w.panes.len()), 1);
        std::fs::write(&gate, "").unwrap();
        wait_until(cx, "the session", |cx| {
            workspace.read_with(cx, |w, _| w.sessions.len() == 2)
        });
    }

    /// A new name is on disk at once; Esc leaves the old one, and gives the prompt the focus.
    #[gpui_kit::test]
    fn a_new_title_is_saved_and_escape_keeps_the_old_one(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let (workspace, cx) = open_at(cx, fake_settings(""), Some(path.clone()));
        launch(&workspace, cx);
        while shows("approval-allow", cx) {
            click("approval-allow", cx);
        }
        let session = start_now(&workspace, cx);
        let rename = |name: &str, key: &str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.double_click("session-title", cx);
            });
            cx.run_until_parked();
            cx.simulate_input(name);
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
            assert!(!shows("session-title-input", cx));
        };
        rename("Mine", "enter", cx);
        assert!(std::fs::read_to_string(&path).unwrap().contains("Mine"));
        rename("Other", "escape", cx);
        assert_eq!(
            session.read_with(cx, |s, _| s.model.name.clone()),
            Some("Mine".into())
        );
        cx.simulate_input("back");
        session.read_with(cx, |s, cx| assert!(s.prompt_typed(cx)));
    }

    /// "#42" opens its page and nothing of wai.
    #[gpui_kit::test]
    fn the_pull_request_opens_its_page(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, fake_settings(""));
        cx.simulate_resize(size(px(1512.), px(900.)));
        let session = start_now(&workspace, cx);
        give_pr(&session, 42, PrState::Open, cx);
        let tools = asked(&session, cx);
        click("header-pr", cx);
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://example.com/pull/42")
        );
        assert!(tools.borrow().is_empty());
    }

    /// The card's folder opens Files and its context Summary, each closing the card.
    #[gpui_kit::test]
    fn the_cards_facts_open_their_tools(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (workspace, cx) = open(cx, fake_settings(""));
        let session = start_now(&workspace, cx);
        session.update(cx, |s, _| {
            s.model.usage = Some(UsageInfo {
                used: 43_000,
                size: 200_000,
                cost_usd: Some(0.42),
            });
        });
        let tools = asked(&session, cx);
        for (id, tool) in [
            ("header-card-folder", Tool::Files),
            ("header-card-context", Tool::Summary),
        ] {
            cx.simulate_mouse_move(gpui_kit::point(px(1.), px(1.)), None, Modifiers::none());
            cx.executor().advance_clock(Duration::from_millis(400));
            cx.run_until_parked();
            rest_on_title(cx);
            click(id, cx);
            assert_eq!(tools.borrow().last(), Some(&tool));
            assert!(!shows("header-card", cx), "{id} closes the card");
        }
    }
}
