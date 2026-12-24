//! Shared table / grouped-list shell: rounded card, one header surface, row dividers.
//! Table-specific cells and sorting stay with the caller.
//!
//! The shell provides the default table typography: 13px text. Callers only
//! override the size where their own design intentionally differs.

use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::Palette;

#[derive(IntoElement)]
pub struct TableCard {
    palette: Palette,
    header: AnyElement,
    rows: Vec<AnyElement>,
    footer: Option<AnyElement>,
    radius: f32,
    header_height: Option<f32>,
    header_padding_y: f32,
    header_background: Hsla,
}

impl TableCard {
    pub fn new(header: impl IntoElement, palette: Palette) -> Self {
        Self {
            palette,
            header: header.into_any_element(),
            rows: Vec::new(),
            footer: None,
            radius: 12.,
            header_height: Some(42.),
            header_padding_y: 0.,
            header_background: palette.table_head,
        }
    }

    /// 首页 cockpit 卡片：14px 圆角、表头 13×16 内边距（自动高度）、cockpit_header 底色。
    pub fn cockpit(header: impl IntoElement, palette: Palette) -> Self {
        Self {
            palette,
            header: header.into_any_element(),
            rows: Vec::new(),
            footer: None,
            radius: 14.,
            header_height: None,
            header_padding_y: 13.,
            header_background: palette.cockpit_header,
        }
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = AnyElement>) -> Self {
        self.rows = rows.into_iter().collect();
        self
    }

    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }
}

impl RenderOnce for TableCard {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let p = self.palette;
        let mut card = v_flex()
            .w_full()
            .text_size(px(13.))
            .rounded(px(self.radius))
            .border_1()
            .border_color(p.line)
            .bg(p.surface)
            .overflow_hidden()
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .when_some(self.header_height, |slot, height| slot.h(px(height)))
                    .when(self.header_padding_y > 0., |slot| {
                        slot.py(px(self.header_padding_y))
                    })
                    .px(px(16.))
                    .bg(self.header_background)
                    .rounded_tl(px(self.radius))
                    .rounded_tr(px(self.radius))
                    .border_b_1()
                    .border_color(p.line)
                    .child(self.header),
            );

        let count = self.rows.len();
        for (index, row) in self.rows.into_iter().enumerate() {
            card = card.child(
                div()
                    .w_full()
                    .when(index + 1 < count, |slot| {
                        slot.border_b_1().border_color(p.line)
                    })
                    .child(row),
            );
        }
        if let Some(footer) = self.footer {
            card = card.child(footer);
        }
        card.into_any_element()
    }
}
