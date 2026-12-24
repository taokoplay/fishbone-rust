//! Small reusable visual helpers shared by the FishBone screens.

mod call_record_table;
mod table_card;
mod trend_chart;

pub use call_record_table::{CallRecordOpen, CallRecordRow, CallRecordTable};
pub use table_card::TableCard;
pub use trend_chart::{ChartData, TrendChart};

use chrono::{Datelike, NaiveDate};
use gpui_kit::assets::IconName;
use gpui_kit::component::*;
use gpui_kit::component::{Icon, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::Palette;

/// 60 px function rail, matching `--function-rail-width` in the Electron CSS.
pub const FUNCTION_RAIL_WIDTH: f32 = 60.0;
/// 首页二级栏宽度（旧端 CockpitRail 120px）
pub const COCKPIT_RAIL_WIDTH: f32 = 120.0;
/// 40 px top strip, matching `--topbar-h`.
pub const TOPBAR_HEIGHT: f32 = 40.0;
/// Default project rail width, matching the old `--project-rail-width`.
pub const PROJECT_RAIL_WIDTH: f32 = 252.0;

pub fn weekday_label(date: NaiveDate) -> &'static str {
    ["周一", "周二", "周三", "周四", "周五", "周六", "周日"]
        [date.weekday().num_days_from_monday() as usize]
}

pub fn icon(name: IconName, size: f32, color: Hsla) -> impl IntoElement {
    Icon::new(name).with_size(px(size)).text_color(color)
}

#[allow(dead_code)]
pub fn icon_button(
    id: &'static str,
    name: IconName,
    size: f32,
    color: Hsla,
    active: bool,
    palette: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(8.))
        .cursor_pointer()
        .when(active, |this| this.bg(palette.rail_active))
        .hover(|style| style.bg(palette.rail_hover))
        .child(icon(name, 18., color))
}

/// A seven-bar sparkline shown at the right of a KPI card.
pub fn spark_bars(values: &[i64], color: Hsla, width: f32, height: f32) -> impl IntoElement {
    let max = values.iter().copied().max().unwrap_or(0).max(1) as f32;
    let bars = values.iter().map(|value| {
        let h = ((*value as f32 / max) * (height - 3.0)).max(0.0) + 3.0;
        div().w(px(4.)).h(px(h)).rounded_t(px(2.)).bg(color)
    });
    div()
        .flex()
        .items_end()
        .gap(px(2.))
        .h(px(height))
        .w(px(width))
        .children(bars)
}

/// GPUI clips `overflow_hidden` to a rectangle. The image itself needs the
/// same radius as its frame, including when `Cover` crops the source.
fn avatar_frame(
    initial: &str,
    icon_path: Option<&std::path::Path>,
    size: f32,
    radius: Pixels,
    palette: Palette,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .size(px(size))
        .rounded(radius)
        .bg(palette.fill)
        .overflow_hidden()
        .font_weight(FontWeight::SEMIBOLD)
        .map(|frame| match icon_path {
            Some(path) => frame.child(
                img(path.to_path_buf())
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded(radius),
            ),
            None => frame.child(initial.to_owned()),
        })
}

pub fn project_table_avatar(
    initial: &str,
    icon_path: Option<&std::path::Path>,
    palette: Palette,
) -> Div {
    avatar_frame(initial, icon_path, 26., px(7.), palette)
        .text_size(px(12.))
        .text_color(palette.ink2)
}

pub fn project_avatar(
    initial: &str,
    icon_path: Option<&std::path::Path>,
    size: f32,
    palette: Palette,
) -> impl IntoElement {
    avatar_frame(initial, icon_path, size, px(size * 0.18), palette)
        .text_color(palette.ink)
        .text_size(px(size * 0.38))
        .border_1()
        .border_color(palette.line)
}

/// Thin vertical separator used in the top bar / side panels.
pub fn v_separator(color: Hsla) -> impl IntoElement {
    div().w(px(1.)).h(px(16.)).bg(color)
}

/// Small pill used for statuses and metadata.
pub fn pill(label: impl Into<SharedString>, color: Hsla, bg: Hsla) -> impl IntoElement {
    div()
        .px(px(8.))
        .py(px(2.))
        .rounded_full()
        .bg(bg)
        .text_color(color)
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .child(label.into())
}

/// A simple uppercase-ish section label ("项目", "数据" …).
pub fn section_label(label: impl Into<SharedString>, color: Hsla) -> impl IntoElement {
    div()
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .child(label.into())
}

// ── Cockpit（首页）公共卡片 / 表格样式 ────────────────────────────────
// 旧端 `.cockpit-card` / `.cockpit-card-head` / `.flag` / `.stat` 的 GPUI 版。
// 今日待办、风险雷达、项目进度三张卡的外壳与表头统一使用 `TableCard::cockpit`，
// 这里保留表头内容行与 flag / stat 等单元格辅助。

/// `.cockpit-card-head` 的标题 / 提示内容行（14px 标题 / 11.5px 提示）。
/// 表头底色、圆角、13×16 内边距由 `TableCard::cockpit` 提供。
pub fn cockpit_card_head(
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    p: Palette,
) -> AnyElement {
    h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(p.muted)
                .child(hint.into()),
        )
        .into_any_element()
}

/// `.cockpit-todo .flag`: 10.5px、padding 1×5、r4、fill 底。
pub fn cockpit_flag(label: impl Into<SharedString>, color: Hsla, bg: Hsla) -> impl IntoElement {
    div()
        .px(px(5.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(bg)
        .text_color(color)
        .text_size(px(10.5))
        .font_weight(FontWeight::MEDIUM)
        .child(label.into())
}

/// `.cockpit-hrow .stat`: 14px 完成数 / 12px 总数 + 今日增量 + 3px 进度条。
pub fn cockpit_progress_stat(
    completed: usize,
    total: usize,
    today: usize,
    color: Hsla,
    p: Palette,
) -> AnyElement {
    let ratio = if total == 0 {
        0.
    } else {
        (completed as f32 / total as f32).clamp(0., 1.)
    };
    v_flex()
        .w(px(152.))
        .min_w_0()
        .flex_none()
        .gap(px(5.))
        .child(
            h_flex()
                .items_center()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(completed.to_string()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child(format!(" / {total}")),
                )
                .when(today > 0, |this| {
                    this.child(
                        div()
                            .ml(px(6.))
                            .text_size(px(10.5))
                            .text_color(p.cockpit_green)
                            .child(format!("今日 +{today}")),
                    )
                }),
        )
        .child(
            div()
                .w_full()
                .h(px(3.))
                .rounded(px(3.))
                .bg(p.fill)
                .overflow_hidden()
                .child(div().w(relative(ratio)).h_full().rounded(px(3.)).bg(color)),
        )
        .into_any_element()
}
