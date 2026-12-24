//! Reusable call-record table: header, rows, status pills and an optional footer.
//! Page code maps records to `CallRecordRow`; the component owns layout and styles.

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{TableCard, project_table_avatar};
use crate::theme::Palette;

pub type CallRecordOpen = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

/// Display-ready values for one call-record row.
#[derive(Clone)]
pub struct CallRecordRow {
    pub id: SharedString,
    pub time: SharedString,
    pub phase: SharedString,
    pub phase_color: Hsla,
    pub client: SharedString,
    pub action: SharedString,
    pub document_path: Option<SharedString>,
    pub project_name: SharedString,
    pub project_initial: SharedString,
    pub project_icon: Option<PathBuf>,
    pub openable: bool,
}

impl CallRecordRow {
    pub fn new(
        id: impl Into<SharedString>,
        time: impl Into<SharedString>,
        phase: impl Into<SharedString>,
        phase_color: Hsla,
        client: impl Into<SharedString>,
        action: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            time: time.into(),
            phase: phase.into(),
            phase_color,
            client: client.into(),
            action: action.into(),
            document_path: None,
            project_name: "—".into(),
            project_initial: "—".into(),
            project_icon: None,
            openable: false,
        }
    }

    pub fn document_path(mut self, path: Option<String>) -> Self {
        self.document_path = path.filter(|path| !path.is_empty()).map(Into::into);
        self
    }

    pub fn project(
        mut self,
        name: impl Into<SharedString>,
        initial: impl Into<SharedString>,
        icon: Option<PathBuf>,
    ) -> Self {
        self.project_name = name.into();
        self.project_initial = initial.into();
        self.project_icon = icon;
        self
    }

    pub fn openable(mut self, openable: bool) -> Self {
        self.openable = openable;
        self
    }
}

enum TableContent {
    Rows,
    Loading(SharedString),
    Empty(SharedString),
    Error(SharedString),
}

/// A reusable calls/history table. The caller owns data loading and paging.
#[derive(IntoElement)]
pub struct CallRecordTable {
    rows: Vec<CallRecordRow>,
    palette: Palette,
    content: TableContent,
    footer: Option<AnyElement>,
    on_open: Option<CallRecordOpen>,
    id_prefix: SharedString,
}

impl CallRecordTable {
    pub fn new(rows: Vec<CallRecordRow>, palette: Palette) -> Self {
        Self {
            rows,
            palette,
            content: TableContent::Rows,
            footer: None,
            on_open: None,
            id_prefix: "call-record".into(),
        }
    }

    /// Prefix for stable row / action element ids.
    pub fn id_prefix(mut self, prefix: impl Into<SharedString>) -> Self {
        self.id_prefix = prefix.into();
        self
    }

    /// Called when an openable row action is clicked.
    pub fn on_open(mut self, handler: CallRecordOpen) -> Self {
        self.on_open = Some(handler);
        self
    }

    pub fn loading(mut self, message: impl Into<SharedString>) -> Self {
        self.content = TableContent::Loading(message.into());
        self
    }

    pub fn empty(mut self, message: impl Into<SharedString>) -> Self {
        self.content = TableContent::Empty(message.into());
        self
    }

    pub fn error(mut self, message: impl Into<SharedString>) -> Self {
        self.content = TableContent::Error(message.into());
        self
    }

    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }
}

impl RenderOnce for CallRecordTable {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let p = self.palette;
        let header = h_flex()
            .w_full()
            .h_full()
            .items_center()
            .gap(px(12.))
            .text_size(px(13.))
            .font_weight(FontWeight::NORMAL)
            .text_color(p.muted)
            .child(div().w(px(96.)).flex_none().child("时间"))
            .child(div().w(px(82.)).flex_none().child("状态"))
            .child(div().w(px(150.)).flex_none().child("凭证"))
            .child(div().flex_1().min_w_0().child("动作"))
            .child(div().w(px(190.)).flex_none().child("项目"));

        let mut card = TableCard::new(header, p);
        card = match self.content {
            TableContent::Loading(message) => card.rows([table_message(message, p.muted)]),
            TableContent::Empty(message) => card.rows([table_message(message, p.muted)]),
            TableContent::Error(message) => card.rows([table_message(message, p.danger)]),
            TableContent::Rows => card.rows(
                self.rows
                    .into_iter()
                    .map(|row| render_row(row, &self.id_prefix, &self.on_open, p)),
            ),
        };
        if let Some(footer) = self.footer {
            card = card.footer(footer);
        }
        card.into_any_element()
    }
}

fn table_message(message: SharedString, color: Hsla) -> AnyElement {
    div()
        .w_full()
        .min_h(px(180.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.5))
        .text_color(color)
        .child(message)
        .into_any_element()
}

fn render_row(
    row: CallRecordRow,
    id_prefix: &SharedString,
    on_open: &Option<CallRecordOpen>,
    p: Palette,
) -> AnyElement {
    let action_contents = v_flex()
        .min_w_0()
        .gap(px(0.))
        .child(
            h_flex()
                .min_w_0()
                .gap(px(5.))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(p.ink)
                        .child(row.action.clone()),
                )
                .when_some(row.document_path.clone(), |line, _| {
                    line.child(div().text_size(px(12.)).text_color(p.muted).child("↗"))
                }),
        )
        .when_some(row.document_path.clone(), |cell, path| {
            cell.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .line_height(px(15.))
                    .text_color(p.muted)
                    .child(path),
            )
        });

    let action_cell: AnyElement = if row.openable
        && let Some(handler) = on_open.clone()
    {
        let id = row.id.clone();
        div()
            .id(SharedString::from(format!("{id_prefix}-open-{id}")))
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .hover(|row| row.text_color(p.ink))
            .on_click(move |_, window, cx| handler(id.clone(), window, cx))
            .child(action_contents)
            .test_support()
            .into_any_element()
    } else {
        action_contents.flex_1().into_any_element()
    };

    h_flex()
        .id(SharedString::from(format!("{id_prefix}-row-{}", row.id)))
        .w_full()
        .min_h(px(56.))
        .items_center()
        .gap(px(12.))
        .px(px(16.))
        .py(px(8.))
        .text_size(px(13.))
        .font_weight(FontWeight::NORMAL)
        .text_color(p.ink2)
        .child(
            div()
                .w(px(96.))
                .flex_none()
                .text_size(px(13.))
                .text_color(p.muted)
                .child(row.time),
        )
        .child(
            div().w(px(82.)).flex_none().flex().items_center().child(
                div()
                    .px(px(8.))
                    .py(px(1.))
                    .rounded(px(6.))
                    .bg(row.phase_color.opacity(0.12))
                    .text_color(row.phase_color)
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .child(row.phase),
            ),
        )
        .child(
            div()
                .w(px(150.))
                .flex_none()
                .truncate()
                .text_size(px(13.))
                .text_color(p.ink)
                .child(row.client),
        )
        .child(action_cell)
        .child(
            h_flex()
                .w(px(190.))
                .flex_none()
                .items_center()
                .gap(px(8.))
                .child(project_table_avatar(
                    &row.project_initial,
                    row.project_icon.as_deref(),
                    p,
                ))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child(row.project_name),
                ),
        )
        .into_any_element()
}
