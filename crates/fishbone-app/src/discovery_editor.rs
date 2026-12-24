//! "编辑规则 / GitHub" rule-editor overlay, aligned to UI mockup page 1
//! (设置 → 发现规则 → 编辑规则 → 规则配置 → 规则信息).
//!
//! The visible page (sidebar groups, field mapping table, parsed-result preview
//! and footer) follows the mockup's dark layout and the old Electron CSS tokens.
//! Basic tabs, switches and selection are interactive; the remaining rule
//! editor pages will be aligned in follow-up iterations.

use gpui_kit::assets::IconName;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::FishboneApp;
use crate::theme::Palette;
use crate::widgets::icon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiscoveryEditorRightTab {
    Info,
    Verify,
    Result,
}

pub(crate) struct DiscoveryEditorState {
    /// true = 规则配置, false = 基础信息
    pub config_tab: bool,
    pub right_tab: DiscoveryEditorRightTab,
    /// 0 基础请求 · 1 搜索请求 · 2 热门仓库 · 3 最近更新 · 4 分类筛选 · 5..8 详情页签
    pub selected: usize,
    pub charts_enabled: [bool; 2],
    pub tabs_enabled: [bool; 4],
    pub tested: bool,
}

impl Default for DiscoveryEditorState {
    fn default() -> Self {
        Self {
            config_tab: true,
            right_tab: DiscoveryEditorRightTab::Info,
            selected: 0,
            charts_enabled: [true, true],
            tabs_enabled: [true, true, true, true],
            tested: false,
        }
    }
}

struct DrField {
    label: &'static str,
    path: &'static str,
    ty: &'static str,
    required: bool,
}

const GITHUB_FIELDS: [DrField; 8] = [
    DrField {
        label: "标识 ID",
        path: "id",
        ty: "文本",
        required: true,
    },
    DrField {
        label: "标题",
        path: "full_name",
        ty: "文本",
        required: true,
    },
    DrField {
        label: "作者",
        path: "owner.login",
        ty: "文本",
        required: true,
    },
    DrField {
        label: "关键指标",
        path: "stargazers_count",
        ty: "数字",
        required: true,
    },
    DrField {
        label: "语言",
        path: "language",
        ty: "文本",
        required: false,
    },
    DrField {
        label: "简介",
        path: "description",
        ty: "文本",
        required: false,
    },
    DrField {
        label: "链接",
        path: "html_url",
        ty: "文本",
        required: false,
    },
    DrField {
        label: "forks",
        path: "forks_count",
        ty: "数字",
        required: false,
    },
];

const GITHUB_RESULTS: [(&str, &str, bool); 8] = [
    ("标识 ID", "1296269", false),
    ("标题", "octocat/Hello-World", false),
    ("作者", "octocat", false),
    ("关键指标", "4093", false),
    ("语言", "未命中", true),
    ("简介", "My first repository on GitHub!", false),
    ("链接", "https://github.com/octocat/Hello-World", false),
    ("forks", "8141", false),
];

fn c(hex: u32) -> Hsla {
    Hsla::from(rgb(hex))
}

fn alpha(mut color: Hsla, a: f32) -> Hsla {
    color.a = a;
    color
}

fn dr_well(p: Palette, dark: bool) -> Hsla {
    if dark { c(0x29282b) } else { p.card }
}

fn dr_wash(p: Palette, dark: bool) -> Hsla {
    if dark { c(0x202022) } else { p.card }
}

fn dr_tab_well(p: Palette, dark: bool) -> Hsla {
    if dark { p.surface } else { p.fill_hover }
}

fn dr_tab_active(p: Palette, dark: bool) -> Hsla {
    if dark { p.fill_hover } else { p.surface }
}

fn dr_mono(text: impl Into<SharedString>) -> Div {
    div().font_family("Menlo").child(text.into())
}

fn dr_input(p: Palette, text: &str, mono: bool) -> Div {
    let mut input = div()
        .h(px(31.))
        .px(px(9.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(px(7.))
        .border_1()
        .border_color(p.line)
        .bg(p.surface)
        .text_size(px(12.5))
        .text_color(p.ink)
        .min_w_0()
        .overflow_hidden();
    if mono {
        input = input.font_family("Menlo").text_size(px(12.));
    }
    input.child(div().min_w_0().truncate().child(text.to_string()))
}

fn dr_select_box(p: Palette, text: &str, width: f32) -> Div {
    h_flex()
        .w(px(width))
        .flex_none()
        .h(px(31.))
        .px(px(9.))
        .items_center()
        .justify_between()
        .rounded(px(7.))
        .border_1()
        .border_color(p.line)
        .bg(p.surface)
        .text_size(px(12.5))
        .text_color(p.ink)
        .child(text.to_string())
        .child(icon(IconName::ChevronDown, 13., p.muted))
}

fn dr_switch(on: bool, p: Palette) -> Div {
    let knob = Hsla::from(rgb(0xffffff));
    h_flex()
        .w(px(28.))
        .h(px(16.))
        .flex_none()
        .items_center()
        .rounded_full()
        .bg(if on { p.switch_on } else { p.fill_hover })
        .p(px(2.))
        .when(on, |this| this.justify_end())
        .child(div().size(px(12.)).rounded_full().bg(knob))
}

fn dr_small_button(p: Palette, label: &'static str, icon_name: Option<IconName>) -> Div {
    let mut button = h_flex()
        .h(px(28.))
        .px(px(9.))
        .gap(px(5.))
        .items_center()
        .rounded(px(7.))
        .border_1()
        .border_color(p.line)
        .bg(p.surface)
        .text_size(px(11.5))
        .text_color(p.ink2)
        .cursor_pointer()
        .hover(|this| this.bg(p.fill));
    if let Some(icon_name) = icon_name {
        button = button.child(icon(icon_name, 13., p.muted));
    }
    button.child(label)
}

impl FishboneApp {
    pub(crate) fn open_discovery_rule_editor(&mut self, cx: &mut Context<Self>) {
        self.discovery_editor = Some(DiscoveryEditorState::default());
        cx.notify();
    }

    pub(crate) fn render_discovery_rule_editor(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.discovery_editor.as_ref() else {
            return div().into_any_element();
        };
        let p = self.palette();
        let dark = self.dark;

        let modal = v_flex()
            .w(px(1160.))
            .h(px(800.))
            .flex_none()
            .bg(p.surface)
            .rounded(px(13.))
            .border_1()
            .border_color(p.line)
            .overflow_hidden()
            .child(self.discovery_editor_header(p, cx))
            .child(self.discovery_editor_top_nav(state, p, dark, cx))
            .when(state.config_tab, |this| {
                this.child(self.discovery_editor_workbench(state, p, dark, cx))
            })
            .when(!state.config_tab, |this| {
                this.child(self.discovery_editor_base_view(p, cx))
            })
            .child(self.discovery_editor_footer(state, p, cx));

        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(alpha(c(0x000000), 0.58))
            .occlude()
            .child(modal)
            .into_any_element()
    }

    fn discovery_editor_header(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .relative()
            .w_full()
            .h(px(52.))
            .flex_none()
            .items_center()
            .gap(px(8.))
            .pl(px(22.))
            .pr(px(48.))
            .child(icon(IconName::Github, 18., p.ink2))
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.ink)
                    .child("编辑规则"),
            )
            .child(div().text_size(px(14.)).text_color(p.muted).child("/"))
            .child(div().text_size(px(13.)).text_color(p.muted).child("GitHub"))
            .child(
                div()
                    .id("discovery-editor-close")
                    .absolute()
                    .top(px(13.))
                    .right(px(13.))
                    .size(px(26.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(|this| this.bg(p.fill))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.discovery_editor = None;
                        cx.notify();
                    }))
                    .test_support()
                    .child(icon(IconName::Close, 15., p.muted)),
            )
            .into_any_element()
    }

    fn discovery_editor_top_nav(
        &self,
        state: &DiscoveryEditorState,
        p: Palette,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tab_well = dr_tab_well(p, dark);
        let tab_active = dr_tab_active(p, dark);
        let tabs = [
            (false, "基础信息", IconName::SlidersHorizontal),
            (true, "规则配置", IconName::ListTree),
        ];

        h_flex()
            .w_full()
            .flex_none()
            .items_center()
            .justify_between()
            .px(px(22.))
            .py(px(4.))
            .child(
                h_flex()
                    .gap(px(2.))
                    .p(px(3.))
                    .rounded(px(9.))
                    .bg(tab_well)
                    .children(tabs.into_iter().map(|(value, label, icon_name)| {
                        let active = state.config_tab == value;
                        div()
                            .id(SharedString::from(if value {
                                "discovery-editor-tab-config"
                            } else {
                                "discovery-editor-tab-base"
                            }))
                            .h(px(30.))
                            .px(px(14.))
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .rounded(px(7.))
                            .cursor_pointer()
                            .when(active, |this| {
                                this.bg(tab_active)
                                    .text_color(p.ink)
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(!active, |this| this.text_color(p.ink2))
                            .child(icon(icon_name, 16., if active { p.ink } else { p.ink2 }))
                            .child(div().text_size(px(13.)).child(label))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(state) = this.discovery_editor.as_mut() {
                                    state.config_tab = value;
                                }
                                cx.notify();
                            }))
                            .test_support()
                    })),
            )
            .child(
                h_flex()
                    .id("discovery-editor-json")
                    .h(px(28.))
                    .px(px(7.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_color(p.muted)
                    .hover(|this| this.bg(p.fill).text_color(p.ink))
                    .child(icon(IconName::Code, 15., p.muted))
                    .child(div().text_size(px(12.)).child("JSON")),
            )
            .into_any_element()
    }

    fn discovery_editor_workbench(
        &self,
        state: &DiscoveryEditorState,
        p: Palette,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        h_flex()
            .w_full()
            .flex_1()
            .min_h_0()
            .items_start()
            .child(self.discovery_editor_sidebar(state, p, dark, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .min_h_0()
                    .child(self.discovery_editor_work_tabs(state, p, dark, cx))
                    .child(self.discovery_editor_work_body(state, p, dark)),
            )
            .into_any_element()
    }

    fn discovery_editor_work_tabs(
        &self,
        state: &DiscoveryEditorState,
        p: Palette,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tabs = [
            (DiscoveryEditorRightTab::Info, "规则信息"),
            (DiscoveryEditorRightTab::Verify, "对象验证"),
            (DiscoveryEditorRightTab::Result, "测试结果"),
        ];
        div()
            .w_full()
            .flex_none()
            .px(px(22.))
            .pt(px(12.))
            .border_b_1()
            .border_color(p.line)
            .child(
                h_flex()
                    .gap(px(2.))
                    .p(px(3.))
                    .rounded(px(9.))
                    .bg(dr_tab_well(p, dark))
                    .children(tabs.into_iter().map(|(value, label)| {
                        let active = state.right_tab == value;
                        div()
                            .id(SharedString::from(match value {
                                DiscoveryEditorRightTab::Info => "discovery-tab-info",
                                DiscoveryEditorRightTab::Verify => "discovery-tab-verify",
                                DiscoveryEditorRightTab::Result => "discovery-tab-result",
                            }))
                            .h(px(30.))
                            .px(px(14.))
                            .flex()
                            .items_center()
                            .rounded(px(7.))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .when(active, |this| {
                                this.bg(dr_tab_active(p, dark))
                                    .text_color(p.ink)
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(!active, |this| this.text_color(p.ink2))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(state) = this.discovery_editor.as_mut() {
                                    state.right_tab = value;
                                }
                                cx.notify();
                            }))
                            .test_support()
                    })),
            )
            .into_any_element()
    }

    fn discovery_editor_work_body(
        &self,
        state: &DiscoveryEditorState,
        p: Palette,
        dark: bool,
    ) -> AnyElement {
        match state.right_tab {
            DiscoveryEditorRightTab::Info => self.discovery_editor_info_pane(p, dark),
            DiscoveryEditorRightTab::Verify => v_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .id("discovery-verify-scroll")
                .overflow_y_scroll()
                .p(px(24.))
                .gap(px(10.))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("对象验证"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child("离线样例与链接匹配页面将在后续 UI 稿中一比一对齐。"),
                )
                .into_any_element(),
            DiscoveryEditorRightTab::Result => v_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .id("discovery-result-scroll")
                .overflow_y_scroll()
                .p(px(24.))
                .gap(px(10.))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("测试结果"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child("运行测试后的完整结果页面将在后续 UI 稿中一比一对齐。"),
                )
                .into_any_element(),
        }
    }

    fn discovery_editor_sidebar(
        &self,
        state: &DiscoveryEditorState,
        p: Palette,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = state.selected;
        let charts_on = state.charts_enabled;
        let tabs_on = state.tabs_enabled;
        let well = dr_well(p, dark);

        let mut side = v_flex()
            .id("discovery-editor-sidebar")
            .w(px(268.))
            .flex_none()
            .h_full()
            .flex_none()
            .overflow_y_scroll()
            .bg(well)
            .border_r_1()
            .border_color(p.line)
            .pt(px(14.))
            .px(px(14.))
            .pb(px(20.));

        // ── 列表 ──
        side = side.child(
            h_flex()
                .w_full()
                .h(px(28.))
                .px(px(4.))
                .items_center()
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.muted)
                        .child("列表"),
                ),
        );
        for (index, label) in [(0usize, "基础请求"), (1usize, "搜索请求")] {
            let active = selected == index;
            side = side.child(
                h_flex()
                    .id(SharedString::from(format!("discovery-side-{}", index)))
                    .w_full()
                    .h(px(38.))
                    .px(px(10.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if active { p.line } else { alpha(p.line, 0.0) })
                    .when(active, |this| this.bg(p.surface))
                    .cursor_pointer()
                    .hover(|this| this.bg(p.fill))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(state) = this.discovery_editor.as_mut() {
                            state.selected = index;
                        }
                        cx.notify();
                    }))
                    .test_support()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.5))
                            .when(active, |this| {
                                this.font_weight(FontWeight::SEMIBOLD).text_color(p.ink)
                            })
                            .when(!active, |this| this.text_color(p.ink2))
                            .child(label),
                    )
                    .child(dr_mono("GET").text_size(px(10.5)).text_color(p.muted)),
            );
        }

        side = side.child(div().w_full().h(px(1.)).bg(p.line).mt(px(14.)).mb(px(13.)));

        // ── 发现 ──
        side = side.child(
            h_flex()
                .w_full()
                .h(px(28.))
                .px(px(4.))
                .mb(px(6.))
                .items_center()
                .justify_between()
                .child(
                    h_flex()
                        .gap(px(6.))
                        .items_center()
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.muted)
                                .child("发现"),
                        )
                        .child(div().text_size(px(11.)).text_color(p.muted).child("2")),
                )
                .child(dr_small_button(p, "新增发现项", Some(IconName::Plus))),
        );
        for i in 0..2 {
            let index = 2 + i;
            let label = if i == 0 {
                "热门仓库"
            } else {
                "最近更新"
            };
            let active = selected == index;
            let on = charts_on[i];
            side = side.child(
                h_flex()
                    .w_full()
                    .h(px(38.))
                    .px(px(10.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if active { p.line } else { alpha(p.line, 0.0) })
                    .when(active, |this| this.bg(p.surface))
                    .child(
                        div()
                            .id(SharedString::from(format!("discovery-side-{}", index)))
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(12.5))
                            .when(active, |this| {
                                this.font_weight(FontWeight::SEMIBOLD).text_color(p.ink)
                            })
                            .when(!active, |this| this.text_color(p.ink2))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(state) = this.discovery_editor.as_mut() {
                                    state.selected = index;
                                }
                                cx.notify();
                            }))
                            .test_support()
                            .child(label),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("discovery-toggle-chart-{}", i)))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(state) = this.discovery_editor.as_mut() {
                                    state.charts_enabled[i] = !state.charts_enabled[i];
                                }
                                cx.notify();
                            }))
                            .test_support()
                            .child(dr_switch(on, p)),
                    ),
            );
        }
        side = side.child(
            h_flex()
                .id("discovery-side-categories")
                .w_full()
                .h(px(38.))
                .px(px(10.))
                .gap(px(7.))
                .items_center()
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|this| this.bg(p.fill))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(state) = this.discovery_editor.as_mut() {
                        state.selected = 4;
                    }
                    cx.notify();
                }))
                .test_support()
                .child(icon(IconName::Funnel, 14., p.muted))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(12.5))
                        .text_color(p.ink2)
                        .child("分类筛选"),
                )
                .child(div().text_size(px(11.)).text_color(p.muted).child("6"))
                .child(icon(IconName::Plus, 14., p.muted)),
        );

        side = side.child(div().w_full().h(px(1.)).bg(p.line).mt(px(14.)).mb(px(13.)));

        // ── 详情 ──
        side = side.child(
            h_flex()
                .w_full()
                .h(px(28.))
                .px(px(4.))
                .mb(px(6.))
                .items_center()
                .justify_between()
                .child(
                    h_flex()
                        .gap(px(6.))
                        .items_center()
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.muted)
                                .child("详情"),
                        )
                        .child(div().text_size(px(11.)).text_color(p.muted).child("4")),
                )
                .child(dr_small_button(p, "新增页签", Some(IconName::Plus))),
        );
        for i in 0..4 {
            let index = 5 + i;
            let label = ["概览", "README", "版本发布", "Issues"][i];
            let active = selected == index;
            let on = tabs_on[i];
            side = side.child(
                h_flex()
                    .w_full()
                    .h(px(38.))
                    .px(px(10.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if active { p.line } else { alpha(p.line, 0.0) })
                    .when(active, |this| this.bg(p.surface))
                    .child(
                        div()
                            .id(SharedString::from(format!("discovery-side-{}", index)))
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(12.5))
                            .when(active, |this| {
                                this.font_weight(FontWeight::SEMIBOLD).text_color(p.ink)
                            })
                            .when(!active, |this| this.text_color(p.ink2))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(state) = this.discovery_editor.as_mut() {
                                    state.selected = index;
                                }
                                cx.notify();
                            }))
                            .test_support()
                            .child(label),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("discovery-toggle-tab-{}", i)))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(state) = this.discovery_editor.as_mut() {
                                    state.tabs_enabled[i] = !state.tabs_enabled[i];
                                }
                                cx.notify();
                            }))
                            .test_support()
                            .child(dr_switch(on, p)),
                    ),
            );
        }

        side.into_any_element()
    }

    fn discovery_editor_info_pane(&self, p: Palette, dark: bool) -> AnyElement {
        let wash = dr_wash(p, dark);
        let text_muted = p.muted;

        let scope = v_flex()
            .w_full()
            .gap(px(8.))
            .child(
                h_flex()
                    .w_full()
                    .h(px(28.))
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink)
                            .child("取值范围"),
                    )
                    .child(dr_small_button(p, "还原配置", Some(IconName::ArrowLeft))),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap(px(10.))
                    .items_center()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(8.))
                            .items_center()
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(12.))
                                    .text_color(text_muted)
                                    .child("数据根路径"),
                            )
                            .child(dr_input(p, "$", true).flex_1().min_w_0()),
                    )
                    .child(dr_small_button(p, "筛选与去重", Some(IconName::Funnel))),
            );

        let fields_header = h_flex()
            .w_full()
            .h(px(28.))
            .items_center()
            .justify_between()
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink)
                            .child("字段映射"),
                    )
                    .child(
                        div()
                            .h(px(20.))
                            .px(px(6.))
                            .rounded(px(5.))
                            .bg(wash)
                            .flex()
                            .items_center()
                            .text_size(px(11.))
                            .text_color(p.muted)
                            .child("8"),
                    ),
            )
            .child(dr_small_button(p, "新增字段", Some(IconName::Plus)));

        let columns = h_flex()
            .w_full()
            .h(px(28.))
            .px(px(4.))
            .gap(px(8.))
            .items_center()
            .rounded(px(5.))
            .bg(wash)
            .text_size(px(11.))
            .text_color(p.muted)
            .child(div().w(px(96.)).flex_none().child("显示名"))
            .child(div().flex_1().min_w_0().child("取值路径 / 转换"))
            .child(div().w(px(70.)).flex_none().child("类型"))
            .child(div().w(px(28.)).flex_none().text_center().child("必填"))
            .child(div().w(px(82.)).flex_none().child("默认值"))
            .child(div().w(px(22.)).flex_none());

        let rows: Vec<AnyElement> = GITHUB_FIELDS
            .iter()
            .map(|field| {
                h_flex()
                    .w_full()
                    .h(px(52.))
                    .px(px(4.))
                    .gap(px(8.))
                    .items_center()
                    .border_b_1()
                    .border_color(p.line)
                    .child(
                        div()
                            .w(px(96.))
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(p.ink)
                            .truncate()
                            .child(field.label),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .h(px(31.))
                            .px(px(8.))
                            .gap(px(4.))
                            .items_center()
                            .rounded(px(7.))
                            .border_1()
                            .border_color(p.line)
                            .bg(p.surface)
                            .child(
                                dr_mono(field.path)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(p.ink),
                            )
                            .child(icon(IconName::SlidersHorizontal, 14., p.muted)),
                    )
                    .child(dr_select_box(p, field.ty, 70.))
                    .child(
                        div()
                            .w(px(28.))
                            .flex_none()
                            .flex()
                            .justify_center()
                            .child(dr_switch(field.required, p)),
                    )
                    .child(
                        dr_input(p, "未设置", false)
                            .w(px(82.))
                            .flex_none()
                            .text_color(p.muted),
                    )
                    .child(
                        div()
                            .w(px(22.))
                            .flex_none()
                            .flex()
                            .justify_center()
                            .child(icon(IconName::Trash, 15., p.muted)),
                    )
                    .into_any_element()
            })
            .collect();

        let status = h_flex().w_full().pt(px(10.)).items_center().child(
            div()
                .text_size(px(12.))
                .text_color(text_muted)
                .child("解析 1 条 · 未命中 1 处"),
        );

        let main_column = v_flex()
            .w(px(522.))
            .flex_none()
            .gap(px(0.))
            .child(scope)
            .child(div().h(px(10.)))
            .child(fields_header)
            .child(columns)
            .children(rows)
            .child(status);

        let preview = self.discovery_editor_preview(p);

        v_flex()
            .w_full()
            .id("discovery-rule-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(24.))
            .pt(px(20.))
            .pb(px(28.))
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .gap(px(18.))
                    .child(main_column)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .pl(px(18.))
                            .border_l_1()
                            .border_color(p.line)
                            .child(preview),
                    ),
            )
            .into_any_element()
    }

    fn discovery_editor_preview(&self, p: Palette) -> AnyElement {
        let mut preview = v_flex().w_full().gap(px(0.)).child(
            h_flex()
                .w_full()
                .h(px(39.))
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(p.line)
                .child(
                    h_flex()
                        .gap(px(5.))
                        .items_center()
                        .child(icon(IconName::CircleCheck, 15., p.code_add))
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child("解析结果"),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(2.))
                        .items_center()
                        .child(icon(IconName::ChevronLeft, 14., p.muted))
                        .child(div().text_size(px(11.5)).text_color(p.ink2).child("1 / 1"))
                        .child(icon(IconName::ChevronRight, 14., p.muted)),
                ),
        );

        for (label, value, missing) in GITHUB_RESULTS {
            preview = preview.child(
                h_flex()
                    .w_full()
                    .min_h(px(33.))
                    .gap(px(12.))
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(p.line)
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(p.muted)
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_right()
                            .truncate()
                            .text_size(px(11.5))
                            .text_color(if missing { p.muted } else { p.ink2 })
                            .child(value),
                    ),
            );
        }

        preview.into_any_element()
    }

    fn discovery_editor_footer(
        &self,
        state: &DiscoveryEditorState,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        h_flex()
            .w_full()
            .h(px(58.))
            .flex_none()
            .items_center()
            .px(px(18.))
            .gap(px(7.))
            .border_t_1()
            .border_color(p.line)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .text_color(if state.tested { p.code_add } else { p.muted })
                    .child(if state.tested {
                        "测试通过"
                    } else {
                        "待验证"
                    }),
            )
            .child(
                h_flex()
                    .h(px(33.))
                    .px(px(12.))
                    .items_center()
                    .rounded(px(7.))
                    .border_1()
                    .border_color(p.line)
                    .bg(p.surface)
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.ink2)
                    .cursor_pointer()
                    .hover(|this| this.bg(p.fill))
                    .child("取消")
                    .id("discovery-editor-cancel")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.discovery_editor = None;
                        cx.notify();
                    }))
                    .test_support(),
            )
            .child(
                h_flex()
                    .id("discovery-editor-run-test")
                    .h(px(33.))
                    .px(px(12.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(px(7.))
                    .border_1()
                    .border_color(p.line)
                    .bg(p.surface)
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.ink)
                    .cursor_pointer()
                    .hover(|this| this.bg(p.fill))
                    .child(icon(IconName::Play, 14., p.ink2))
                    .child("运行测试")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.discovery_editor.as_mut() {
                            state.tested = true;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
            .child(
                h_flex()
                    .id("discovery-editor-save")
                    .h(px(33.))
                    .px(px(12.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(px(7.))
                    .bg(p.ink)
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.surface)
                    .cursor_pointer()
                    .when(!state.tested, |this| this.opacity(0.45))
                    .child(icon(IconName::Check, 14., p.surface))
                    .child("保存修改")
                    .on_click(cx.listener(|this, _, _, cx| {
                        let Some(state) = this.discovery_editor.as_ref() else {
                            return;
                        };
                        if state.tested {
                            this.discovery_editor = None;
                            cx.notify();
                        }
                    })),
            )
            .into_any_element()
    }

    fn discovery_editor_base_view(&self, p: Palette, _cx: &mut Context<Self>) -> AnyElement {
        let field = |label: &'static str, value: &str, mono: bool| {
            v_flex()
                .gap(px(6.))
                .child(div().text_size(px(12.)).text_color(p.muted).child(label))
                .child(dr_input(p, value, mono).w_full())
        };

        v_flex()
            .w_full()
            .flex_1()
            .min_h_0()
            .id("discovery-base-scroll")
            .overflow_y_scroll()
            .items_center()
            .child(
                v_flex()
                    .w(px(760.))
                    .gap(px(14.))
                    .pt(px(26.))
                    .pb(px(26.))
                    .child(
                        v_flex()
                            .gap(px(3.))
                            .pb(px(14.))
                            .border_b_1()
                            .border_color(p.line)
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.ink)
                                    .child("来源基础信息"),
                            )
                            .child(
                                div().text_size(px(12.)).text_color(p.muted).child(
                                    "未上传时按唯一标识显示默认图标；可点击或拖入图片更换。",
                                ),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(14.))
                            .child(field("来源名称", "GitHub", false).flex_1())
                            .child(field("唯一标识", "github", true).flex_1()),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(14.))
                            .child(field("站点域名", "github.com", false).flex_1())
                            .child(field("API 域名", "api.github.com", false).flex_1()),
                    )
                    .child(field("链接格式 · 每行一条", "/{owner}/{repo}", true))
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(14.))
                            .child(field("对象类型", "仓库", false).flex_1())
                            .child(field("更新频率", "手动", false).flex_1()),
                    ),
            )
            .into_any_element()
    }
}
