//! The Source Control section's body: the branch line and the groups of files.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::SourceControl;
use super::rules::{self, Group, Row};
use crate::appearance::fonts;
use crate::aurora;
use crate::files::file_mark;

impl Render for SourceControl {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            .map(|group| group_view(group, cx));
        v_flex().child(branch).children(groups).into_any_element()
    }
}

fn group_view(group: Group, cx: &App) -> Stateful<Div> {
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
        .child(div().flex_1());
    let rows = group.rows.iter().map(|row| row_view(&group, row, cx));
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

fn row_view(group: &Group, row: &Row, cx: &App) -> Stateful<Div> {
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
    h_flex()
        .id(id.clone())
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
                .child(file_mark(&row.name, muted, cx)),
        )
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_baseline()
                .child(
                    leaf("name", row.name.clone())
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
}
