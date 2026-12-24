//! 首页 → 调用记录（旧端 `CallRecordsSettings` 的「概况」页）。
//!
//! 数据来自 Electron 客户端同目录的 `activity.sqlite` 预聚合表；统计查询在后台执行，
//! 通过 `fishbone-core::activity` 查询，布局按旧端 `CallRecordsSettings.css` /
//! `CallRecordStats.tsx` / `CallRecordProjectStats.tsx` 对齐。

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, NaiveDate, TimeZone};
use fishbone_core::activity::{
    self, CallBucket, CallRecord, CallRecordPage, CallRecordQuery, CallStats, CallStatsQuery,
    CallTotals,
};
use fishbone_core::{TaskItem, TaskKind};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::text::{TextView, TextViewStyle};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::FishboneApp;
use crate::call_detail::{CallDetail, CallDetailState, CallDetailView, load_call_detail};
use crate::old_icons;
use crate::theme::Palette;
use crate::widgets::*;

const CALL_DETAIL_DRAWER_WIDTH: f32 = 520.;
const CALL_DETAIL_DRAWER_ANIMATION: Duration = Duration::from_millis(260);

/// Old Electron `drawer-slide-in` curve: cubic-bezier(0.22, 0.61, 0.36, 1).
fn drawer_animation_ease(t: f32) -> f32 {
    fn coordinate(s: f32, p1: f32, p2: f32) -> f32 {
        let inv = 1. - s;
        3. * inv * inv * s * p1 + 3. * inv * s * s * p2 + s * s * s
    }
    let t = t.clamp(0., 1.);
    if t == 0. {
        return 0.;
    }
    if t == 1. {
        return 1.;
    }
    let (mut low, mut high) = (0., 1.);
    for _ in 0..20 {
        let mid = (low + high) * 0.5;
        if coordinate(mid, 0.22, 0.36) < t {
            low = mid;
        } else {
            high = mid;
        }
    }
    coordinate((low + high) * 0.5, 0.61, 1.)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CallsTab {
    Overview,
    Details,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CallsRange {
    Today,
    SevenDays,
    All,
}

impl CallsRange {
    const RANGES: [Self; 3] = [Self::Today, Self::SevenDays, Self::All];

    fn label(self) -> &'static str {
        match self {
            CallsRange::Today => "今天",
            CallsRange::SevenDays => "近 7 天",
            CallsRange::All => "全部",
        }
    }

    fn hourly(self) -> bool {
        self == CallsRange::Today
    }

    fn slug(self) -> &'static str {
        match self {
            CallsRange::Today => "today",
            CallsRange::SevenDays => "7d",
            CallsRange::All => "all",
        }
    }

    fn since_ms(self, now: chrono::DateTime<Local>) -> Option<i64> {
        match self {
            CallsRange::Today => {
                let naive = now.date_naive().and_hms_opt(0, 0, 0)?;
                Local
                    .from_local_datetime(&naive)
                    .single()
                    .map(|dt| dt.timestamp_millis())
            }
            CallsRange::SevenDays => Some(now.timestamp_millis() - 7 * 86_400_000),
            CallsRange::All => None,
        }
    }
}

/// 仅保留当前凭证的三个时间范围。切换范围不触发同步查询。
pub struct CallsState {
    pub tab: CallsTab,
    pub range: CallsRange,
    pub client: Option<String>,
    pub clients: Vec<String>,
    cache: HashMap<CallsRange, Result<CallsOverview, String>>,
    loaded_at: Option<(NaiveDate, Instant)>,
    generation: u64,
    loader: Option<Task<()>>,
    pub client_menu_open: bool,
    pub clear_confirm_open: bool,
    pub sort_key: String,
    pub sort_desc: bool,
    pub detail_items: Vec<CallRecord>,
    pub detail_total: usize,
    pub detail_loading: bool,
    pub detail_loading_more: bool,
    pub detail_error: Option<String>,
    pub detail_project: Option<String>,
    pub detail_action: Option<String>,
    pub detail_project_menu_open: bool,
    pub detail_action_menu_open: bool,
    pub selected_detail: Option<CallDetailView>,
    detail_view_generation: u64,
    detail_view_loader: Option<Task<()>>,
    pub detail_drawer_closing: bool,
    detail_drawer_animation: u64,
    detail_generation: u64,
    detail_loader: Option<Task<()>>,
}

impl Default for CallsState {
    fn default() -> Self {
        Self {
            tab: CallsTab::Overview,
            range: CallsRange::SevenDays,
            client: None,
            clients: Vec::new(),
            cache: HashMap::new(),
            loaded_at: None,
            generation: 0,
            loader: None,
            client_menu_open: false,
            clear_confirm_open: false,
            sort_key: "total".into(),
            sort_desc: true,
            detail_items: Vec::new(),
            detail_total: 0,
            detail_loading: false,
            detail_loading_more: false,
            detail_error: None,
            detail_project: None,
            detail_action: None,
            detail_project_menu_open: false,
            detail_action_menu_open: false,
            selected_detail: None,
            detail_generation: 0,
            detail_loader: None,
            detail_view_generation: 0,
            detail_view_loader: None,
            detail_drawer_closing: false,
            detail_drawer_animation: 0,
        }
    }
}

impl CallsState {
    fn current(&self) -> Option<&CallsOverview> {
        self.cache.get(&self.range)?.as_ref().ok()
    }

    pub(crate) fn stale(&self, today: NaiveDate) -> bool {
        self.loaded_at
            .is_none_or(|(day, at)| day != today || at.elapsed() >= Duration::from_secs(30))
    }

    fn begin_load(&mut self, today: NaiveDate) -> u64 {
        if self.loaded_at.is_some_and(|(day, _)| day != today) {
            self.cache.clear();
        }
        self.loaded_at = Some((today, Instant::now()));
        self.generation += 1;
        self.generation
    }

    fn select_client(&mut self, client: Option<String>) {
        if self.client != client {
            self.client = client;
            self.cache.clear();
        }
    }

    fn receive(
        &mut self,
        generation: u64,
        range: CallsRange,
        result: Result<CallsOverview, String>,
        clients: Option<Vec<String>>,
    ) -> Option<bool> {
        if self.generation != generation {
            return None;
        }
        let mut redraw = self.range == range;
        if let Some(names) = clients {
            if self
                .client
                .as_ref()
                .is_some_and(|name| !names.contains(name))
            {
                self.select_client(None);
                redraw = true;
            }
            redraw |= self.clients != names;
            self.clients = names;
        }
        self.cache.insert(range, result);
        Some(redraw)
    }

    fn apply_detail_page(&mut self, page: CallRecordPage, append: bool) {
        if append {
            let known = self
                .detail_items
                .iter()
                .map(|item| item.id.clone())
                .collect::<std::collections::HashSet<_>>();
            self.detail_items.extend(
                page.items
                    .into_iter()
                    .filter(|item| !known.contains(&item.id)),
            );
        } else {
            self.detail_items = page.items;
        }
        self.detail_total = page.total;
    }
}

impl FishboneApp {
    pub(crate) fn reload_call_details(&mut self, cx: &mut Context<Self>) {
        let now = Local::now();
        let generation = self.calls.detail_generation.wrapping_add(1);
        self.calls.detail_generation = generation;
        self.calls.detail_items.clear();
        self.calls.detail_total = 0;
        self.calls.detail_loading = true;
        self.calls.detail_loading_more = false;
        self.calls.detail_error = None;
        self.calls.selected_detail = None;
        self.calls.detail_drawer_closing = false;
        self.calls.detail_view_generation = self.calls.detail_view_generation.wrapping_add(1);
        let selected = self.calls.client.clone();
        let project_filter = self.calls.detail_project.clone().map(|project| {
            if project.is_empty() {
                None
            } else {
                Some(project)
            }
        });
        let action_filter = self.calls.detail_action.clone();
        let range = self.calls.range;
        self.calls.detail_loader = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let path = activity::default_activity_path()
                        .ok_or_else(|| "找不到 activity.sqlite".to_string())?;
                    let query = CallRecordQuery {
                        since_ms: range.since_ms(now),
                        client: selected,
                        project_id: project_filter,
                        action: action_filter,
                        limit: 100,
                        offset: 0,
                        ..Default::default()
                    };
                    activity::call_records_at(&path, &query)
                        .map_err(|error| format!("读取调用明细失败：{error}"))
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.calls.detail_generation != generation {
                    return;
                }
                app.calls.detail_loading = false;
                match result {
                    Ok(page) => app.calls.apply_detail_page(page, false),
                    Err(error) => app.calls.detail_error = Some(error),
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn open_call_detail(&mut self, record: CallRecord, cx: &mut Context<Self>) {
        self.calls.detail_view_generation = self.calls.detail_view_generation.wrapping_add(1);
        let generation = self.calls.detail_view_generation;
        self.calls.detail_drawer_closing = false;
        self.calls.detail_drawer_animation = self.calls.detail_drawer_animation.wrapping_add(1);
        self.calls.selected_detail = Some(CallDetailView::loading(record.clone()));
        let db_path = self.db.as_ref().map(|db| db.path().to_path_buf());
        self.calls.detail_view_loader = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { load_call_detail(db_path.as_deref(), &record) })
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.calls.detail_view_generation != generation {
                    return;
                }
                if let Some(view) = app.calls.selected_detail.as_mut() {
                    view.state = match result {
                        Ok(detail) => CallDetailState::Ready(detail),
                        Err(error) => CallDetailState::Error(error),
                    };
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(crate) fn close_call_detail(&mut self, cx: &mut Context<Self>) {
        if self.calls.selected_detail.is_none() || self.calls.detail_drawer_closing {
            return;
        }
        self.calls.detail_drawer_closing = true;
        self.calls.detail_drawer_animation = self.calls.detail_drawer_animation.wrapping_add(1);
        let animation = self.calls.detail_drawer_animation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(CALL_DETAIL_DRAWER_ANIMATION)
                .await;
            let _ = this.update(cx, |app, cx| {
                if !app.calls.detail_drawer_closing
                    || app.calls.detail_drawer_animation != animation
                {
                    return;
                }
                app.calls.selected_detail = None;
                app.calls.detail_drawer_closing = false;
                app.calls.detail_view_generation = app.calls.detail_view_generation.wrapping_add(1);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn load_more_call_details(&mut self, cx: &mut Context<Self>) {
        if self.calls.detail_loading
            || self.calls.detail_loading_more
            || self.calls.detail_items.len() >= self.calls.detail_total
        {
            return;
        }
        let generation = self.calls.detail_generation;
        let offset = self.calls.detail_items.len();
        let now = Local::now();
        let selected = self.calls.client.clone();
        let project_filter = self.calls.detail_project.clone().map(|project| {
            if project.is_empty() {
                None
            } else {
                Some(project)
            }
        });
        let action_filter = self.calls.detail_action.clone();
        let range = self.calls.range;
        self.calls.detail_loading_more = true;
        self.calls.detail_loader = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let path = activity::default_activity_path()
                        .ok_or_else(|| "找不到 activity.sqlite".to_string())?;
                    let query = CallRecordQuery {
                        since_ms: range.since_ms(now),
                        client: selected,
                        project_id: project_filter,
                        action: action_filter,
                        limit: 100,
                        offset,
                        ..Default::default()
                    };
                    activity::call_records_at(&path, &query)
                        .map_err(|error| format!("读取调用明细失败：{error}"))
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.calls.detail_generation != generation {
                    return;
                }
                app.calls.detail_loading_more = false;
                if let Ok(page) = result {
                    app.calls.apply_detail_page(page, true);
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn reload_calls(&mut self, cx: &mut Context<Self>) {
        let now = Local::now();
        if self.calls.tab == CallsTab::Details {
            self.reload_call_details(cx);
        }
        let generation = self.calls.begin_load(now.date_naive());
        let first = self.calls.range;
        let selected = self.calls.client.clone();
        let p = self.palette();
        // 新请求替换旧任务。后台优先准备当前范围，预取结果只在对应范围可见时重绘。
        self.calls.loader = Some(cx.spawn(async move |this, cx| {
            let credentials = cx
                .background_executor()
                .spawn(async move {
                    let path = activity::default_activity_path()
                        .ok_or_else(|| "找不到 activity.sqlite".to_string())?;
                    let clients = activity::stats_clients_at(&path)
                        .map_err(|e| format!("读取调用凭证失败：{e}"))?;
                    let client = selected.filter(|name| clients.contains(name));
                    Ok::<_, String>((path, clients, client))
                })
                .await;
            let (path, clients, client) = match credentials {
                Ok(value) => value,
                Err(error) => {
                    let _ = this.update(cx, |app, cx| {
                        if app.calls.generation == generation {
                            for range in CallsRange::RANGES {
                                app.calls.cache.insert(range, Err(error.clone()));
                            }
                            app.calls.loaded_at = None;
                            cx.notify();
                        }
                    });
                    return;
                }
            };
            let mut clients = Some(clients);
            for range in
                std::iter::once(first).chain(CallsRange::RANGES.into_iter().filter(|r| *r != first))
            {
                let path = path.clone();
                let query = CallStatsQuery {
                    since_ms: range.since_ms(now),
                    client: client.clone(),
                    hourly: range.hourly(),
                };
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        activity::call_stats_at(&path, &query)
                            .map(|stats| CallsOverview::new(stats, p))
                            .map_err(|error| format!("读取调用统计失败：{error}"))
                    })
                    .await;
                let keep_loading = this.update(cx, |app, cx| {
                    let state = &mut app.calls;
                    let Some(redraw) = state.receive(generation, range, result, clients.take())
                    else {
                        return false;
                    };
                    // 复用 img() 的资源缓存，只预取其他范围首屏会用到的项目图标。
                    if state.range != range
                        && let Some(Ok(overview)) = state.cache.get(&range)
                    {
                        for row in overview.rows.iter().take(8) {
                            if let Some(path) = app.project_icon_paths.get(&row.key) {
                                let _ = cx.fetch_asset::<ImgResourceLoader>(&path.clone().into());
                            }
                        }
                    }
                    if redraw {
                        cx.notify();
                    }
                    true
                });
                if !matches!(keep_loading, Ok(true)) {
                    break;
                }
            }
        }));
    }
}

fn domain_label(key: &str) -> &str {
    match key {
        "knowledge" => "知识库",
        "version" => "版本",
        "task" => "任务",
        "inspiration" => "灵感",
        "project" => "项目",
        "materials" => "素材",
        "other" => "其他",
        _ => key,
    }
}

fn action_label(key: &str) -> &str {
    match key {
        "read" => "读取",
        "create" => "新建",
        "bind" => "关联",
        "update" => "修改",
        "append" => "追加",
        "move" => "移动",
        "delete" => "删除",
        "import" => "导入",
        _ => key,
    }
}

const DETAIL_ACTIONS: [&str; 8] = [
    "read", "create", "bind", "update", "append", "move", "delete", "import",
];

fn subject_label(key: &str) -> &str {
    match key {
        "vault" => "知识库",
        "folder" => "文件夹",
        "document" => "文档",
        "version" => "版本",
        "build" => "测试构建",
        "task" => "需求 / BUG",
        "inspiration" => "灵感",
        "project" => "项目",
        "material" => "素材",
        "other" => "其他",
        _ => key,
    }
}

fn phase_label(key: &str) -> &'static str {
    match key {
        "started" => "进行中",
        "succeeded" => "成功",
        "failed" => "失败",
        "partial" => "部分成功",
        "unknown" => "中断",
        _ => "未知",
    }
}

fn phase_color(key: &str, p: Palette) -> Hsla {
    match key {
        "succeeded" => p.cockpit_green,
        "failed" => p.type_bug,
        "partial" => p.cockpit_amber,
        _ => p.muted,
    }
}

fn call_time(timestamp: i64) -> String {
    chrono::DateTime::from_timestamp_millis(timestamp)
        .map(|date| date.with_timezone(&Local).format("%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "—".into())
}

fn call_record_action(record: &CallRecord) -> String {
    format!(
        "{} {}",
        action_label(&record.action),
        subject_label(&record.subject)
    )
}

fn can_open_call_record(record: &CallRecord) -> bool {
    record.phase == "succeeded"
        && record.action != "delete"
        && (record.resource_id.is_some()
            || record.document_path.is_some()
            || (record.subject == "project" && record.project_id.is_some()))
}

fn call_detail_date_ms(timestamp: i64) -> String {
    chrono::DateTime::from_timestamp_millis(timestamp)
        .map(|date| {
            date.with_timezone(&Local)
                .format("%Y/%m/%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "—".into())
}

fn call_detail_date(value: Option<&str>) -> String {
    let Some(value) = value.filter(|value| !value.trim().is_empty()) else {
        return "—".into();
    };
    if let Ok(date) = chrono::DateTime::parse_from_rfc3339(value) {
        return date
            .with_timezone(&Local)
            .format("%Y/%m/%d %H:%M:%S")
            .to_string();
    }
    for format in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(date) = chrono::NaiveDateTime::parse_from_str(value, format) {
            return date.format("%Y/%m/%d %H:%M:%S").to_string();
        }
    }
    value.to_string()
}

fn call_detail_tags(tags: &[String]) -> Option<String> {
    let clean: Vec<&str> = tags
        .iter()
        .map(String::as_str)
        .filter(|tag| !tag.trim().is_empty())
        .collect();
    (!clean.is_empty()).then(|| clean.join(" · "))
}

fn call_task_status(kind: TaskKind, status: &str) -> String {
    match (kind, status) {
        (TaskKind::Requirement, "inbox") => "收集箱",
        (TaskKind::Requirement, "evaluating") => "待评估",
        (TaskKind::Requirement, "planned") => "待排期",
        (TaskKind::Requirement, "doing") => "进行中",
        (TaskKind::Requirement, "verifying") => "待验证",
        (TaskKind::Requirement, "done") => "已完成",
        (TaskKind::Requirement, "dropped") => "已放弃",
        (TaskKind::Bug, "open") => "待修复",
        (TaskKind::Bug, "in_progress") => "修复中",
        (TaskKind::Bug, "pending_verify") => "待验证",
        (TaskKind::Bug, "verified") => "已验证关闭",
        (TaskKind::Bug, "cannot_repro") => "无法复现",
        (TaskKind::Bug, "wontfix") => "不修复",
        _ => status,
    }
    .to_string()
}

fn call_task_priority(kind: TaskKind, item: &TaskItem) -> Option<String> {
    let raw = if kind == TaskKind::Requirement {
        item.priority.as_deref()
    } else {
        item.severity.as_deref()
    }?;
    let label = match (kind, raw) {
        (TaskKind::Requirement, "P0") => "P0 立即做",
        (TaskKind::Requirement, "P1") => "P1 本版本",
        (TaskKind::Requirement, "P2") => "P2 常规",
        (TaskKind::Requirement, "P3") => "P3 以后再说",
        (TaskKind::Bug, "blocker") => "致命",
        (TaskKind::Bug, "critical") => "严重",
        (TaskKind::Bug, "major") => "一般",
        (TaskKind::Bug, "minor") => "轻微",
        _ => raw,
    };
    Some(label.to_string())
}

fn call_inspiration_status(status: &str) -> String {
    match status {
        "storage" => "存储中",
        "adopted" => "已采纳",
        "dropped" => "已放弃",
        _ => status,
    }
    .to_string()
}

fn call_version_status(status: &str) -> String {
    match status {
        "planning" => "规划中",
        "developing" => "开发中",
        "testing" => "测试中",
        "released" => "已发布",
        "deprecated" => "已废弃",
        _ => status,
    }
    .to_string()
}

fn call_version_devices(raw: Option<&str>) -> Option<String> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(values) = serde_json::from_str::<Vec<String>>(raw) {
        return (!values.is_empty()).then(|| values.join(" · "));
    }
    Some(raw.replace(',', " · "))
}

fn call_detail_field(label: &'static str, value: String, p: Palette) -> AnyElement {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(3.))
        .child(div().text_size(px(11.)).text_color(p.muted).child(label))
        .child(
            div()
                .text_size(px(13.))
                .line_height(relative(1.65))
                .text_color(p.ink2)
                .child(value),
        )
        .into_any_element()
}

fn call_detail_field_grid(fields: Vec<(&'static str, String)>, p: Palette) -> AnyElement {
    let mut rows: Vec<AnyElement> = Vec::new();
    let mut fields = fields.into_iter();
    while let Some(first) = fields.next() {
        let mut row = h_flex().w_full().items_start().gap(px(18.));
        row = row.child(call_detail_field(first.0, first.1, p));
        if let Some(second) = fields.next() {
            row = row.child(call_detail_field(second.0, second.1, p));
        } else {
            row = row.child(div().flex_1().min_w_0());
        }
        rows.push(row.into_any_element());
    }
    v_flex()
        .w_full()
        .gap(px(14.))
        .children(rows)
        .into_any_element()
}

fn call_detail_markdown_field(
    id: impl Into<ElementId>,
    label: &'static str,
    text: String,
    p: Palette,
) -> AnyElement {
    let style = TextViewStyle {
        paragraph_gap: rems(0.5),
        heading_base_font_size: px(14.),
        heading_font_size: Some(std::sync::Arc::new(|level, _| match level {
            1 => px(18.),
            2 => px(16.),
            3 => px(14.5),
            _ => px(13.5),
        })),
        is_dark: p.is_dark,
        ..TextViewStyle::default()
    };
    let markdown = TextView::markdown(id, text)
        .style(style)
        .scrollable(false)
        .selectable(true)
        .text_size(px(13.))
        .line_height(relative(1.7))
        .text_color(p.ink2)
        .w_full()
        .on_link_click(|url, _, _, cx| {
            if url.starts_with("http://") || url.starts_with("https://") {
                cx.open_url(url.as_ref());
            }
        });
    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(3.))
        .child(div().text_size(px(11.)).text_color(p.muted).child(label))
        .child(markdown)
        .into_any_element()
}

fn format_duration(ms: f64) -> String {
    if ms < 1000.0 {
        format!("{:.0} ms", ms.round())
    } else {
        format!("{:.1} s", ms / 1000.0)
    }
}

fn percent(ok: i64, total: i64) -> f64 {
    if total > 0 {
        ((ok as f64 / total as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    }
}

fn top_dimensions(rows: &[CallBucket], field: fn(&CallBucket) -> &str) -> Vec<String> {
    let mut totals: HashMap<&str, i64> = HashMap::new();
    for row in rows {
        let name = field(row);
        if !name.is_empty() {
            *totals.entry(name).or_default() += row.totals.total;
        }
    }
    let mut top: Vec<(&str, i64)> = totals.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    top.into_iter()
        .take(4)
        .map(|(name, _)| name.to_owned())
        .collect()
}

fn build_trend(
    rows: &[CallBucket],
    dimensions: &[String],
    field: fn(&CallBucket) -> &str,
    label: fn(&str) -> &str,
    p: Palette,
) -> ChartData {
    let colors = [p.type_req, p.type_bug, p.type_ins];
    let top = &dimensions[..dimensions.len().min(colors.len())];
    let mut data = ChartData::new(
        top.iter()
            .zip(colors)
            .map(|(name, color)| (label(name).to_owned(), color)),
    );

    let mut by_key: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for row in rows {
        let name = field(row);
        if let Some(index) = top.iter().position(|key| key == name) {
            let entry = by_key
                .entry(row.key.clone())
                .or_insert_with(|| vec![0.; top.len()]);
            entry[index] += row.totals.total as f64;
        }
    }
    // 「今天」按小时：把没有调用的小时补 0，X 轴完整 0–23。
    if let Some(date) = by_key
        .keys()
        .next()
        .and_then(|key| key.split_once(' '))
        .map(|(date, _)| date.to_owned())
    {
        for hour in 0..24 {
            by_key.entry(format!("{date} {hour:02}")).or_default();
        }
    }
    for (key, values) in by_key {
        if let Some((_, hour)) = key.split_once(' ') {
            data.push(format!("{hour}:00"), format!("{hour} 点"), values);
        } else if let Ok(date) = NaiveDate::parse_from_str(&key, "%Y-%m-%d") {
            data.push(
                format!("{}/{}", date.month(), date.day()),
                weekday_label(date),
                values,
            );
        } else {
            data.push(key, "", values);
        }
    }
    data
}

fn calls_stat_card(
    label: &'static str,
    value: String,
    sub: String,
    warn: bool,
    p: Palette,
) -> AnyElement {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(4.))
        .py(px(12.))
        .px(px(14.))
        .rounded(px(10.))
        .bg(p.cockpit_header)
        .child(div().text_size(px(11.5)).text_color(p.muted).child(label))
        .child(
            div()
                .text_size(px(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(relative(1.2))
                .text_color(if warn { p.type_bug } else { p.ink })
                .child(value),
        )
        .child(div().text_size(px(11.)).text_color(p.muted).child(sub))
        .into_any_element()
}

fn sort_icon(key: &str, active_key: &str, desc: bool, p: Palette) -> AnyElement {
    let inactive = key != active_key;
    let (data, color, height) = if inactive {
        (old_icons::SORT_NONE, p.muted.opacity(0.35), 10.)
    } else if desc {
        (old_icons::SORT_DESC, p.ink, 10.)
    } else {
        (old_icons::SORT_ASC, p.ink, 10.)
    };
    let width = if inactive {
        height * 412.098 / 400.
    } else {
        height * 461.711 / 400.
    };
    svg()
        .data(data.as_bytes())
        .w(px(width))
        .h(px(height))
        .flex_none()
        .text_color(color)
        .into_any_element()
}

fn sep_line(p: Palette) -> AnyElement {
    div()
        .w(px(40.))
        .flex_none()
        .self_stretch()
        .flex()
        .justify_center()
        .child(div().w(px(1.)).h_full().bg(p.line))
        .into_any_element()
}

struct CallsOverview {
    totals: CallTotals,
    clients: usize,
    domain_trend: Arc<ChartData>,
    action_trend: Arc<ChartData>,
    domains: Vec<String>,
    actions: Vec<String>,
    rows: Vec<CallsProjectRow>,
}

struct CallsProjectRow {
    key: String,
    domain_counts: Vec<i64>,
    action_counts: Vec<i64>,
    totals: CallTotals,
    rate: f64,
    avg: f64,
}

impl CallsOverview {
    fn new(stats: CallStats, p: Palette) -> Self {
        // 同一范围的曲线和表头使用同一排名：曲线取前三，表格取前四。
        let domain: fn(&CallBucket) -> &str = |row| &row.domain;
        let action: fn(&CallBucket) -> &str = |row| &row.action;
        let domains = top_dimensions(&stats.by_project_domain, domain);
        let actions = top_dimensions(&stats.by_project_action, action);
        let domain_trend = Arc::new(build_trend(
            &stats.by_day_domain,
            &domains,
            domain,
            domain_label,
            p,
        ));
        let action_trend = Arc::new(build_trend(
            &stats.by_day_action,
            &actions,
            action,
            action_label,
            p,
        ));
        let mut rows: Vec<_> = stats
            .by_project
            .into_iter()
            .map(|bucket| {
                let totals = bucket.totals;
                CallsProjectRow {
                    key: bucket.key,
                    domain_counts: vec![0; domains.len()],
                    action_counts: vec![0; actions.len()],
                    rate: percent(totals.ok, totals.total),
                    avg: totals.duration_ms as f64 / totals.total.max(1) as f64,
                    totals,
                }
            })
            .collect();
        let mut by_project: HashMap<_, _> = rows
            .iter_mut()
            .map(|row| {
                (
                    row.key.as_str(),
                    (&mut row.domain_counts, &mut row.action_counts),
                )
            })
            .collect();
        for bucket in &stats.by_project_domain {
            if let Some((counts, _)) = by_project.get_mut(bucket.key.as_str())
                && let Some(i) = domains.iter().position(|name| name == &bucket.domain)
            {
                counts[i] += bucket.totals.total;
            }
        }
        for bucket in &stats.by_project_action {
            if let Some((_, counts)) = by_project.get_mut(bucket.key.as_str())
                && let Some(i) = actions.iter().position(|name| name == &bucket.action)
            {
                counts[i] += bucket.totals.total;
            }
        }
        Self {
            totals: stats.totals,
            clients: stats.clients,
            domain_trend,
            action_trend,
            domains,
            actions,
            rows,
        }
    }
}

impl FishboneApp {
    pub(crate) fn render_calls(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let state = &self.calls;

        // ── 标题 ──
        let header = v_flex().min_w_0().child(
            div()
                .text_size(px(34.))
                .line_height(relative(1.18))
                .font_weight(FontWeight::BOLD)
                .text_color(p.ink)
                .mb(px(6.))
                .child("调用记录"),
        ).child(
            div()
                .text_size(px(13.))
                .line_height(relative(1.5))
                .text_color(p.muted)
                .child("Agent（MCP）与桌面端对项目的操作流水，按凭证区分来源。明细只保留最近几天，清理明细不影响统计数据。"),
        );

        // ── 概况 / 明细 分段 ──
        let tabs = h_flex()
            .gap(px(2.))
            .p(px(3.))
            .rounded(px(9.))
            .bg(p.fill)
            .children(
                [(CallsTab::Overview, "概况"), (CallsTab::Details, "明细")]
                    .into_iter()
                    .map(|(tab, label)| {
                        let active = state.tab == tab;
                        div()
                            .id(SharedString::from(format!("calls-tab-{}", label)))
                            .flex()
                            .items_center()
                            .h(px(30.))
                            .px(px(14.))
                            .rounded(px(7.))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .when(active, |this| {
                                this.bg(p.surface)
                                    .text_color(p.ink)
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(!active, |this| {
                                this.text_color(p.ink2)
                                    .hover(|style| style.text_color(p.ink))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.calls.tab = tab;
                                if tab == CallsTab::Details {
                                    this.reload_call_details(cx);
                                }
                                cx.notify();
                            }))
                            .child(label)
                            .test_support()
                    }),
            );

        // ── 时间范围 ──
        let range_tabs = h_flex()
            .gap(px(2.))
            .p(px(3.))
            .rounded(px(10.))
            .bg(p.fill)
            .children(CallsRange::RANGES.into_iter().map(|range| {
                let active = state.range == range;
                div()
                    .id(SharedString::from(format!("calls-range-{}", range.slug())))
                    .flex()
                    .items_center()
                    .h(px(26.))
                    .px(px(12.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(active, |this| this.bg(p.surface).text_color(p.ink))
                    .when(!active, |this| {
                        this.text_color(p.muted)
                            .hover(|style| style.text_color(p.ink2))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.calls.range != range {
                            this.calls.range = range;
                            if this.calls.tab == CallsTab::Details
                                || this.calls.stale(Local::now().date_naive())
                            {
                                this.reload_calls(cx);
                            }
                            cx.notify();
                        }
                    }))
                    .child(range.label())
                    .test_support()
            }));

        // ── 凭证筛选下拉（受控 Popover，选中后关闭） ──
        let client_label = state.client.clone().unwrap_or_else(|| "全部凭证".into());
        let client_trigger = Button::new("calls-client-filter")
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(p.fill)
                    .foreground(p.ink2)
                    .hover_foreground(p.ink)
                    .hover(p.fill_hover)
                    .active(p.fill_hover),
            )
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(p.line)
            .child(
                h_flex()
                    .gap(px(5.))
                    .items_center()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .child(client_label)
                    .child(icon(IconName::ChevronDown, 14., p.muted)),
            );
        let mut client_rows: Vec<AnyElement> = Vec::new();
        let mut push_client_row = |label: String, value: Option<String>, cx: &mut Context<Self>| {
            let selected = state.client == value;
            let value_for_click = value.clone();
            client_rows.push(
                h_flex()
                    .id(SharedString::from(format!("calls-client-item-{}", label)))
                    .w_full()
                    .h(px(30.))
                    .px(px(8.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|this| this.bg(p.fill))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.calls.client_menu_open = false;
                        if this.calls.client != value_for_click {
                            this.calls.select_client(value_for_click.clone());
                            this.reload_calls(cx);
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.5))
                            .text_color(if selected { p.ink } else { p.ink2 })
                            .child(label),
                    )
                    .child(if selected {
                        icon(IconName::Check, 14., p.muted).into_any_element()
                    } else {
                        div().w(px(14.)).h(px(14.)).into_any_element()
                    })
                    .test_support()
                    .into_any_element(),
            );
        };
        push_client_row("全部凭证".into(), None, cx);
        for name in &state.clients {
            push_client_row(name.clone(), Some(name.clone()), cx);
        }
        let mut shadow = Hsla::from(gpui_kit::rgb(0x000000));
        shadow.a = if self.dark { 0.35 } else { 0.12 };
        let client_menu = v_flex()
            .id("calls-client-menu")
            .w(px(180.))
            .max_h(px(280.))
            .overflow_y_scroll()
            .rounded(px(8.))
            .border_1()
            .border_color(p.line)
            .bg(p.surface)
            .p(px(4.))
            .gap(px(2.))
            .shadow(vec![
                BoxShadow::new(px(0.), px(6.), shadow)
                    .blur_radius(px(18.))
                    .spread_radius(px(0.)),
            ])
            .children(client_rows);
        let client_popover = Popover::new("calls-client-popover")
            .anchor(Anchor::TopLeft)
            .offset(px(4.))
            .appearance(false)
            .open(state.client_menu_open)
            .on_open_change(cx.listener(|this, open, _, cx| {
                this.calls.client_menu_open = *open;
                cx.notify();
            }))
            .trigger(client_trigger)
            .child(client_menu);

        let detail_project_label = match state.detail_project.as_deref() {
            None => "全部项目".to_string(),
            Some("") => "无关联项目".to_string(),
            Some(id) => self
                .projects
                .iter()
                .find(|project| project.id == id)
                .map(|project| project.name.clone())
                .unwrap_or_else(|| "已删除项目".into()),
        };
        let detail_project_trigger = Button::new("calls-detail-project-filter")
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(p.fill)
                    .foreground(p.ink2)
                    .hover_foreground(p.ink)
                    .hover(p.fill_hover)
                    .active(p.fill_hover),
            )
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(p.line)
            .child(
                h_flex()
                    .gap(px(5.))
                    .items_center()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .child(detail_project_label)
                    .child(icon(IconName::ChevronDown, 14., p.muted)),
            );
        let mut detail_project_rows: Vec<AnyElement> = Vec::new();
        let mut push_detail_project =
            |label: String, value: Option<String>, cx: &mut Context<Self>| {
                let selected = state.detail_project == value;
                let value_for_click = value.clone();
                detail_project_rows.push(
                    h_flex()
                        .id(SharedString::from(format!(
                            "calls-detail-project-item-{label}"
                        )))
                        .w_full()
                        .h(px(30.))
                        .px(px(8.))
                        .items_center()
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|this| this.bg(p.fill))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.calls.detail_project_menu_open = false;
                            if this.calls.detail_project != value_for_click {
                                this.calls.detail_project = value_for_click.clone();
                                this.reload_call_details(cx);
                            }
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.5))
                                .text_color(if selected { p.ink } else { p.ink2 })
                                .child(label),
                        )
                        .child(if selected {
                            icon(IconName::Check, 14., p.muted).into_any_element()
                        } else {
                            div().w(px(14.)).h(px(14.)).into_any_element()
                        })
                        .test_support()
                        .into_any_element(),
                );
            };
        push_detail_project("全部项目".into(), None, cx);
        push_detail_project("无关联项目".into(), Some(String::new()), cx);
        for project in &self.projects {
            push_detail_project(project.name.clone(), Some(project.id.clone()), cx);
        }
        let detail_project_menu = v_flex()
            .id("calls-detail-project-menu")
            .w(px(200.))
            .max_h(px(280.))
            .overflow_y_scroll()
            .rounded(px(8.))
            .border_1()
            .border_color(p.line)
            .bg(p.surface)
            .p(px(4.))
            .gap(px(2.))
            .shadow(vec![
                BoxShadow::new(px(0.), px(6.), shadow).blur_radius(px(18.)),
            ])
            .children(detail_project_rows);
        let detail_project_popover = Popover::new("calls-detail-project-popover")
            .anchor(Anchor::TopLeft)
            .offset(px(4.))
            .appearance(false)
            .open(state.detail_project_menu_open)
            .on_open_change(cx.listener(|this, open, _, cx| {
                this.calls.detail_project_menu_open = *open;
                cx.notify();
            }))
            .trigger(detail_project_trigger)
            .child(detail_project_menu);

        let detail_action_label = state
            .detail_action
            .as_deref()
            .map(action_label)
            .unwrap_or("全部动作")
            .to_string();
        let detail_action_trigger = Button::new("calls-detail-action-filter")
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(p.fill)
                    .foreground(p.ink2)
                    .hover_foreground(p.ink)
                    .hover(p.fill_hover)
                    .active(p.fill_hover),
            )
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(p.line)
            .child(
                h_flex()
                    .gap(px(5.))
                    .items_center()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .child(detail_action_label)
                    .child(icon(IconName::ChevronDown, 14., p.muted)),
            );
        let mut detail_action_rows: Vec<AnyElement> = Vec::new();
        let mut push_detail_action =
            |label: String, value: Option<String>, cx: &mut Context<Self>| {
                let selected = state.detail_action == value;
                let value_for_click = value.clone();
                detail_action_rows.push(
                    h_flex()
                        .id(SharedString::from(format!(
                            "calls-detail-action-item-{label}"
                        )))
                        .w_full()
                        .h(px(30.))
                        .px(px(8.))
                        .items_center()
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|this| this.bg(p.fill))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.calls.detail_action_menu_open = false;
                            if this.calls.detail_action != value_for_click {
                                this.calls.detail_action = value_for_click.clone();
                                this.reload_call_details(cx);
                            }
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.5))
                                .text_color(if selected { p.ink } else { p.ink2 })
                                .child(label),
                        )
                        .child(if selected {
                            icon(IconName::Check, 14., p.muted).into_any_element()
                        } else {
                            div().w(px(14.)).h(px(14.)).into_any_element()
                        })
                        .test_support()
                        .into_any_element(),
                );
            };
        push_detail_action("全部动作".into(), None, cx);
        for action in DETAIL_ACTIONS {
            push_detail_action(action_label(action).into(), Some(action.into()), cx);
        }
        let detail_action_menu = v_flex()
            .id("calls-detail-action-menu")
            .w(px(160.))
            .rounded(px(8.))
            .border_1()
            .border_color(p.line)
            .bg(p.surface)
            .p(px(4.))
            .gap(px(2.))
            .shadow(vec![
                BoxShadow::new(px(0.), px(6.), shadow).blur_radius(px(18.)),
            ])
            .children(detail_action_rows);
        let detail_action_popover = Popover::new("calls-detail-action-popover")
            .anchor(Anchor::TopLeft)
            .offset(px(4.))
            .appearance(false)
            .open(state.detail_action_menu_open)
            .on_open_change(cx.listener(|this, open, _, cx| {
                this.calls.detail_action_menu_open = *open;
                cx.notify();
            }))
            .trigger(detail_action_trigger)
            .child(detail_action_menu);

        let refresh_button = h_flex()
            .id("calls-refresh")
            .h(px(28.))
            .px(px(13.))
            .gap(px(6.))
            .items_center()
            .rounded(px(8.))
            .bg(p.fill)
            .cursor_pointer()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.ink2)
            .hover(|this| this.bg(p.fill_hover).text_color(p.ink))
            .on_click(cx.listener(|this, _, _, cx| {
                this.reload_calls(cx);
                cx.notify();
            }))
            .child(icon(IconName::RefreshCw, 14., p.ink2))
            .child("刷新")
            .test_support();
        let can_clear = state.current().is_some_and(|s| s.totals.total > 0);
        let clear_button = h_flex()
            .id("calls-clear")
            .h(px(28.))
            .px(px(13.))
            .gap(px(6.))
            .items_center()
            .rounded(px(8.))
            .bg(p.fill)
            .when(can_clear, |this| {
                this.cursor_pointer()
                    .text_color(p.ink2)
                    .hover(|this| this.bg(p.fill_hover).text_color(p.ink))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.calls.clear_confirm_open = true;
                        cx.notify();
                    }))
            })
            .when(!can_clear, |this| this.text_color(p.muted).opacity(0.55))
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .child("清理")
            .test_support();

        let toolbar = h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .child(range_tabs)
            .child(
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .when(state.tab == CallsTab::Details, |bar| {
                        bar.child(detail_project_popover)
                            .child(detail_action_popover)
                    })
                    .child(client_popover)
                    .child(refresh_button)
                    .child(clear_button),
            );

        // ── 指标卡 + 分布图 ──
        let stats_section: AnyElement = if let Some(stats) = state.current() {
            let t = &stats.totals;
            let rate = percent(t.ok, t.total);
            let avg = if t.total > 0 {
                t.duration_ms as f64 / t.total as f64
            } else {
                0.0
            };
            let mut success_sub = format!("成功 {}", t.ok);
            if t.failed > 0 {
                success_sub.push_str(&format!(" · 失败 {}", t.failed));
            }
            if t.partial > 0 {
                success_sub.push_str(&format!(" · 部分成功 {}", t.partial));
            }
            let cards = h_flex()
                .w_full()
                .gap(px(10.))
                .child(calls_stat_card(
                    "调用次数",
                    t.total.to_string(),
                    success_sub,
                    false,
                    p,
                ))
                .child(calls_stat_card(
                    "成功率",
                    if t.total > 0 {
                        format!("{rate:.1}%")
                    } else {
                        "—".into()
                    },
                    "失败与部分成功都算未成功".into(),
                    t.total > 0 && rate < 90.0,
                    p,
                ))
                .child(calls_stat_card(
                    "平均耗时",
                    if t.total > 0 {
                        format_duration(avg)
                    } else {
                        "—".into()
                    },
                    "从开始到结束".into(),
                    false,
                    p,
                ))
                .child(calls_stat_card(
                    "活跃凭证",
                    stats.clients.to_string(),
                    "不含桌面端".into(),
                    false,
                    p,
                ));
            let charts = h_flex()
                .w_full()
                .items_start()
                .gap(px(10.))
                .child(
                    TrendChart::new("calls-domain", "按领域", stats.domain_trend.clone(), p)
                        .compact()
                        .empty_title("所选时间范围内没有调用记录"),
                )
                .child(
                    TrendChart::new("calls-action", "按动作", stats.action_trend.clone(), p)
                        .compact()
                        .empty_title("所选时间范围内没有调用记录"),
                );
            v_flex()
                .w_full()
                .gap(px(14.))
                .child(cards)
                .child(charts)
                .into_any_element()
        } else if let Some(Err(error)) = state.cache.get(&state.range) {
            v_flex()
                .w_full()
                .py(px(28.))
                .items_center()
                .text_size(px(13.))
                .text_color(p.danger)
                .child(error.clone())
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .py(px(28.))
                .items_center()
                .text_size(px(12.5))
                .text_color(p.muted)
                .child("正在读取调用统计…")
                .into_any_element()
        };

        let content_body: AnyElement = if state.tab == CallsTab::Overview {
            let table = self.render_calls_project_table(cx);
            v_flex()
                .w_full()
                .gap(px(16.))
                .child(stats_section)
                .child(table)
                .into_any_element()
        } else {
            self.render_calls_details(cx)
        };

        let scroll = v_flex()
            .size_full()
            .h_full()
            .id("calls-scroll")
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .gap(px(16.))
                    .px(px(40.))
                    .pt(px(24.))
                    .pb(px(32.))
                    .child(header)
                    .child(h_flex().w_full().child(tabs))
                    .child(toolbar)
                    .child(content_body),
            );

        let mut root = v_flex().relative().size_full().h_full().child(scroll);

        // 清理确认：自定义遮罩弹窗（gpui-component Dialog 的默认背景取自被我们
        // 置为透明的 Theme.background，会透出底层文字，所以用自绘 modal）。
        if state.clear_confirm_open {
            let mut backdrop = Hsla::from(gpui_kit::rgb(0x000000));
            backdrop.a = if self.dark { 0.45 } else { 0.28 };
            let app = cx.entity();
            let modal = v_flex()
                .w(px(420.))
                .rounded(px(14.))
                .border_1()
                .border_color(p.line)
                .bg(p.surface)
                .p(px(20.))
                .gap(px(14.))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child("清理调用记录"),
                        )
                        .child(
                            div()
                                .id("calls-clear-close")
                                .size(px(26.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.))
                                .cursor_pointer()
                                .hover(|this| this.bg(p.fill))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.calls.clear_confirm_open = false;
                                    cx.notify();
                                }))
                                .child(icon(IconName::X, 16., p.muted))
                                .test_support(),
                        ),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(relative(1.65))
                        .text_color(p.ink2)
                        .child("所有本地存储的调用记录明细将被永久删除；预聚合的统计数据会保留。"),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            Button::new("calls-clear-cancel")
                                .outline()
                                .label("取消")
                                .on_click({
                                    let app = app.clone();
                                    move |_, _, cx| {
                                        app.update(cx, |this, cx| {
                                            this.calls.clear_confirm_open = false;
                                            cx.notify();
                                        });
                                    }
                                }),
                        )
                        .child(
                            Button::new("calls-clear-confirm")
                                .primary()
                                .label("清理")
                                .on_click({
                                    let app = app.clone();
                                    move |_, _, cx| {
                                        if let Some(path) = activity::default_activity_path() {
                                            let _ = activity::clear_operations_at(&path);
                                        }
                                        app.update(cx, |this, cx| {
                                            this.calls.clear_confirm_open = false;
                                            this.reload_calls(cx);
                                            cx.notify();
                                        });
                                    }
                                }),
                        ),
                );

            root = root.child(
                div()
                    .id("calls-clear-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(backdrop)
                    .child(modal),
            );
        }

        if let Some(view) = self.calls.selected_detail.as_ref() {
            root = root.child(
                div()
                    .id("calls-detail-drawer-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_call_detail(cx);
                        cx.notify();
                    })),
            );
            root = root.child(self.render_call_detail_drawer(view, cx));
        }

        root.into_any_element()
    }

    fn render_call_detail_drawer(
        &self,
        view: &CallDetailView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let record = &view.record;
        let project_name = record
            .project_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .and_then(|id| self.projects.iter().find(|project| project.id == id))
            .map(|project| project.name.clone())
            .unwrap_or_else(|| "—".into());
        let mut subtitle = project_name;
        if let Some(client) = record
            .client
            .as_deref()
            .filter(|client| !client.trim().is_empty())
        {
            subtitle.push_str(" · ");
            subtitle.push_str(client);
        }
        subtitle.push_str(" · ");
        subtitle.push_str(&call_detail_date_ms(record.updated_at));

        let mut drawer_shadow = Hsla::from(gpui_kit::rgb(0x000000));
        drawer_shadow.a = 0.08;

        let body: AnyElement = match &view.state {
            CallDetailState::Loading => div()
                .w_full()
                .py(px(28.))
                .px(px(14.))
                .text_center()
                .text_size(px(13.))
                .text_color(p.muted)
                .child("正在读取详情…")
                .into_any_element(),
            CallDetailState::Error(error) => div()
                .w_full()
                .text_size(px(13.))
                .text_color(p.danger)
                .child(error.clone())
                .into_any_element(),
            CallDetailState::Ready(detail) => self.render_call_detail_body(record, detail, cx),
        };

        let close_icon = div()
            .id("calls-detail-drawer-close")
            .size(px(26.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .text_color(p.muted)
            .hover(|item| item.bg(p.fill).text_color(p.ink))
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_call_detail(cx);
                cx.notify();
            }))
            .child(div().text_size(px(18.)).line_height(px(18.)).child("×"))
            .test_support();

        let drawer = v_flex()
            .id("calls-detail-drawer")
            .absolute()
            .top(px(0.))
            .right(px(0.))
            .bottom(px(0.))
            .w(px(CALL_DETAIL_DRAWER_WIDTH))
            .border_l_1()
            .border_color(p.line)
            .bg(p.surface)
            .rounded_tr(px(14.))
            .rounded_br(px(14.))
            .overflow_hidden()
            .shadow(vec![
                BoxShadow::new(px(-12.), px(0.), drawer_shadow).blur_radius(px(32.)),
            ])
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .gap(px(12.))
                    .px(px(20.))
                    .pt(px(18.))
                    .pb(px(14.))
                    .border_b_1()
                    .border_color(p.line)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .child(view.kind_label()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(subtitle),
                            ),
                    )
                    .child(close_icon),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .id("calls-detail-drawer-scroll")
                    .overflow_y_scroll()
                    .w_full()
                    .px(px(22.))
                    .pt(px(20.))
                    .pb(px(24.))
                    .gap(px(14.))
                    .child(body),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_end()
                    .px(px(24.))
                    .py(px(14.))
                    .border_t_1()
                    .border_color(p.line)
                    .child(
                        div()
                            .id("calls-detail-drawer-close-footer")
                            .h(px(34.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .rounded(px(8.))
                            .bg(p.fill)
                            .cursor_pointer()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink2)
                            .hover(|item| item.bg(p.fill_hover).text_color(p.ink))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close_call_detail(cx);
                                cx.notify();
                            }))
                            .child("关闭")
                            .test_support(),
                    ),
            );
        let closing = self.calls.detail_drawer_closing;
        drawer
            .with_animation(
                (
                    "calls-detail-drawer-slide",
                    self.calls.detail_drawer_animation,
                ),
                Animation::new(CALL_DETAIL_DRAWER_ANIMATION).with_easing(drawer_animation_ease),
                move |drawer, delta| {
                    let shift = if closing { delta } else { 1. - delta };
                    drawer.right(px(CALL_DETAIL_DRAWER_WIDTH * shift))
                },
            )
            .into_any_element()
    }

    fn render_call_detail_body(
        &self,
        record: &CallRecord,
        detail: &CallDetail,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let mut fields: Vec<(&'static str, String)> = Vec::new();
        let mut markdowns: Vec<(&'static str, String)> = Vec::new();

        match detail {
            CallDetail::Task { kind, item } => {
                fields.push(("状态", call_task_status(*kind, &item.status)));
                if let Some(priority) = call_task_priority(*kind, item) {
                    fields.push((
                        if *kind == TaskKind::Requirement {
                            "优先级"
                        } else {
                            "严重程度"
                        },
                        priority,
                    ));
                }
                if let Some(value) = item
                    .source
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                {
                    fields.push(("来源", value.to_string()));
                }
                if let Some(value) = item
                    .category
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                {
                    fields.push(("分类", value.to_string()));
                }
                if let Some(tags) = call_detail_tags(&item.tags) {
                    fields.push(("标签", tags));
                }
                fields.push(("更新时间", call_detail_date(Some(&item.update_time))));
                if let Some(description) = item
                    .description
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                {
                    markdowns.push(("描述", description.to_string()));
                }
                if *kind == TaskKind::Requirement {
                    if let Some(acceptance) = item
                        .acceptance
                        .as_deref()
                        .filter(|value| !value.trim().is_empty())
                    {
                        markdowns.push(("验收条件", acceptance.to_string()));
                    }
                } else {
                    for (label, value) in [
                        ("复现步骤", item.repro_steps.as_deref()),
                        ("运行环境", item.environment.as_deref()),
                        ("期望结果", item.expected.as_deref()),
                        ("实际结果", item.actual.as_deref()),
                    ] {
                        if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
                            markdowns.push((label, value.to_string()));
                        }
                    }
                }
            }
            CallDetail::Inspiration(item) => {
                fields.push(("状态", call_inspiration_status(&item.status)));
                fields.push((
                    "时间",
                    call_detail_date(Some(if item.update_time.trim().is_empty() {
                        item.create_time.as_str()
                    } else {
                        item.update_time.as_str()
                    })),
                ));
                if let Some(tags) = call_detail_tags(&item.tags) {
                    fields.push(("标签", tags));
                }
                if !item.content.trim().is_empty() {
                    markdowns.push(("内容", item.content.clone()));
                }
            }
            CallDetail::Version { item, builds } => {
                fields.push(("状态", call_version_status(&item.status)));
                fields.push(("计划发布", call_detail_date(item.planned_at.as_deref())));
                fields.push(("实际发布", call_detail_date(item.release_at.as_deref())));
                fields.push(("发布记录", format!("{builds} 个")));
                if let Some(devices) = call_version_devices(item.device_type.as_deref()) {
                    fields.push(("设备类型", devices));
                }
                if let Some(channel) = item
                    .channel_type
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                {
                    fields.push(("渠道", channel.to_string()));
                }
                if let Some(notes) = item
                    .notes
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                {
                    markdowns.push(("更新内容", notes.to_string()));
                }
            }
            CallDetail::Document {
                path,
                updated_at,
                size,
                content,
                ..
            } => {
                fields.push(("路径", path.clone()));
                fields.push(("更新时间", updated_at.clone()));
                fields.push(("大小", format!("{size} B")));
                markdowns.push((
                    "正文",
                    if content.trim().is_empty() {
                        "（空文档）".into()
                    } else {
                        content.clone()
                    },
                ));
            }
            CallDetail::Project(project) => {
                if !project.category.trim().is_empty() {
                    fields.push(("分类", project.category.clone()));
                }
                let types = project
                    .types
                    .iter()
                    .filter(|value| !value.trim().is_empty())
                    .cloned()
                    .collect::<Vec<_>>();
                if !types.is_empty() {
                    fields.push(("类型", types.join(" · ")));
                }
                if !project.description.trim().is_empty() {
                    markdowns.push(("简介", project.description.clone()));
                }
            }
        }

        let mut body = v_flex().w_full().min_w_0().gap(px(14.));
        if !fields.is_empty() {
            body = body.child(call_detail_field_grid(fields, p));
        }
        for (index, (label, text)) in markdowns.into_iter().enumerate() {
            if text.trim().is_empty() {
                continue;
            }
            body = body.child(call_detail_markdown_field(
                format!("calls-detail-{}-markdown-{index}", record.id),
                label,
                text,
                p,
            ));
        }
        body.into_any_element()
    }

    fn render_calls_details(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let projects: HashMap<_, _> = self
            .projects
            .iter()
            .map(|project| (project.id.as_str(), project))
            .collect();
        let rows = self
            .calls
            .detail_items
            .iter()
            .map(|record| {
                let project = record
                    .project_id
                    .as_deref()
                    .filter(|id| !id.is_empty())
                    .and_then(|id| projects.get(id).copied());
                let project_name = record
                    .project_id
                    .as_deref()
                    .filter(|id| !id.is_empty())
                    .and_then(|id| projects.get(id).map(|project| project.name.clone()))
                    .unwrap_or_else(|| {
                        if record
                            .project_id
                            .as_deref()
                            .is_some_and(|id| !id.is_empty())
                        {
                            "已删除项目".into()
                        } else {
                            "无关联项目".into()
                        }
                    });
                let client = record.client.clone().unwrap_or_else(|| {
                    if record.source == "gui" {
                        "桌面端".into()
                    } else {
                        "未知来源".into()
                    }
                });
                let project_initial = project.map(|project| project.initial()).unwrap_or_default();
                let project_icon = record
                    .project_id
                    .as_deref()
                    .and_then(|id| self.project_icon_paths.get(id).cloned());
                CallRecordRow::new(
                    record.id.clone(),
                    call_time(record.updated_at),
                    phase_label(&record.phase),
                    phase_color(&record.phase, p),
                    client,
                    call_record_action(record),
                )
                .document_path(record.document_path.clone())
                .project(project_name, project_initial, project_icon)
                .openable(can_open_call_record(record))
            })
            .collect::<Vec<_>>();

        let app = cx.entity();
        let on_open: CallRecordOpen = std::rc::Rc::new(move |id, _window, cx| {
            let id = id.to_string();
            app.update(cx, |app, cx| {
                if let Some(record) = app
                    .calls
                    .detail_items
                    .iter()
                    .find(|record| record.id == id)
                    .cloned()
                {
                    app.open_call_detail(record, cx);
                }
            });
        });

        let mut table = CallRecordTable::new(rows, p)
            .id_prefix("calls-detail")
            .on_open(on_open);
        if self.calls.detail_loading && self.calls.detail_items.is_empty() {
            table = table.loading("正在读取调用明细…");
        } else if let Some(error) = self.calls.detail_error.as_ref() {
            table = table.error(error.clone());
        } else if self.calls.detail_items.is_empty() {
            table = table.empty("当前筛选条件下没有调用记录");
        } else if self.calls.detail_items.len() < self.calls.detail_total {
            let loading = self.calls.detail_loading_more;
            table = table.footer(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_center()
                    .gap(px(12.))
                    .py(px(12.))
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .child(format!(
                        "已显示 {} / {}",
                        self.calls.detail_items.len(),
                        self.calls.detail_total
                    ))
                    .child(
                        h_flex()
                            .id("calls-details-load-more")
                            .h(px(26.))
                            .px(px(10.))
                            .items_center()
                            .rounded(px(7.))
                            .when(!loading, |button| {
                                button
                                    .cursor_pointer()
                                    .bg(p.fill)
                                    .hover(|style| style.bg(p.fill_hover).text_color(p.ink))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.load_more_call_details(cx);
                                    }))
                            })
                            .child(if loading {
                                "正在加载…"
                            } else {
                                "加载更多"
                            }),
                    ),
            );
        }
        table.into_any_element()
    }

    fn render_calls_project_table(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let Some(stats) = self.calls.current() else {
            return div().into_any_element();
        };
        let domains = &stats.domains;
        let actions = &stats.actions;
        let projects: HashMap<_, _> = self.projects.iter().map(|p| (p.id.as_str(), p)).collect();
        let name_for = |key: &str| {
            projects
                .get(key)
                .map(|project| project.name.as_str())
                .unwrap_or(if key.is_empty() {
                    "无关联项目"
                } else {
                    "已删除项目"
                })
        };
        let mut rows: Vec<_> = stats.rows.iter().collect();
        let sort_key = &self.calls.sort_key;
        let desc = self.calls.sort_desc;
        let value_of = |row: &CallsProjectRow| -> f64 {
            if let Some(rest) = sort_key.strip_prefix("domain:") {
                return domains
                    .iter()
                    .position(|name| *name == rest)
                    .map(|index| row.domain_counts.get(index).copied().unwrap_or(0) as f64)
                    .unwrap_or(0.0);
            }
            if let Some(rest) = sort_key.strip_prefix("action:") {
                return actions
                    .iter()
                    .position(|name| *name == rest)
                    .map(|index| row.action_counts.get(index).copied().unwrap_or(0) as f64)
                    .unwrap_or(0.0);
            }
            match sort_key.as_str() {
                "total" => row.totals.total as f64,
                "ok" => row.totals.ok as f64,
                "failed" => row.totals.failed as f64,
                "rate" => row.rate,
                "avg" => row.avg,
                _ => row.totals.total as f64,
            }
        };
        // SQLite 返回的原始顺序就是调用次数降序。
        if sort_key == "name" {
            rows.sort_by_cached_key(|row| name_for(&row.key).to_lowercase());
            if desc {
                rows.reverse();
            }
        } else if sort_key != "total" || !desc {
            rows.sort_by(|a, b| {
                let ordering = value_of(a).total_cmp(&value_of(b));
                if desc { ordering.reverse() } else { ordering }
            });
        }

        // 表头：项目 | 领域×4 | 分隔 | 动作×4 | 分隔 | 调用 成功 失败 成功率 平均耗时
        let mut header_cells: Vec<AnyElement> = Vec::new();
        let make_head = |label: String,
                         key: String,
                         width: Option<f32>,
                         align_right: bool,
                         center: bool,
                         cx: &mut Context<Self>|
         -> AnyElement {
            let is_active = self.calls.sort_key == key;
            let key_for_click = key.clone();
            let mut cell = h_flex()
                .id(SharedString::from(format!("calls-sort-{}", key)))
                .items_center()
                .gap(px(4.))
                .cursor_pointer()
                .hover(|this| this.text_color(p.ink))
                .when_some(width, |this, width| this.w(px(width)).flex_none())
                .when(width.is_none(), |this| this.flex_1().min_w_0())
                .when(align_right, |this| this.justify_end())
                .when(center, |this| this.justify_center())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.calls.sort_key == key_for_click {
                        this.calls.sort_desc = !this.calls.sort_desc;
                    } else {
                        this.calls.sort_key = key_for_click.clone();
                        this.calls.sort_desc = true;
                    }
                    cx.notify();
                }))
                .child(label)
                .child(sort_icon(
                    &key,
                    &self.calls.sort_key,
                    self.calls.sort_desc,
                    p,
                ));
            if is_active {
                cell = cell.text_color(p.ink);
            }
            cell.test_support().into_any_element()
        };
        header_cells.push(make_head(
            "项目".into(),
            "name".into(),
            None,
            false,
            false,
            cx,
        ));
        for name in domains {
            header_cells.push(make_head(
                domain_label(name).into(),
                format!("domain:{name}"),
                Some(52.),
                false,
                true,
                cx,
            ));
        }
        header_cells.push(sep_line(p));
        for name in actions {
            header_cells.push(make_head(
                action_label(name).into(),
                format!("action:{name}"),
                Some(52.),
                false,
                true,
                cx,
            ));
        }
        header_cells.push(sep_line(p));
        for (label, key, width) in [
            ("调用", "total", 56.),
            ("成功", "ok", 52.),
            ("失败", "failed", 52.),
            ("成功率", "rate", 62.),
            ("平均耗时", "avg", 70.),
        ] {
            header_cells.push(make_head(
                label.into(),
                key.into(),
                Some(width),
                false,
                true,
                cx,
            ));
        }
        let header = h_flex()
            .id("calls-project-head")
            .w_full()
            .h_full()
            .items_center()
            .gap(px(10.))
            .text_color(p.muted)
            .children(header_cells);

        let row_len = rows.len();
        let mut row_elements = Vec::with_capacity(row_len);
        for (index, row) in rows.into_iter().enumerate() {
            let last = index + 1 == row_len;
            let project_id = row.key.clone();
            let project = projects.get(row.key.as_str());
            let linked = project.is_some();
            let initial = project.map(|p| p.initial()).unwrap_or_else(|| "无".into());
            let icon_path = self
                .project_icon_paths
                .get(&row.key)
                .map(|path| path.as_path());
            let mut cells = Vec::with_capacity(domains.len() + actions.len() + 8);
            cells.push(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(9.))
                    .child(project_table_avatar(&initial, icon_path, p))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink)
                            .child(name_for(&row.key).to_owned()),
                    )
                    .into_any_element(),
            );
            for value in &row.domain_counts {
                cells.push(
                    div()
                        .w(px(52.))
                        .flex_none()
                        .text_center()
                        .when(*value == 0, |this| this.text_color(p.muted).opacity(0.45))
                        .child(if *value == 0 {
                            "—".to_string()
                        } else {
                            value.to_string()
                        })
                        .into_any_element(),
                );
            }
            cells.push(sep_line(p));
            for value in &row.action_counts {
                cells.push(
                    div()
                        .w(px(52.))
                        .flex_none()
                        .text_center()
                        .when(*value == 0, |this| this.text_color(p.muted).opacity(0.45))
                        .child(if *value == 0 {
                            "—".to_string()
                        } else {
                            value.to_string()
                        })
                        .into_any_element(),
                );
            }
            cells.push(sep_line(p));
            cells.push(
                div()
                    .w(px(56.))
                    .flex_none()
                    .text_center()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink)
                    .child(row.totals.total.to_string())
                    .into_any_element(),
            );
            cells.push(
                div()
                    .w(px(52.))
                    .flex_none()
                    .text_center()
                    .child(row.totals.ok.to_string())
                    .into_any_element(),
            );
            cells.push(
                div()
                    .w(px(52.))
                    .flex_none()
                    .text_center()
                    .when(row.totals.failed == 0, |this| {
                        this.text_color(p.muted).opacity(0.45)
                    })
                    .when(row.totals.failed > 0, |this| this.text_color(p.type_bug))
                    .child(if row.totals.failed == 0 {
                        "—".to_string()
                    } else {
                        row.totals.failed.to_string()
                    })
                    .into_any_element(),
            );
            cells.push(
                div()
                    .w(px(62.))
                    .flex_none()
                    .text_center()
                    .when(row.totals.total == 0, |this| {
                        this.text_color(p.muted).opacity(0.45)
                    })
                    .when(row.totals.total > 0 && row.rate < 90.0, |this| {
                        this.text_color(p.type_bug)
                    })
                    .child(if row.totals.total > 0 {
                        format!("{:.1}%", row.rate)
                    } else {
                        "—".into()
                    })
                    .into_any_element(),
            );
            cells.push(
                div()
                    .w(px(70.))
                    .flex_none()
                    .text_center()
                    .when(row.totals.total == 0, |this| {
                        this.text_color(p.muted).opacity(0.45)
                    })
                    .child(if row.totals.total > 0 {
                        format_duration(row.avg)
                    } else {
                        "—".into()
                    })
                    .into_any_element(),
            );

            let row_el = h_flex()
                .id(SharedString::from(format!("calls-project-row-{}", row.key)))
                .w_full()
                .items_center()
                .gap(px(10.))
                .px(px(16.))
                .py(px(9.))
                .min_h(px(48.))
                .text_color(p.ink2)
                .when(last, |this| this.rounded_bl(px(12.)).rounded_br(px(12.)))
                .when(linked, |this| {
                    this.cursor_pointer()
                        .hover(|this| this.bg(p.cockpit_header))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_project(project_id.clone());
                            cx.notify();
                        }))
                })
                .children(cells)
                .test_support();
            row_elements.push(row_el.into_any_element());
        }

        let rows = if row_elements.is_empty() {
            vec![
                div()
                    .w_full()
                    .py(px(28.))
                    .px(px(16.))
                    .text_center()
                    .text_size(px(12.5))
                    .text_color(p.muted)
                    .child("当前筛选条件下没有调用记录")
                    .into_any_element(),
            ]
        } else {
            row_elements
        };
        TableCard::new(header, p).rows(rows).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CallBucket, CallRecord, CallStats, CallTotals, CallsOverview, CallsRange, CallsState,
        NaiveDate, Palette, can_open_call_record,
    };

    fn overview(total: i64) -> CallsOverview {
        CallsOverview::new(
            CallStats {
                totals: CallTotals {
                    total,
                    ..Default::default()
                },
                ..Default::default()
            },
            Palette::light(),
        )
    }

    #[test]
    fn prefetched_results_never_change_the_selected_range() {
        let mut state = CallsState::default();
        let day = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let generation = state.begin_load(day);
        state.range = CallsRange::Today;
        assert_eq!(
            state.receive(generation, CallsRange::Today, Ok(overview(3)), None),
            Some(true)
        );
        assert_eq!(
            state.receive(generation, CallsRange::All, Ok(overview(41)), None),
            Some(false)
        );
        assert_eq!(state.current().unwrap().totals.total, 3);
        state.range = CallsRange::All;
        assert_eq!(state.current().unwrap().totals.total, 41);
        assert!(state.stale(day.succ_opt().unwrap()));
        state.begin_load(day.succ_opt().unwrap());
        assert!(state.current().is_none());
    }

    #[test]
    fn changing_credentials_drops_cache_and_rejects_late_results() {
        let mut state = CallsState::default();
        let day = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let old = state.begin_load(day);
        state.receive(old, CallsRange::SevenDays, Ok(overview(99)), None);
        state.select_client(Some("A".into()));
        assert!(state.current().is_none());
        let new = state.begin_load(day);
        state.receive(
            new,
            CallsRange::SevenDays,
            Ok(overview(7)),
            Some(vec!["A".into()]),
        );
        assert_eq!(
            state.receive(old, CallsRange::SevenDays, Ok(overview(99)), Some(vec![])),
            None
        );
        assert_eq!(state.client.as_deref(), Some("A"));
        assert_eq!(state.current().unwrap().totals.total, 7);
        let refresh = state.begin_load(day);
        state.receive(refresh, CallsRange::Today, Ok(overview(2)), Some(vec![]));
        assert!(state.client.is_none());
        assert!(state.current().is_none());
    }

    #[test]
    fn cached_dimensions_align_with_projects_and_preserve_ties() {
        let bucket = |key: &str, domain: &str, total| CallBucket {
            key: key.into(),
            domain: domain.into(),
            totals: CallTotals {
                total,
                ..Default::default()
            },
            ..Default::default()
        };
        let stats = CallStats {
            by_project: vec![bucket("a", "", 5), bucket("", "", 3)],
            by_project_domain: vec![
                bucket("a", "task", 4),
                bucket("", "project", 3),
                bucket("a", "project", 1),
            ],
            ..Default::default()
        };
        let result = CallsOverview::new(stats, Palette::dark());
        assert_eq!(result.domains, ["project", "task"]);
        assert_eq!(result.rows[0].domain_counts, [1, 4]);
        assert_eq!(result.rows[1].domain_counts, [3, 0]);
    }

    #[test]
    fn detail_actions_are_clickable_only_for_successful_resource_records() {
        let mut record = CallRecord {
            phase: "succeeded".into(),
            action: "read".into(),
            resource_id: Some("task-1".into()),
            ..Default::default()
        };
        assert!(can_open_call_record(&record));
        record.phase = "failed".into();
        assert!(!can_open_call_record(&record));
        record.phase = "succeeded".into();
        record.action = "delete".into();
        assert!(!can_open_call_record(&record));
        record.action = "read".into();
        record.resource_id = None;
        assert!(!can_open_call_record(&record));
        record.subject = "project".into();
        record.project_id = Some("project-1".into());
        assert!(can_open_call_record(&record));
    }

    #[test]
    fn drawer_slide_easing_matches_old_curve_endpoints() {
        let ease = super::drawer_animation_ease;
        assert_eq!(ease(0.), 0.);
        assert!((ease(1.) - 1.).abs() < 1e-5);
        assert!(
            ease(0.5) > 0.5,
            "ease-out curve moves ahead at the midpoint"
        );
        assert!(ease(0.25) < ease(0.75));
    }
}
