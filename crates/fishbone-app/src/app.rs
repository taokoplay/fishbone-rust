//! The FishBone desktop shell: top bar, function rail, project rail and the
//! first project pages ported from the Electron client.

use chrono::{Datelike, Local};
use fishbone_core::vault::{DocEntry, scan_docs, top_level_folder_count};
use fishbone_core::{
    DiscoveryItem, FishboneDb, InspirationItem, MaterialItem, NewProject, Project, ProjectOverview,
    ProjectRepo, TaskAttachment, TaskItem, TaskKind, TrendData, VaultPermission, VersionBuild,
    VersionDraft, VersionItem, normalize_version_input,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariant, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::select::{SearchableVec, Select, SelectState};
use gpui_kit::component::text::{TextView, TextViewState};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::discovery_editor::DiscoveryEditorState;
use crate::old_icons;
use crate::theme::Palette;
use crate::widgets::*;

actions!(fishbone, [OpenGlobalSearch]);

const FISH_FALLBACK: &str = "FishBone";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Module {
    Cockpit,
    ProjectHome,
    Tasks,
    Versions,
    Knowledge,
    Inspirations,
    Collections,
    Discovery,
    Settings,
    GlobalSearch,
}

impl Module {
    fn is_project_workspace(self) -> bool {
        matches!(
            self,
            Module::ProjectHome | Module::Tasks | Module::Versions | Module::Knowledge
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HomeTab {
    Data,
    Inspiration,
    Gantt,
    Code,
    Details,
    Memory,
}

impl HomeTab {
    pub const ALL: [HomeTab; 6] = [
        HomeTab::Data,
        HomeTab::Inspiration,
        HomeTab::Gantt,
        HomeTab::Code,
        HomeTab::Details,
        HomeTab::Memory,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HomeTab::Data => "数据",
            HomeTab::Inspiration => "灵感",
            HomeTab::Gantt => "甘特图",
            HomeTab::Code => "代码",
            HomeTab::Details => "详情",
            HomeTab::Memory => "项目记忆",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            HomeTab::Data => "data",
            HomeTab::Inspiration => "inspiration",
            HomeTab::Gantt => "gantt",
            HomeTab::Code => "code",
            HomeTab::Details => "details",
            HomeTab::Memory => "memory",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CockpitTab {
    Todo,
    Calls,
    Code,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Appearance,
    Storage,
    Categories,
    Mcp,
    VaultPermissions,
    DiscoveryRules,
    Updates,
    About,
}

impl SettingsSection {
    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::General => "通用",
            SettingsSection::Appearance => "外观",
            SettingsSection::Storage => "存储",
            SettingsSection::Categories => "项目分类",
            SettingsSection::Mcp => "MCP 与技能",
            SettingsSection::VaultPermissions => "知识库权限",
            SettingsSection::DiscoveryRules => "发现规则",
            SettingsSection::Updates => "更新",
            SettingsSection::About => "关于",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            SettingsSection::General => "general",
            SettingsSection::Appearance => "appearance",
            SettingsSection::Storage => "storage",
            SettingsSection::Categories => "categories",
            SettingsSection::Mcp => "mcp",
            SettingsSection::VaultPermissions => "vault-permissions",
            SettingsSection::DiscoveryRules => "discovery-rules",
            SettingsSection::Updates => "updates",
            SettingsSection::About => "about",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TaskSort {
    CreatedDesc,
    UpdatedDesc,
    TitleAsc,
}

impl TaskSort {
    pub const ALL: [TaskSort; 3] = [
        TaskSort::CreatedDesc,
        TaskSort::UpdatedDesc,
        TaskSort::TitleAsc,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TaskSort::CreatedDesc => "最新创建",
            TaskSort::UpdatedDesc => "最近更新",
            TaskSort::TitleAsc => "标题 A→Z",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            TaskSort::CreatedDesc => "created",
            TaskSort::UpdatedDesc => "updated",
            TaskSort::TitleAsc => "title",
        }
    }
}

#[derive(Clone, Default)]
pub struct TaskFilters {
    pub status: Option<String>,
    pub category: Option<String>,
    pub tag: Option<String>,
    pub version: Option<String>,
    pub related_inspiration: bool,
}

impl TaskFilters {
    pub fn is_empty(&self) -> bool {
        self.status.is_none()
            && self.category.is_none()
            && self.tag.is_none()
            && self.version.is_none()
            && !self.related_inspiration
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GanttRange {
    Month,
    Quarter,
    Year,
}

impl GanttRange {
    pub fn label(self) -> &'static str {
        match self {
            GanttRange::Month => "月",
            GanttRange::Quarter => "季",
            GanttRange::Year => "年",
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct RepoStats {
    path: String,
    branch: String,
    last_commit: String,
    total_commits: usize,
    commits_90: usize,
    additions: i64,
    deletions: i64,
    daily: Vec<(String, usize)>,
    error: Option<String>,
}

fn load_repo_stats(repo: &ProjectRepo) -> RepoStats {
    let mut stats = RepoStats {
        path: repo.path.clone(),
        ..Default::default()
    };
    if repo.kind != "git" {
        stats.error = Some("非 Git 仓库（仅绑定目录）".into());
        return stats;
    }
    let git = |args: &[&str]| -> Result<String, String> {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(&repo.path)
            .args(args)
            .output()
            .map_err(|error| format!("无法运行 git：{error}"))?;
        if !output.status.success() {
            let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if message.is_empty() {
                "git 命令失败".into()
            } else {
                message
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    };

    stats.branch = git(&["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|value| value.trim().to_string())
        .unwrap_or_else(|error| {
            stats.error = Some(error);
            "—".into()
        });
    stats.last_commit = git(&["log", "-1", "--format=%cI"])
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    stats.total_commits = git(&["rev-list", "--count", "HEAD"])
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0);

    if let Ok(log) = git(&[
        "log",
        "--since=90 days ago",
        "--date=short",
        "--pretty=format:@@%ad",
        "--numstat",
    ]) {
        let mut daily: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for line in log.lines() {
            if let Some(date) = line.strip_prefix("@@") {
                stats.commits_90 += 1;
                *daily.entry(date.trim().to_string()).or_default() += 1;
            } else if !line.trim().is_empty() {
                let mut parts = line.split_whitespace();
                let additions = parts
                    .next()
                    .and_then(|value| value.parse::<i64>().ok())
                    .unwrap_or(0);
                let deletions = parts
                    .next()
                    .and_then(|value| value.parse::<i64>().ok())
                    .unwrap_or(0);
                stats.additions += additions;
                stats.deletions += deletions;
            }
        }
        stats.daily = daily.into_iter().collect();
    }
    stats
}

fn project_trend_caption(key: &str) -> &'static str {
    if key.starts_with("w-") {
        return "当周合计";
    }
    // fishbone_core::stats::day_key 与旧版 JS 一样使用零基月份。
    let date = || {
        let mut parts = key.split('-');
        let year = parts.next()?.parse().ok()?;
        let month = parts.next()?.parse::<u32>().ok()?.checked_add(1)?;
        let day = parts.next()?.parse().ok()?;
        chrono::NaiveDate::from_ymd_opt(year, month, day)
    };
    date().map(weekday_label).unwrap_or("")
}

pub struct FishboneApp {
    pub(crate) db: Option<FishboneDb>,
    pub(crate) db_error: Option<String>,
    pub(crate) projects: Vec<Project>,
    pub(crate) project_icon_paths: std::collections::HashMap<String, std::path::PathBuf>,
    pub(crate) categories: Vec<String>,
    pub(crate) active_project_id: Option<String>,
    pub(crate) module: Module,
    pub(crate) cockpit_tab: CockpitTab,
    pub(crate) cockpit_hidden_projects: std::collections::HashSet<String>,
    pub(crate) calls: crate::calls_page::CallsState,
    pub(crate) settings_section: SettingsSection,
    pub(crate) home_tab: HomeTab,
    pub(crate) gantt_range: GanttRange,
    pub(crate) task_tab: TaskKind,
    pub(crate) trend_range: u32,
    pub(crate) overview: ProjectOverview,
    pub(crate) trend: TrendData,
    pub(crate) requirements: Vec<TaskItem>,
    pub(crate) bugs: Vec<TaskItem>,
    pub(crate) versions: Vec<VersionItem>,
    pub(crate) all_versions: Vec<VersionItem>,
    pub(crate) version_builds: Vec<VersionBuild>,
    pub(crate) repo_stats: Vec<RepoStats>,
    pub(crate) version_status_filter: Option<String>,
    pub(crate) inspirations: Vec<InspirationItem>,
    pub(crate) global_inspirations: Vec<InspirationItem>,
    pub(crate) cockpit_requirements: Vec<TaskItem>,
    pub(crate) cockpit_bugs: Vec<TaskItem>,
    pub(crate) discovery_items: Vec<DiscoveryItem>,
    pub(crate) discovery_editor: Option<DiscoveryEditorState>,
    pub(crate) materials: Vec<MaterialItem>,
    pub(crate) material_kind_filter: Option<String>,
    pub(crate) material_page: usize,
    pub(crate) inspiration_status_filter: Option<String>,
    pub(crate) docs: Vec<DocEntry>,
    pub(crate) doc_folder_count: usize,
    pub(crate) selected_doc: Option<String>,
    pub(crate) doc_content: Option<String>,
    pub(crate) doc_editing: bool,
    pub(crate) doc_editor: Option<Entity<TextareaState>>,
    pub(crate) collapsed_doc_folders: std::collections::HashSet<String>,
    pub(crate) doc_backlinks: Vec<(String, String)>,
    pub(crate) doc_view: Option<Entity<TextViewState>>,
    pub(crate) doc_headings: Vec<(String, usize, usize)>,
    pub(crate) memory_editing: bool,
    pub(crate) memory_editor: Option<Entity<TextareaState>>,
    pub(crate) dark: bool,
    pub(crate) sidebar_collapsed: bool,
    pub(crate) task_sort: TaskSort,
    pub(crate) task_filters: TaskFilters,
    pub(crate) task_search: Entity<InputState>,
    pub(crate) global_search: Entity<InputState>,
    pub(crate) global_search_all: bool,
    pub(crate) new_category_input: Entity<InputState>,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) _subscriptions: Vec<Subscription>,
}

impl FishboneApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let task_search =
            cx.new(|cx| InputState::new(window, cx).placeholder("搜索标题 / 描述 / 标签"));
        let subscription = cx.subscribe_in(
            &task_search,
            window,
            |_this, _state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        let global_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder("搜索需求、BUG、版本、灵感、知识库文档…")
        });
        let new_category_input = cx.new(|cx| InputState::new(window, cx).placeholder("新分类名称"));
        let global_subscription = cx.subscribe_in(
            &global_search,
            window,
            |_this, _state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        let focus_handle = cx.focus_handle();
        // 预览启动开关（不影响正常启动）：直接进深色首页，方便看玻璃效果。
        let preview_dark = std::env::var("FISHBONE_START_DARK")
            .map(|value| matches!(value.as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);
        let preview_cockpit = std::env::var("FISHBONE_START_COCKPIT")
            .map(|value| matches!(value.as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);
        let preview_calls = std::env::var("FISHBONE_START_CALLS")
            .map(|value| matches!(value.as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);
        let mut app = Self {
            db: None,
            db_error: None,
            projects: Vec::new(),
            project_icon_paths: std::collections::HashMap::new(),
            categories: Vec::new(),
            active_project_id: None,
            module: if preview_cockpit {
                Module::Cockpit
            } else {
                Module::ProjectHome
            },
            cockpit_tab: if preview_calls {
                CockpitTab::Calls
            } else {
                CockpitTab::Todo
            },
            cockpit_hidden_projects: std::collections::HashSet::new(),
            calls: crate::calls_page::CallsState::default(),
            settings_section: SettingsSection::General,
            home_tab: HomeTab::Data,
            gantt_range: GanttRange::Month,
            task_tab: TaskKind::Requirement,
            trend_range: 14,
            overview: ProjectOverview::default(),
            trend: TrendData::default(),
            requirements: Vec::new(),
            bugs: Vec::new(),
            versions: Vec::new(),
            all_versions: Vec::new(),
            version_builds: Vec::new(),
            repo_stats: Vec::new(),
            version_status_filter: None,
            inspirations: Vec::new(),
            global_inspirations: Vec::new(),
            cockpit_requirements: Vec::new(),
            cockpit_bugs: Vec::new(),
            discovery_items: Vec::new(),
            discovery_editor: None,
            materials: Vec::new(),
            material_kind_filter: None,
            material_page: 0,
            inspiration_status_filter: None,
            docs: Vec::new(),
            doc_folder_count: 0,
            selected_doc: None,
            doc_content: None,
            doc_editing: false,
            doc_editor: None,
            collapsed_doc_folders: std::collections::HashSet::new(),
            doc_backlinks: Vec::new(),
            doc_view: None,
            doc_headings: Vec::new(),
            memory_editing: false,
            memory_editor: None,
            dark: preview_dark,
            sidebar_collapsed: false,
            task_sort: TaskSort::CreatedDesc,
            task_filters: TaskFilters::default(),
            task_search,
            global_search,
            global_search_all: false,
            new_category_input,
            focus_handle,
            _subscriptions: vec![subscription, global_subscription],
        };
        app.open_database();
        if preview_cockpit && preview_calls {
            app.reload_calls(cx);
        }
        app.focus_handle.focus(window, cx);
        sync_native_appearance(app.dark, window, cx);
        app
    }

    fn open_database(&mut self) {
        let Some(path) = FishboneDb::default_database_path() else {
            self.db_error = Some("找不到 FishBone 数据库位置".into());
            return;
        };
        match FishboneDb::open(&path) {
            Ok(db) => {
                self.projects = db.projects().unwrap_or_default();
                self.project_icon_paths = materialize_project_icons(&self.projects);
                self.categories = db.categories().unwrap_or_default();
                self.active_project_id = self
                    .projects
                    .iter()
                    .find(|p| p.name == FISH_FALLBACK)
                    .or_else(|| self.projects.first())
                    .map(|p| p.id.clone());
                self.db = Some(db);
                self.reload_project();
                self.global_inspirations = self
                    .db
                    .as_ref()
                    .map(|db| db.all_inspirations().unwrap_or_default())
                    .unwrap_or_default();
                self.discovery_items = self
                    .db
                    .as_ref()
                    .map(|db| db.discovery_items().unwrap_or_default())
                    .unwrap_or_default();
                self.materials = self
                    .db
                    .as_ref()
                    .map(|db| db.all_materials().unwrap_or_default())
                    .unwrap_or_default();
                // `cx.notify` isn't available in the constructor; callers
                // render right after construction anyway.
            }
            Err(error) => {
                self.db_error = Some(format!("打开 {} 失败：{error}", path.display()));
            }
        }
    }

    pub fn active_project(&self) -> Option<&Project> {
        let id = self.active_project_id.as_deref()?;
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn palette(&self) -> Palette {
        if self.dark {
            Palette::dark()
        } else {
            Palette::light()
        }
    }

    /// Reload every cached collection for the active project.
    fn reload_project(&mut self) {
        let Some(db) = self.db.as_ref() else { return };
        let Some(project_id) = self.active_project_id.clone() else {
            return;
        };
        self.overview = db.overview(&project_id).unwrap_or_default();
        self.trend = db
            .trend(&project_id, self.trend_range, Local::now())
            .unwrap_or_default();
        self.requirements = db.requirements(&project_id).unwrap_or_default();
        self.bugs = db.bugs(&project_id).unwrap_or_default();
        self.cockpit_requirements = db.all_requirements().unwrap_or_default();
        self.cockpit_bugs = db.all_bugs().unwrap_or_default();
        self.versions = db.versions(&project_id).unwrap_or_default();
        self.all_versions = db.all_versions().unwrap_or_default();
        self.version_builds = db.version_builds(&project_id).unwrap_or_default();
        self.repo_stats = db
            .project_repos(&project_id)
            .unwrap_or_default()
            .iter()
            .map(load_repo_stats)
            .collect();
        self.inspirations = db.inspirations(&project_id).unwrap_or_default();

        let vault_root = self
            .active_project()
            .and_then(|p| p.vault_root.clone())
            .filter(|root| !root.trim().is_empty());
        if let Some(root) = vault_root {
            let root = std::path::PathBuf::from(root);
            self.docs = scan_docs(&root);
            self.doc_folder_count = top_level_folder_count(&root);
        } else {
            self.docs.clear();
            self.doc_folder_count = 0;
        }
        if let Some(selected) = self.selected_doc.clone() {
            if !self.docs.iter().any(|doc| doc.rel_path == selected) {
                self.selected_doc = None;
                self.doc_content = None;
                self.doc_editing = false;
                self.doc_editor = None;
                self.doc_backlinks.clear();
                self.doc_view = None;
                self.doc_headings.clear();
            }
        }
    }

    /// Read one Markdown document from the bound Obsidian vault into memory.
    fn open_document(&mut self, rel_path: String, cx: &mut Context<Self>) {
        let Some(root) = self
            .active_project()
            .and_then(|project| project.vault_root.clone())
        else {
            return;
        };
        if root.trim().is_empty() {
            return;
        }
        let path = std::path::Path::new(&root).join(&rel_path);
        match std::fs::read_to_string(&path) {
            Ok(content) => {
                if let Some((folder, _)) = rel_path.rsplit_once('/') {
                    self.collapsed_doc_folders.remove(folder);
                }
                self.doc_backlinks = self.compute_backlinks(&root, &rel_path);
                let rendered = wikilink_to_markdown(&content);
                self.doc_headings = extract_headings(&rendered);
                self.doc_view = Some(cx.new(|cx| {
                    TextViewState::markdown(&rendered, cx)
                        .scrollable(true)
                        .selectable(true)
                }));
                self.selected_doc = Some(rel_path);
                self.doc_content = Some(content);
                self.doc_editing = false;
                self.doc_editor = None;
            }
            Err(error) => {
                eprintln!("读取文档失败 {}: {error}", path.display());
            }
        }
    }

    /// Documents that contain a `[[...]]` link pointing at `selected_rel`.
    fn compute_backlinks(&self, root: &str, selected_rel: &str) -> Vec<(String, String)> {
        let Some(selected) = self.docs.iter().find(|doc| doc.rel_path == selected_rel) else {
            return Vec::new();
        };
        let rel_no_ext = selected.rel_path.trim_end_matches(".md");
        let file_stem = rel_no_ext.rsplit('/').next().unwrap_or(rel_no_ext);
        let mut backlinks = Vec::new();
        for doc in &self.docs {
            if doc.rel_path == selected_rel {
                continue;
            }
            let path = std::path::Path::new(root).join(&doc.rel_path);
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            let linked = wiki_link_targets(&content).into_iter().any(|target| {
                let target = target.trim().trim_end_matches(".md");
                target == selected.title
                    || target == rel_no_ext
                    || target == file_stem
                    || target.ends_with(&format!("/{}", selected.title))
                    || target.ends_with(&format!("/{}", file_stem))
            });
            if linked {
                backlinks.push((doc.rel_path.clone(), doc.title.clone()));
            }
        }
        backlinks
    }

    /// Resolve a `[[wiki link]]` target against the current vault document list.
    fn open_wikilink(&mut self, target: &str, cx: &mut Context<Self>) {
        let target = target.trim().trim_end_matches(".md").trim();
        if target.is_empty() {
            return;
        }
        let found = self.docs.iter().find(|doc| {
            let rel_no_ext = doc.rel_path.trim_end_matches(".md");
            doc.title == target
                || rel_no_ext == target
                || rel_no_ext.ends_with(&format!("/{target}"))
                || doc.rel_path == target
                || doc.rel_path.ends_with(&format!("/{target}.md"))
        });
        if let Some(doc) = found {
            let rel = doc.rel_path.clone();
            self.open_document(rel, cx);
        } else {
            eprintln!("找不到双链目标文档：{target}");
        }
    }

    /// Enter edit mode for the currently previewed Markdown document.
    fn begin_document_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.doc_editing {
            return;
        }
        let Some(content) = self.doc_content.clone() else {
            return;
        };
        let editor = cx.new(|cx| TextareaState::new(window, cx).default_value(content));
        self.doc_editor = Some(editor);
        self.doc_editing = true;
    }

    fn cancel_document_edit(&mut self) {
        self.doc_editing = false;
        self.doc_editor = None;
    }

    /// Write the Textarea contents back to the currently open vault file and
    /// refresh the document list (size / modified time).
    fn save_document_edit(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.doc_editor.as_ref() else {
            return;
        };
        let new_content = editor.read(cx).value().to_string();
        let Some(rel_path) = self.selected_doc.clone() else {
            return;
        };
        let Some(root) = self
            .active_project()
            .and_then(|project| project.vault_root.clone())
        else {
            return;
        };
        let path = std::path::Path::new(&root).join(&rel_path);
        match std::fs::write(&path, new_content.as_bytes()) {
            Ok(()) => {
                self.doc_content = Some(new_content);
                self.doc_editing = false;
                self.doc_editor = None;
                self.docs = scan_docs(std::path::Path::new(&root));
                self.doc_backlinks = self.compute_backlinks(&root, &rel_path);
                if let Some(content) = self.doc_content.clone() {
                    let rendered = wikilink_to_markdown(&content);
                    self.doc_headings = extract_headings(&rendered);
                    self.doc_view = Some(cx.new(|cx| {
                        TextViewState::markdown(&rendered, cx)
                            .scrollable(true)
                            .selectable(true)
                    }));
                }
            }
            Err(error) => {
                eprintln!("保存文档失败 {}: {error}", path.display());
            }
        }
    }

    pub(crate) fn select_project(&mut self, id: String) {
        self.active_project_id = Some(id);
        self.module = Module::ProjectHome;
        self.home_tab = HomeTab::Data;
        self.task_filters = TaskFilters::default();
        self.version_status_filter = None;
        self.selected_doc = None;
        self.doc_content = None;
        self.doc_editing = false;
        self.doc_editor = None;
        self.collapsed_doc_folders.clear();
        self.doc_backlinks.clear();
        self.doc_view = None;
        self.doc_headings.clear();
        self.memory_editing = false;
        self.memory_editor = None;
        self.reload_project();
    }

    fn set_trend_range(&mut self, range: u32) {
        self.trend_range = range;
        if let Some(db) = self.db.as_ref() {
            if let Some(project_id) = self.active_project_id.as_deref() {
                self.trend = db
                    .trend(project_id, range, Local::now())
                    .unwrap_or_default();
            }
        }
    }

    fn module_title(&self) -> String {
        match self.module {
            Module::Cockpit => "首页".into(),
            Module::Inspirations => "灵感".into(),
            Module::Collections => "收藏".into(),
            Module::Discovery => "发现".into(),
            Module::Settings => "设置".into(),
            Module::GlobalSearch => "全局搜索".into(),
            Module::ProjectHome | Module::Tasks | Module::Versions | Module::Knowledge => self
                .active_project()
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "FishBone".into()),
        }
    }

    // ───────────────────────────── Frame ─────────────────────────────

    fn render_topbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let title = self.module_title();
        let is_project = self.module.is_project_workspace();

        // Topbar left divider should line up with the secondary-menu/content
        // divider below: x = FUNCTION_RAIL_WIDTH + secondary rail width.
        // TitleBar adds a built-in left padding (80 on macOS / 12 elsewhere)
        // before our row, so compute the extra spacer after the 28px toggle.
        let second_rail_width = if is_project && !self.sidebar_collapsed {
            PROJECT_RAIL_WIDTH
        } else if self.module == Module::Cockpit {
            COCKPIT_RAIL_WIDTH
        } else {
            0.0
        };
        let titlebar_pad = if cfg!(target_os = "macos") {
            80.0
        } else {
            12.0
        };
        let divider_now = titlebar_pad + FUNCTION_RAIL_WIDTH + 28.0;
        let divider_target = if second_rail_width > 0.0 {
            FUNCTION_RAIL_WIDTH + second_rail_width
        } else {
            divider_now
        };
        let extra_before_divider = (divider_target - divider_now).max(0.0);

        let mut top = h_flex()
            .w_full()
            .h(px(TOPBAR_HEIGHT))
            .child(div().w(px(FUNCTION_RAIL_WIDTH)).flex_none())
            .child(
                div()
                    .id("toggle-sidebar")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(|this| this.bg(p.rail_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sidebar_collapsed = !this.sidebar_collapsed;
                        cx.notify();
                    }))
                    .child(icon(IconName::PanelLeft, 17., p.rail_icon)),
            )
            .child(div().w(px(extra_before_divider)).flex_none())
            .child(v_separator(p.line))
            .child(
                div()
                    .ml(px(12.))
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.ink)
                    .child(title),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("toggle-theme")
                    .mr(px(10.))
                    .px(px(6.))
                    .h(px(26.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .cursor_pointer()
                    .hover(|this| this.bg(p.rail_hover))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.dark = !this.dark;
                        sync_native_appearance(this.dark, window, cx);
                        cx.notify();
                    }))
                    .child(icon(
                        if self.dark {
                            IconName::Sun
                        } else {
                            IconName::Moon
                        },
                        15.,
                        p.muted,
                    )),
            );
        if self.module == Module::Cockpit
            && self.cockpit_tab == CockpitTab::Calls
            && let Some(tab) = self.render_call_detail_topbar_tab(cx)
        {
            top = top.relative().child(tab);
        }

        let topbar_bg = if vibrancy_enabled() {
            transparent(p)
        } else {
            p.app_bg
        };
        // TitleBar 内置 border_b_1；老端顶栏没有黑色横线，这里用透明色盖掉。
        TitleBar::new()
            .h(px(TOPBAR_HEIGHT))
            .bg(topbar_bg)
            .border_color(transparent(p))
            .child(top)
            .into_any_element()
    }

    fn render_call_detail_topbar_tab(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.calls.selected_detail.as_ref()?;
        let p = self.palette();
        let kind = view.kind_label();
        let title = view.title();
        let kind_color = if kind == "BUG" {
            p.type_bug
        } else {
            p.type_req
        };
        let mut shadow = Hsla::from(gpui_kit::rgb(0x000000));
        shadow.a = 0.08;
        let close = div()
            .id("calls-detail-topbar-close")
            .size(px(18.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .cursor_pointer()
            .text_color(p.muted)
            .hover(|this| this.bg(p.fill).text_color(p.ink))
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_call_detail(cx);
                cx.notify();
            }))
            .child(icon(IconName::X, 12., p.muted))
            .test_support();
        let chip = h_flex()
            .h(px(26.))
            .min_w_0()
            .max_w(px(494.))
            .px(px(10.))
            .gap(px(8.))
            .items_center()
            .rounded(px(8.))
            .bg(p.surface)
            .text_size(px(12.5))
            .text_color(p.ink2)
            .shadow(vec![
                BoxShadow::new(px(0.), px(2.), shadow).blur_radius(px(6.)),
            ])
            .child(
                div()
                    .flex_none()
                    .px(px(6.))
                    .py(px(1.))
                    .rounded(px(5.))
                    .bg(kind_color.opacity(0.14))
                    .text_color(kind_color)
                    .text_size(px(10.5))
                    .line_height(px(16.))
                    .child(kind.to_string()),
            )
            .child(div().min_w_0().truncate().child(title))
            .child(close);
        Some(
            h_flex()
                .absolute()
                .right(px(5.))
                .top(px(0.))
                .h_full()
                .w(px(520.))
                .items_center()
                .gap(px(10.))
                .child(div().w(px(1.)).h(px(20.)).flex_none().bg(p.divider))
                .child(chip)
                .into_any_element(),
        )
    }

    fn enter_cockpit(&mut self, cx: &mut Context<Self>) {
        self.module = Module::Cockpit;
        if self.cockpit_tab == CockpitTab::Calls && self.calls.stale(Local::now().date_naive()) {
            self.reload_calls(cx);
        }
        cx.notify();
    }

    fn render_function_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let is_project = self.module.is_project_workspace();
        let idle_gray = p.rail_idle_icon;
        let active_color = p.rail_icon_active;
        let cockpit_active = self.module == Module::Cockpit;
        let inspirations_active = self.module == Module::Inspirations;
        let collections_active = self.module == Module::Collections;
        let discovery_active = self.module == Module::Discovery;
        let settings_active = self.module == Module::Settings;

        let mut rail = v_flex()
            .w(px(FUNCTION_RAIL_WIDTH))
            .flex_none()
            .h_full()
            .items_center()
            .pt(px(10.))
            .pb(px(12.))
            .when(!vibrancy_enabled(), |this| this.bg(p.app_bg));

        // Old fishbone-small.svg logo (white rounded square + black fish), 30px.
        rail = rail.child(
            div()
                .id("fn-logo")
                .flex()
                .items_center()
                .justify_center()
                .size(px(40.))
                .mb(px(14.))
                .cursor_pointer()
                .hover(|this| this.bg(p.rail_hover))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.enter_cockpit(cx);
                }))
                .child(old_svg(old_icons::LOGO, 30., 30., p.ink)),
        );

        let mut group = v_flex().items_center().gap(px(6.));
        group = group
            .child(
                old_fn_button(
                    "fn-cockpit",
                    if cockpit_active {
                        old_icons::COCKPIT_ACTIVE
                    } else {
                        old_icons::COCKPIT_IDLE
                    },
                    37.5,
                    37.5,
                    37.5,
                    if cockpit_active {
                        active_color
                    } else {
                        idle_gray
                    },
                    cockpit_active,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.enter_cockpit(cx);
                }))
                .test_support(),
            )
            .child(
                old_fn_button(
                    "fn-projects",
                    if is_project {
                        old_icons::PROJECT_ACTIVE
                    } else {
                        old_icons::PROJECT_IDLE
                    },
                    37.5,
                    17.5,
                    16.93,
                    if is_project { active_color } else { idle_gray },
                    is_project,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.module = Module::ProjectHome;
                    cx.notify();
                }))
                .test_support(),
            )
            .child(
                old_fn_button(
                    "fn-inspirations",
                    if inspirations_active {
                        old_icons::INSPIRATION_ACTIVE
                    } else {
                        old_icons::INSPIRATION_IDLE
                    },
                    37.5,
                    13.17,
                    18.,
                    if inspirations_active {
                        active_color
                    } else {
                        idle_gray
                    },
                    inspirations_active,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.module = Module::Inspirations;
                    cx.notify();
                }))
                .test_support(),
            )
            .child(
                old_fn_button(
                    "fn-collections",
                    if collections_active {
                        old_icons::COLLECTIONS_ACTIVE
                    } else {
                        old_icons::COLLECTIONS_IDLE
                    },
                    40.,
                    18.,
                    17.24,
                    if collections_active {
                        active_color
                    } else {
                        p.rail_icon
                    },
                    collections_active,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.module = Module::Collections;
                    cx.notify();
                }))
                .test_support(),
            )
            .child(
                old_fn_button(
                    "fn-discovery",
                    if discovery_active {
                        old_icons::DISCOVERY_ACTIVE
                    } else {
                        old_icons::DISCOVERY_IDLE
                    },
                    40.,
                    21.,
                    21.,
                    if discovery_active {
                        active_color
                    } else {
                        p.rail_icon
                    },
                    discovery_active,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.module = Module::Discovery;
                    cx.notify();
                }))
                .test_support(),
            );
        rail = rail.child(group);

        rail.child(div().flex_1())
            .child(
                old_fn_button(
                    "fn-settings",
                    if settings_active {
                        old_icons::SETTINGS_ACTIVE
                    } else {
                        old_icons::SETTINGS_IDLE
                    },
                    37.5,
                    18.64,
                    18.,
                    if settings_active {
                        active_color
                    } else {
                        idle_gray
                    },
                    settings_active,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.module = Module::Settings;
                    cx.notify();
                }))
                .test_support(),
            )
            .into_any_element()
    }

    // ─────────────────────────── Project rail ───────────────────────────

    fn render_project_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let active_id = self.active_project_id.clone();

        let mut rail = v_flex()
            .w(px(PROJECT_RAIL_WIDTH))
            .flex_none()
            .h_full()
            // 二级栏：旧端 project-rail 的玻璃底色，比之前不透明的 app_bg 稍淡。
            .bg(secondary_rail_background(p))
            // 同 work-area 容器：左列自己圆左上/左下角。
            .rounded_tl(px(14.))
            .rounded_bl(px(14.))
            .pt(px(16.))
            .pb(px(10.));

        // New project + search actions.
        rail = rail.child(
            h_flex()
                .px(px(14.))
                .gap(px(8.))
                .w_full()
                .child(
                    h_flex()
                        .id("new-project")
                        .flex_1()
                        .h(px(32.))
                        .px(px(9.))
                        .gap(px(8.))
                        .rounded(px(8.))
                        .bg(p.fill)
                        .cursor_pointer()
                        .hover(|this| this.bg(p.fill_hover))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_project_editor(window, cx, None);
                        }))
                        .child(icon(IconName::Plus, 16., p.rail_icon))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .child("新建项目"),
                        )
                        .child(div().flex_1())
                        .child(div().text_size(px(11.5)).text_color(p.muted).child("⌘N")),
                )
                .child(
                    div()
                        .id("project-search")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(32.))
                        .rounded(px(8.))
                        .bg(p.fill)
                        .cursor_pointer()
                        .hover(|this| this.bg(p.fill_hover))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.module = Module::GlobalSearch;
                            this.global_search
                                .update(cx, |state, cx| state.focus(window, cx));
                            cx.notify();
                        }))
                        .child(icon(IconName::Search, 16., p.rail_icon))
                        .test_support(),
                ),
        );

        rail = rail.child(
            div()
                .px(px(18.))
                .pt(px(18.))
                .pb(px(8.))
                .child(section_label("项目", p.muted)),
        );

        let mut list = v_flex().w_full().gap(px(2.));

        for project in &self.projects {
            let is_active = active_id.as_deref() == Some(project.id.as_str());
            let row_id = SharedString::from(format!("project-{}", project.id));
            let category = project.category.trim();
            let expanded = is_active && self.module.is_project_workspace();

            list = list.child(
                h_flex()
                    .id(row_id)
                    .mx(px(8.))
                    .h(px(40.))
                    .px(px(8.))
                    .gap(px(10.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(is_active, |this| this.bg(p.fill))
                    .when(!is_active, |this| this.hover(|s| s.bg(p.rail_hover)))
                    .on_click(cx.listener({
                        let id = project.id.clone();
                        move |this, _, _, cx| {
                            this.select_project(id.clone());
                            cx.notify();
                        }
                    }))
                    .child(project_avatar(
                        &project.initial(),
                        self.project_icon_paths
                            .get(&project.id)
                            .map(|path| path.as_path()),
                        26.,
                        p,
                    ))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(1.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(if is_active {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(p.ink)
                                    .truncate()
                                    .child(project.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(
                                        if category.is_empty() {
                                            "未分类"
                                        } else {
                                            category
                                        }
                                        .to_string(),
                                    ),
                            ),
                    )
                    .child(icon(
                        if expanded {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        },
                        14.,
                        p.muted,
                    ))
                    .test_support(),
            );

            if expanded {
                list = list.child(
                    v_flex()
                        .w_full()
                        .gap(px(1.))
                        .pb(px(6.))
                        .child(self.project_subnav(Module::ProjectHome, "项目概况", "home", cx))
                        .child(self.project_subnav(Module::Knowledge, "知识库", "knowledge", cx))
                        .child(self.project_subnav(Module::Tasks, "任务清单", "tasks", cx))
                        .child(self.project_subnav(Module::Versions, "版本迭代", "versions", cx)),
                );
            }
        }

        rail = rail.child(
            div()
                .id("project-list-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .child(list),
        );

        rail = rail.child(
            div().px(px(14.)).pt(px(8.)).w_full().child(
                div()
                    .id("all-projects")
                    .h(px(32.))
                    .w_full()
                    .px(px(9.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(8.))
                    .text_size(px(12.5))
                    .text_color(p.ink2)
                    .cursor_pointer()
                    .hover(|this| this.bg(p.rail_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.enter_cockpit(cx);
                    }))
                    .child(icon(IconName::ChevronsUpDown, 15., p.muted))
                    .child("全部项目"),
            ),
        );

        rail.into_any_element()
    }

    fn project_subnav(
        &self,
        target: Module,
        label: &'static str,
        slug: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let active = self.module == target;
        h_flex()
            .id(SharedString::from(format!("subnav-{slug}")))
            .mx(px(8.))
            .h(px(30.))
            .pl(px(44.))
            .pr(px(8.))
            .rounded(px(7.))
            .cursor_pointer()
            .when(active, |this| this.bg(p.rail_active))
            .when(!active, |this| this.hover(|s| s.bg(p.rail_hover)))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active { p.ink } else { p.ink2 })
                    .child(label),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.module = target;
                cx.notify();
            }))
            .test_support()
            .into_any_element()
    }

    // ─────────────────────────── Work area ───────────────────────────

    fn render_work_area(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let is_project = self.module.is_project_workspace() && self.active_project().is_some();

        // 老端 .work-area：第二栏 + 内容区共用一张 14px 圆角容器并裁切，
        // 而不是各画各的圆角；CockpitRail / project rail 都是它的第一列。
        let sidebar: Option<AnyElement> = if is_project {
            if self.sidebar_collapsed {
                None
            } else {
                Some(self.render_project_rail(cx))
            }
        } else if self.module == Module::Cockpit {
            Some(self.render_cockpit_secondary(cx))
        } else {
            None
        };
        let has_rail = sidebar.is_some();
        let content = if is_project {
            self.render_project_content(cx)
        } else {
            self.render_global_content(cx)
        };

        // 外层容器透明：macOS 上玻璃列（功能栏/项目栏）透出原生 blur + tint，
        // 内容列自己铺实色；同处一个 14px 圆角容器内。
        let mut body = h_flex().size_full().items_start().overflow_hidden();
        if let Some(sidebar) = sidebar {
            body = body.child(sidebar);
        }
        body = body.child(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                .overflow_hidden()
                .bg(p.content_bg)
                .when(has_rail, |this| {
                    this.border_l_1()
                        .border_color(p.line)
                        .rounded_tr(px(14.))
                        .rounded_br(px(14.))
                })
                .when(!has_rail, |this| this.rounded(px(14.)))
                .child(content),
        );

        // 与老端 .work-area { margin: 0 5px 5px 0 } 对齐：右/下留 5px 玻璃边。
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .w_full()
            .pr(px(5.))
            .pb(px(5.))
            .child(body)
            .into_any_element()
    }

    /// 首页（控制舱）的二级菜单：待办 / 调用 / 代码。一级菜单是左侧 60px 功能栏。
    fn render_cockpit_secondary(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let items = [
            (
                CockpitTab::Todo,
                "待办",
                old_icons::CHECK,
                "cockpit-secondary-todo",
            ),
            (
                CockpitTab::Calls,
                "调用",
                old_icons::MCP_HEX,
                "cockpit-secondary-calls",
            ),
            (
                CockpitTab::Code,
                "代码",
                old_icons::CODE,
                "cockpit-secondary-code",
            ),
        ];
        // 老端 CockpitRail：120px 宽，沿用 project-rail 内边距和 rail-nav 尺寸
        // （item 高 32、圆角 8、padding 0 10、gap 10、字号 13）。
        let mut col = v_flex()
            .w(px(COCKPIT_RAIL_WIDTH))
            .flex_none()
            .h_full()
            // 与项目栏一致：旧端 project-rail 的半透明玻璃底色，稍微淡一点。
            .bg(secondary_rail_background(p))
            // GPUI 的 overflow_hidden 只按矩形裁切，子项自己的底色会盖住 work-area
            // 的圆角，所以二级栏的左上下角需要自己再圆一次（对齐老端 14px）。
            .rounded_tl(px(14.))
            .rounded_bl(px(14.))
            .pt(px(16.))
            .px(px(12.))
            .pb(px(12.))
            .gap(px(2.));
        for (tab, label, icon_svg, id) in items {
            let active = self.cockpit_tab == tab;
            col = col.child(
                h_flex()
                    .id(id)
                    .h(px(32.))
                    .px(px(10.))
                    .gap(px(10.))
                    .items_center()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(active, |this| this.bg(p.fill).text_color(p.ink))
                    .when(!active, |this| {
                        this.text_color(p.ink2)
                            .hover(|style| style.bg(p.fill).text_color(p.ink))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cockpit_tab = tab;
                        if tab == CockpitTab::Calls {
                            this.reload_calls(cx);
                        }
                        cx.notify();
                    }))
                    .child(old_svg(
                        icon_svg,
                        16.,
                        16.,
                        if active { p.ink2 } else { p.muted },
                    ))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .child(label),
                    )
                    .test_support(),
            );
        }
        col.into_any_element()
    }

    fn render_cockpit_placeholder(
        &self,
        title: &'static str,
        hint: &'static str,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        v_flex()
            .size_full()
            .h_full()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.ink)
                    .child(title),
            )
            .child(div().text_size(px(12.5)).text_color(p.muted).child(hint))
            .into_any_element()
    }

    fn render_global_content(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.module == Module::GlobalSearch {
            return self.render_global_search(cx);
        }
        if self.module == Module::Settings {
            return self.render_settings(cx);
        }
        if self.module == Module::Inspirations {
            return self.render_global_inspirations(cx);
        }
        if self.module == Module::Cockpit {
            return match self.cockpit_tab {
                CockpitTab::Todo => self.render_cockpit(cx),
                CockpitTab::Calls => self.render_calls(cx),
                CockpitTab::Code => {
                    self.render_cockpit_placeholder("代码", "跨项目代码统计的 UI 稿待对齐。", cx)
                }
            };
        }
        if self.module == Module::Discovery {
            return self.render_discovery(cx);
        }
        if self.module == Module::Collections {
            return self.render_collections(cx);
        }
        let p = self.palette();
        let (title, hint) = match self.module {
            Module::Cockpit => (
                "首页",
                "跨项目总览正在迁移。先在左侧选择一个项目查看已经复刻的项目概况。",
            ),
            Module::Inspirations => (
                "灵感",
                "全局灵感池正在迁移。可先在项目概况的「灵感」页签查看当前项目的灵感。",
            ),
            Module::Collections => ("收藏", "收藏模块正在迁移。"),
            Module::Discovery => ("发现", "发现模块正在迁移。"),
            Module::Settings => ("设置", "设置模块正在迁移。"),
            _ => ("FishBone", "请选择左侧的项目。"),
        };

        let mut body = v_flex()
            .size_full()
            .h_full()
            .id("global-scroll")
            .overflow_y_scroll()
            .p(px(32.))
            .gap(px(16.))
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .child(div().text_size(px(13.)).text_color(p.muted).child(hint));

        if self.module == Module::Cockpit {
            let cards = self
                .projects
                .iter()
                .take(30)
                .map(|project| {
                    let id = project.id.clone();
                    let name = project.name.clone();
                    let description = project.description.clone();
                    let category = project.category.clone();
                    h_flex()
                        .id(SharedString::from(format!("cockpit-{}", project.id)))
                        .min_w_0()
                        .w_full()
                        .p(px(14.))
                        .gap(px(12.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(p.line)
                        .cursor_pointer()
                        .hover(|this| this.bg(p.card))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_project(id.clone());
                            cx.notify();
                        }))
                        .child(project_avatar(
                            &name.chars().next().unwrap_or('?').to_string(),
                            self.project_icon_paths
                                .get(&project.id)
                                .map(|path| path.as_path()),
                            38.,
                            p,
                        ))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(3.))
                                .child(
                                    h_flex()
                                        .gap(px(8.))
                                        .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(p.muted)
                                                .child(category),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(p.muted)
                                        .truncate()
                                        .child(if description.is_empty() {
                                            "尚无简介".into()
                                        } else {
                                            description
                                        }),
                                ),
                        )
                })
                .collect::<Vec<_>>();
            body = body.child(v_flex().w_full().gap(px(8.)).children(cards));
        }

        body.into_any_element()
    }

    fn render_collections(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let root = collections_root();
        let total = self.materials.len();
        let count = |kind: &str| {
            self.materials
                .iter()
                .filter(|item| item.kind == kind)
                .count()
        };
        let image_count = count("image");
        let video_count = count("video");
        let other_count = total.saturating_sub(image_count + video_count);

        let mut tabs: Vec<(String, String, Option<String>)> = vec![
            ("all".into(), format!("全部 {total}"), None),
            (
                "image".into(),
                format!("图片 {image_count}"),
                Some("image".into()),
            ),
            (
                "video".into(),
                format!("视频 {video_count}"),
                Some("video".into()),
            ),
        ];
        if other_count > 0 {
            tabs.push((
                "other".into(),
                format!("其他 {other_count}"),
                Some("other".into()),
            ));
        }
        let tab_row = h_flex()
            .gap(px(2.))
            .self_start()
            .rounded(px(8.))
            .bg(p.fill)
            .p(px(2.))
            .children(tabs.into_iter().map(|(slug, label, value)| {
                let active = self.material_kind_filter == value;
                let value_for_click = value.clone();
                div()
                    .id(SharedString::from(format!("material-kind-filter-{}", slug)))
                    .h(px(28.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .rounded(px(6.))
                    .text_size(px(12.))
                    .cursor_pointer()
                    .when(active, |this| {
                        this.bg(p.surface)
                            .text_color(p.ink)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!active, |this| this.text_color(p.muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.material_kind_filter = value_for_click.clone();
                        this.material_page = 0;
                        cx.notify();
                    }))
                    .child(label)
                    .test_support()
            }));

        let filtered: Vec<&MaterialItem> = self
            .materials
            .iter()
            .filter(|item| match self.material_kind_filter.as_deref() {
                None => true,
                Some("other") => item.kind != "image" && item.kind != "video",
                Some(kind) => item.kind == kind,
            })
            .collect();
        let page_size = 24usize;
        let filtered_len = filtered.len();
        let total_pages = (filtered.len() + page_size - 1) / page_size;
        let page = self.material_page.min(total_pages.saturating_sub(1));
        let slice = filtered
            .into_iter()
            .skip(page * page_size)
            .take(page_size)
            .collect::<Vec<_>>();

        let cards: Vec<AnyElement> =
            slice
                .into_iter()
                .map(|item| {
                    let full_path = root.join(&item.rel_path);
                    let exists = full_path.exists();
                    let thumb: AnyElement =
                        if item.kind == "image" && exists {
                            img(full_path.clone())
                                .w_full()
                                .h(px(130.))
                                .object_fit(ObjectFit::Cover)
                                .into_any_element()
                        } else {
                            v_flex()
                                .w_full()
                                .h(px(130.))
                                .items_center()
                                .justify_center()
                                .bg(p.fill)
                                .gap(px(4.))
                                .child(icon(
                                    if item.kind == "video" {
                                        IconName::Play
                                    } else {
                                        IconName::FileText
                                    },
                                    26.,
                                    p.muted,
                                ))
                                .child(div().text_size(px(10.5)).text_color(p.muted).child(
                                    if exists {
                                        "视频 / 非图片"
                                    } else {
                                        "文件不存在"
                                    },
                                ))
                                .into_any_element()
                        };
                    let rating = item.rating.unwrap_or(0).clamp(0, 5);
                    let footer = h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(p.muted)
                                .truncate()
                                .child(item.folder_name.clone()),
                        )
                        .child(div().text_size(px(10.5)).text_color(p.muted).child(format!(
                            "{}{}",
                            fishbone_core::vault::format_bytes(item.size.max(0) as u64),
                            if rating > 0 {
                                format!(" · ★{rating}")
                            } else {
                                String::new()
                            }
                        )));
                    v_flex()
                        .id(SharedString::from(format!("material-card-{}", item.id)))
                        .w(px(230.))
                        .flex_none()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(p.line)
                        .overflow_hidden()
                        .bg(p.surface)
                        .child(thumb)
                        .child(
                            v_flex()
                                .w_full()
                                .gap(px(4.))
                                .p(px(9.))
                                .child(
                                    div()
                                        .w_full()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.ink)
                                        .truncate()
                                        .child(item.name.clone()),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .text_size(px(10.5))
                                        .text_color(p.muted)
                                        .truncate()
                                        .child(item.rel_path.clone()),
                                )
                                .child(footer),
                        )
                        .test_support()
                        .into_any_element()
                })
                .collect();

        let grid: AnyElement = if cards.is_empty() {
            v_flex()
                .w_full()
                .min_h(px(160.))
                .items_center()
                .justify_center()
                .rounded(px(12.))
                .border_1()
                .border_color(p.line)
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child("当前筛选下没有收藏素材"),
                )
                .into_any_element()
        } else {
            h_flex()
                .w_full()
                .gap(px(10.))
                .flex_wrap()
                .items_start()
                .children(cards)
                .into_any_element()
        };

        let pager = h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .child(div().text_size(px(11.5)).text_color(p.muted).child(format!(
                "第 {} / {} 页 · 每页 {} 个 · 共 {} 个素材",
                page + 1,
                total_pages.max(1),
                page_size,
                filtered_len
            )))
            .child(
                h_flex()
                    .gap(px(6.))
                    .child(
                        Button::new("material-page-prev")
                            .outline()
                            .small()
                            .label("上一页")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.material_page > 0 {
                                    this.material_page -= 1;
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("material-page-next")
                            .outline()
                            .small()
                            .label("下一页")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.material_page + 1 < total_pages {
                                    this.material_page += 1;
                                }
                                cx.notify();
                            })),
                    ),
            );

        v_flex()
            .size_full()
            .h_full()
            .id("collections-scroll")
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .px(px(32.))
                    .pt(px(22.))
                    .pb(px(40.))
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .child("收藏"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(p.muted)
                            .truncate()
                            .child(format!(
                                "素材收藏 · 根目录 {} · 共 {total} 个文件",
                                root.display()
                            )),
                    )
                    .child(tab_row)
                    .child(grid)
                    .when(total_pages > 1, |this| this.child(pager)),
            )
            .into_any_element()
    }

    fn render_discovery(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let total = self.discovery_items.len();
        let cards: Vec<AnyElement> = self
            .discovery_items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let url = item.url.clone();
                let stars = format_compact_number(&item.metric);
                let forks = item.forks.as_deref().map(format_compact_number);
                v_flex()
                    .id(SharedString::from(format!("discovery-item-{}", item.uid)))
                    .w_full()
                    .gap(px(5.))
                    .p(px(14.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(p.line)
                    .cursor_pointer()
                    .hover(|this| this.bg(p.card))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let _ = this;
                        cx.open_url(&url);
                    }))
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(8.))
                            .items_center()
                            .child(
                                div()
                                    .w(px(24.))
                                    .flex_none()
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .child(format!("#{}", index + 1)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.ink)
                                    .truncate()
                                    .child(item.title.clone()),
                            )
                            .when(!item.lang.is_empty(), |this| {
                                this.child(pill(item.lang.clone(), p.ink2, p.fill))
                            })
                            .child(pill(
                                if item.source == "github" {
                                    "GitHub"
                                } else {
                                    item.source.as_str()
                                },
                                p.muted,
                                p.fill,
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(relative(1.45))
                            .text_color(p.ink2)
                            .child(item.description.clone()),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(12.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .child(format!("★ {stars}")),
                            )
                            .when_some(forks, |this, forks| {
                                this.child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(p.muted)
                                        .child(format!("⑂ {forks}")),
                                )
                            })
                            .when(!item.author.is_empty(), |this| {
                                this.child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(p.muted)
                                        .child(format!("by {}", item.author)),
                                )
                            }),
                    )
                    .test_support()
                    .into_any_element()
            })
            .collect();

        let body: AnyElement = if cards.is_empty() {
            v_flex()
                .w_full()
                .min_h(px(160.))
                .items_center()
                .justify_center()
                .rounded(px(12.))
                .border_1()
                .border_color(p.line)
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child("本地还没有发现缓存，先在旧端刷新一次发现数据"),
                )
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap(px(8.))
                .children(cards)
                .into_any_element()
        };

        v_flex()
            .size_full()
            .h_full()
            .id("discovery-scroll")
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .px(px(32.))
                    .pt(px(22.))
                    .pb(px(40.))
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .child("发现"),
                    )
                    .child(div().text_size(px(12.5)).text_color(p.muted).child(format!(
                        "来自本地 db_discovery 缓存 · 共 {total} 条 · 点击条目在浏览器打开"
                    )))
                    .child(body),
            )
            .into_any_element()
    }

    fn render_cockpit(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let now = Local::now();
        let hidden = &self.cockpit_hidden_projects;

        let reqs: Vec<&TaskItem> = self
            .cockpit_requirements
            .iter()
            .filter(|item| !hidden.contains(&item.project_id))
            .collect();
        let bugs: Vec<&TaskItem> = self
            .cockpit_bugs
            .iter()
            .filter(|item| !hidden.contains(&item.project_id))
            .collect();
        let req_closed = |status: &str| matches!(status, "done" | "dropped");
        let bug_closed = |status: &str| matches!(status, "verified" | "wontfix" | "cannot_repro");

        // 待我处理：收集箱 / 待评估 / 已排期（需求）
        let pending = reqs
            .iter()
            .filter(|item| matches!(item.status.as_str(), "inbox" | "evaluating" | "planned"))
            .count();
        let doing = reqs.iter().filter(|item| item.status == "doing").count()
            + bugs
                .iter()
                .filter(|item| item.status == "in_progress")
                .count();
        let verifying = reqs
            .iter()
            .filter(|item| item.status == "verifying")
            .count()
            + bugs
                .iter()
                .filter(|item| item.status == "pending_verify")
                .count();
        let blockers = bugs
            .iter()
            .filter(|item| item.severity.as_deref() == Some("blocker") && !bug_closed(&item.status))
            .count();
        let three_days = now - chrono::Duration::days(3);
        let verify_old = reqs
            .iter()
            .filter(|item| {
                item.status == "verifying"
                    && parse_rfc3339_local(&item.update_time)
                        .map(|dt| dt < three_days)
                        .unwrap_or(false)
            })
            .count()
            + bugs
                .iter()
                .filter(|item| {
                    item.status == "pending_verify"
                        && parse_rfc3339_local(&item.update_time)
                            .map(|dt| dt < three_days)
                            .unwrap_or(false)
                })
                .count();

        let project_names: std::collections::HashMap<&str, &str> = self
            .projects
            .iter()
            .map(|project| (project.id.as_str(), project.name.as_str()))
            .collect();

        // ── 项目筛选 chips（有未完成任务的活跃项目；+ 筛选项目 展开全部项目） ──
        let mut open_counts: std::collections::HashMap<&str, usize> =
            std::collections::HashMap::new();
        for item in self
            .cockpit_requirements
            .iter()
            .filter(|item| !req_closed(&item.status))
        {
            *open_counts.entry(item.project_id.as_str()).or_default() += 1;
        }
        for item in self
            .cockpit_bugs
            .iter()
            .filter(|item| !bug_closed(&item.status))
        {
            *open_counts.entry(item.project_id.as_str()).or_default() += 1;
        }
        let mut chip_projects: Vec<&Project> = self
            .projects
            .iter()
            .filter(|project| open_counts.get(project.id.as_str()).copied().unwrap_or(0) > 0)
            .collect();
        chip_projects.truncate(10);
        let project_chips: Vec<AnyElement> = chip_projects
            .into_iter()
            .map(|project| {
                let hidden_now = hidden.contains(&project.id);
                let project_id = project.id.clone();
                let initial = project.initial();
                let icon_path = self.project_icon_paths.get(&project.id).cloned();
                let avatar = project_avatar(&initial, icon_path.as_deref(), 22., p);
                h_flex()
                    .id(SharedString::from(format!(
                        "cockpit-project-chip-{}",
                        project.id
                    )))
                    .h(px(32.))
                    .pl(px(5.))
                    .pr(px(12.))
                    .gap(px(7.))
                    .items_center()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(p.line)
                    .bg(p.surface)
                    .cursor_pointer()
                    .when(hidden_now, |this| this.opacity(0.45))
                    .hover(|this| this.bg(p.fill))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.cockpit_hidden_projects.remove(&project_id) {
                            this.cockpit_hidden_projects.insert(project_id.clone());
                        }
                        cx.notify();
                    }))
                    .child(avatar)
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if hidden_now { p.muted } else { p.ink2 })
                            .child(project.name.clone()),
                    )
                    .test_support()
                    .into_any_element()
            })
            .collect();

        // 「筛选项目」＝下拉菜单：列出全部项目，✓ 表示当前显示；点击切换，
        // 菜单保持打开可连续勾选；有隐藏项目时顶部出现「全部项目」重置。
        let hidden_for_menu = self.cockpit_hidden_projects.clone();
        let mut filter_menu_rows: Vec<AnyElement> = Vec::new();
        let menu_check = |visible: bool, p: Palette| -> AnyElement {
            div()
                .w(px(14.))
                .h(px(14.))
                .flex()
                .items_center()
                .justify_center()
                .when(visible, |this| {
                    // 选中勾用 muted，弱化存在感，避免比项目名还抢眼。
                    this.child(icon(IconName::Check, 14., p.muted))
                })
                .into_any_element()
        };
        if !hidden_for_menu.is_empty() {
            filter_menu_rows.push(
                h_flex()
                    .id("cockpit-project-filter-all")
                    .w_full()
                    // 选中/悬浮高亮框高 28 = 20px 图标 + 上下各 4px 留白；
                    // flex_none 防止被 max-height 的滚动容器压扁（之前 52 被压回 ~24）。
                    .h(px(28.))
                    .flex_none()
                    .px(px(8.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|this| this.bg(p.fill))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cockpit_hidden_projects.clear();
                        cx.notify();
                    }))
                    .child(div().size(px(20.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink)
                            .child("全部项目"),
                    )
                    .child(div().w(px(14.)).h(px(14.)))
                    .test_support()
                    .into_any_element(),
            );
        }
        for project in &self.projects {
            let visible = !hidden_for_menu.contains(&project.id);
            let project_id = project.id.clone();
            let initial = project.initial();
            let icon_path = self.project_icon_paths.get(&project.id).cloned();
            // 每个 cell：✓ + 20px 圆角项目小图标 + 项目名。
            let avatar = project_avatar(&initial, icon_path.as_deref(), 20., p);
            filter_menu_rows.push(
                h_flex()
                    .id(SharedString::from(format!(
                        "cockpit-project-filter-item-{}",
                        project.id
                    )))
                    .w_full()
                    // 选中/悬浮高亮框高 28 = 20px 图标 + 上下各 4px 留白。
                    .h(px(28.))
                    .flex_none()
                    .px(px(8.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|this| this.bg(p.fill))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.cockpit_hidden_projects.remove(&project_id) {
                            this.cockpit_hidden_projects.insert(project_id.clone());
                        }
                        cx.notify();
                    }))
                    .child(avatar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.5))
                            .text_color(if visible { p.ink } else { p.muted })
                            .child(project.name.clone()),
                    )
                    .child(menu_check(visible, p))
                    .test_support()
                    .into_any_element(),
            );
        }
        let mut shadow = Hsla::from(gpui_kit::rgb(0x000000));
        shadow.a = if self.dark { 0.35 } else { 0.12 };
        let filter_menu = v_flex()
            .id("cockpit-project-filter-menu")
            .w(px(230.))
            .max_h(px(420.))
            .overflow_y_scroll()
            .rounded(px(8.))
            .border_1()
            .border_color(p.line)
            .bg(p.surface)
            .p(px(6.))
            .gap(px(4.))
            .shadow(vec![
                BoxShadow::new(px(0.), px(6.), shadow)
                    .blur_radius(px(18.))
                    .spread_radius(px(0.)),
            ])
            .children(filter_menu_rows);

        // 自定义 Button 变体：hover 和 active/selected（菜单展开时 Popover 会给
        // trigger 加 open → selected 样式）共用同一个底色，所以展开后的灰色
        // 与鼠标悬停时完全一致。
        let filter_trigger = Button::new("cockpit-project-filter-more")
            .custom(
                ButtonCustomVariant::new(cx)
                    .foreground(p.muted)
                    .hover_foreground(p.ink)
                    .hover(p.control_hover_bg)
                    .active(p.control_hover_bg),
            )
            .h(px(32.))
            .px(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_dashed()
            .border_color(p.line)
            .text_color(p.muted)
            .child(
                h_flex()
                    .gap(px(5.))
                    .items_center()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .child(icon(IconName::Plus, 14., p.muted))
                    .child("筛选项目"),
            );
        let filter_menu_popover = Popover::new("cockpit-project-filter-popover")
            .anchor(Anchor::TopLeft)
            .offset(px(6.))
            .appearance(false)
            .trigger(filter_trigger)
            .child(filter_menu);
        // 「筛选项目」按钮固定在筛选行第一个位置；chips 紧随其后自动换行。
        let filter_block = h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(div().flex_none().child(filter_menu_popover))
            .children(project_chips);

        // ── 头部问候 ──
        let weekday = match now.weekday() {
            chrono::Weekday::Mon => "星期一",
            chrono::Weekday::Tue => "星期二",
            chrono::Weekday::Wed => "星期三",
            chrono::Weekday::Thu => "星期四",
            chrono::Weekday::Fri => "星期五",
            chrono::Weekday::Sat => "星期六",
            chrono::Weekday::Sun => "星期日",
        };
        let date_label = format!("{}月{}日{}", now.month(), now.day(), weekday);

        // 最久没动的项目：每个项目所有任务里最新一条 update_time，再取最旧的项目。
        let mut latest_by_project: std::collections::HashMap<&str, chrono::DateTime<Local>> =
            std::collections::HashMap::new();
        for item in self
            .cockpit_requirements
            .iter()
            .chain(self.cockpit_bugs.iter())
        {
            if let Some(dt) = parse_rfc3339_local(&item.update_time) {
                let entry = latest_by_project
                    .entry(item.project_id.as_str())
                    .or_insert(dt);
                if dt > *entry {
                    *entry = dt;
                }
            }
        }
        let oldest_project = latest_by_project
            .iter()
            .min_by_key(|(_, dt)| **dt)
            .and_then(|(project_id, dt)| {
                project_names
                    .get(project_id)
                    .map(|name| ((*name).to_string(), (now - *dt).num_days().max(0)))
            });
        let oldest_project_name = oldest_project
            .as_ref()
            .map(|(name, _)| name.clone())
            .unwrap_or_default();
        let mut subtitle = format!("{blockers} 个 Bug 卡着发布 · {verifying} 条等你验收");
        if let Some((name, days)) = oldest_project {
            subtitle.push_str(&format!(" · {name} 已经 {days} 天没动"));
        }

        // ── 今日待办（先算列表，用它的长度写进大标题） ──
        let mut todos: Vec<(&TaskItem, TaskKind)> = reqs
            .iter()
            .filter(|item| !req_closed(&item.status))
            .map(|item| (*item, TaskKind::Requirement))
            .chain(
                bugs.iter()
                    .filter(|item| !bug_closed(&item.status))
                    .map(|item| (*item, TaskKind::Bug)),
            )
            .collect();
        let rank = |item: &TaskItem, kind: TaskKind| -> i32 {
            if kind == TaskKind::Bug {
                match item.severity.as_deref() {
                    Some("blocker") => 0,
                    Some("critical") => 3,
                    Some("major") => 5,
                    _ => 7,
                }
            } else {
                match item.priority.as_deref() {
                    Some("P0") => 1,
                    Some("P1") => 2,
                    Some("P2") => 4,
                    _ => 6,
                }
            }
        };
        todos.sort_by(|a, b| {
            rank(a.0, a.1)
                .cmp(&rank(b.0, b.1))
                .then_with(|| b.0.update_time.cmp(&a.0.update_time))
        });
        let total_open = todos.len();
        let today_count = total_open.min(8);
        todos.truncate(8);

        let header = h_flex()
            .w_full()
            .items_start()
            .justify_between()
            .gap(px(16.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.muted)
                            .mb(px(10.))
                            .child(date_label),
                    )
                    .child(
                        div()
                            .text_size(px(34.))
                            .line_height(relative(1.18))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.ink)
                            .mb(px(6.))
                            .child(format!("今天，先处理这 {today_count} 件")),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(relative(1.5))
                            .text_color(p.muted)
                            .child(subtitle),
                    ),
            )
            .child(
                h_flex()
                    .id("cockpit-refresh")
                    .mt(px(6.))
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
                        this.reload_project();
                        cx.notify();
                    }))
                    .child(icon(IconName::RefreshCw, 14., p.ink2))
                    .child("刷新")
                    .test_support(),
            );

        // ── KPI 卡片（旧端 .cockpit-stat：fill 底、r10、p 12/14、22px 数值、11.5 标签、11 副文案） ──
        let stat = |icon_name: IconName,
                    label: &'static str,
                    value: usize,
                    sub: String,
                    icon_tone: Hsla,
                    value_tone: Hsla|
         -> AnyElement {
            v_flex()
                .flex_1()
                .min_w_0()
                .py(px(12.))
                .px(px(14.))
                .rounded(px(10.))
                // 视觉上「今日待办」卡片的底色 = 表头浅灰带 cockpit_header
                //（light #f7f7f7 / dark #28282a），无边框。
                .bg(p.cockpit_header)
                .child(
                    h_flex()
                        .gap(px(7.))
                        .items_center()
                        .child(icon(icon_name, 16., icon_tone))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(label),
                        ),
                )
                .child(
                    div()
                        .text_size(px(22.))
                        .line_height(relative(1.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(value_tone)
                        .mt(px(6.))
                        .mb(px(4.))
                        .child(value.to_string()),
                )
                .child(div().text_size(px(11.)).text_color(p.muted).child(sub))
                .into_any_element()
        };
        let stats = h_flex()
            .w_full()
            .gap(px(10.))
            .child(stat(
                IconName::Inbox,
                "待我处理",
                pending,
                "收集箱 / 待评估 / 已排期".into(),
                p.cockpit_blue,
                p.ink,
            ))
            .child(stat(
                IconName::Activity,
                "进行中",
                doing,
                "修复中 / 开发中".into(),
                p.cockpit_amber,
                p.ink,
            ))
            .child(stat(
                IconName::CircleCheck,
                "待验证",
                verifying,
                format!("{verify_old} 条超过 3 天"),
                p.cockpit_green,
                p.ink,
            ))
            .child(stat(
                IconName::TriangleAlert,
                "阻断发布",
                blockers,
                if blockers == 0 {
                    "当前没有阻断发布的 Bug".into()
                } else {
                    "有 Bug 未关，暂不建议发版".into()
                },
                if blockers == 0 {
                    p.muted
                } else {
                    p.cockpit_red
                },
                if blockers == 0 { p.ink } else { p.cockpit_red },
            ));

        // ── 今日待办行 ──
        let mut todo_rows: Vec<AnyElement> = Vec::new();
        let todo_len = todos.len();
        for (todo_idx, (item, kind)) in todos.into_iter().enumerate() {
            let id = item.id.clone();
            let project_id = item.project_id.clone();
            let badge_label = if kind == TaskKind::Requirement {
                item.priority.clone().unwrap_or_else(|| "—".into())
            } else {
                match item.severity.as_deref() {
                    Some("blocker") => "致命".to_string(),
                    Some("critical") => "严重".to_string(),
                    Some("major") => "一般".to_string(),
                    _ => "轻微".to_string(),
                }
            };
            // 旧端 .cockpit-pri 按 rank 着色：r0 red / r1 amber / r2 blue / 其余 muted，
            // 底色是 tone 12% 透明叠加（不是整块实色 pill）。
            let badge_tone = match (kind, item.priority.as_deref(), item.severity.as_deref()) {
                (TaskKind::Requirement, Some("P0"), _) => p.cockpit_red,
                (TaskKind::Requirement, Some("P1"), _) => p.cockpit_amber,
                (TaskKind::Requirement, Some("P2"), _) => p.cockpit_blue,
                (TaskKind::Bug, _, Some("blocker") | Some("critical")) => p.cockpit_red,
                (TaskKind::Bug, _, Some("major")) => p.cockpit_blue,
                _ => p.muted,
            };
            let mut badge_bg = badge_tone;
            badge_bg.a = 0.12;
            let project_name = project_names
                .get(item.project_id.as_str())
                .copied()
                .unwrap_or("未知项目")
                .to_string();
            let status_text = status_label(kind, &item.status);
            let days = parse_rfc3339_local(&item.update_time)
                .map(|dt| (now - dt).num_days().max(0))
                .unwrap_or(0);
            let is_blocker = kind == TaskKind::Bug
                && item.severity.as_deref() == Some("blocker")
                && !bug_closed(&item.status);
            let is_waiting_verify = item.status == "pending_verify" || item.status == "verifying";
            let show_stale = days >= 7;
            let dot = || div().text_size(px(10.)).text_color(p.muted).child("·");

            todo_rows.push(
                h_flex()
                    .id(SharedString::from(format!("cockpit-todo-{}", item.id)))
                    .w_full()
                    .px(px(16.))
                    .py(px(9.))
                    .gap(px(11.))
                    .items_center()
                    .when(todo_idx + 1 == todo_len, |this| {
                        this.rounded_bl(px(14.)).rounded_br(px(14.))
                    })
                    .cursor_pointer()
                    .hover(|this| this.bg(p.cockpit_header))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_project(project_id.clone());
                        this.module = Module::Tasks;
                        this.task_tab = kind;
                        this.open_task_detail_dialog(window, cx, kind, id.clone());
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(36.))
                            .min_h(px(22.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.))
                            .bg(badge_bg)
                            .text_color(badge_tone)
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(badge_label),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.ink)
                                    .truncate()
                                    .child(item.title.clone()),
                            )
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .items_center()
                                    .flex_wrap()
                                    .text_size(px(11.5))
                                    .text_color(p.muted)
                                    .child(div().size(px(6.)).rounded_full().bg(p.fill_hover))
                                    .child(project_name)
                                    .child(dot())
                                    .child(if kind == TaskKind::Requirement {
                                        "需求"
                                    } else {
                                        "BUG"
                                    })
                                    .child(dot())
                                    .child(status_text)
                                    .when(is_blocker, |this| {
                                        this.child(cockpit_flag("阻断发布", p.cockpit_red, p.fill))
                                    })
                                    .when(!is_blocker && is_waiting_verify, |this| {
                                        this.child(cockpit_flag(
                                            "等你验收",
                                            p.cockpit_amber,
                                            p.fill,
                                        ))
                                    })
                                    .when(!is_blocker && show_stale, |this| {
                                        this.child(cockpit_flag(
                                            format!("{days} 天没动"),
                                            p.muted,
                                            p.fill,
                                        ))
                                    }),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .gap(px(4.))
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(p.muted)
                                    .child(waiting_label(days)),
                            )
                            .child(icon(IconName::ChevronRight, 14., p.muted)),
                    )
                    .test_support()
                    .into_any_element(),
            );
        }
        if todo_rows.is_empty() {
            todo_rows.push(
                v_flex()
                    .w_full()
                    .min_h(px(120.))
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(p.muted)
                            .child("当前没有未处理的任务"),
                    )
                    .into_any_element(),
            );
        }

        // ── 风险雷达 ──
        let stale_cutoff = now - chrono::Duration::days(7);
        let mut stale = 0usize;
        let mut stale_project_ids: std::collections::HashSet<&str> =
            std::collections::HashSet::new();
        for item in reqs
            .iter()
            .filter(|item| !req_closed(&item.status))
            .chain(bugs.iter().filter(|item| !bug_closed(&item.status)))
        {
            if let Some(dt) = parse_rfc3339_local(&item.update_time) {
                if dt < stale_cutoff {
                    stale += 1;
                    stale_project_ids.insert(item.project_id.as_str());
                }
            }
        }
        let no_version = reqs
            .iter()
            .filter(|item| {
                !req_closed(&item.status) && item.version.as_deref().unwrap_or("").trim().is_empty()
            })
            .count();

        let risk_row = |icon_svg: &'static str,
                        title: String,
                        sub: String,
                        tone: Hsla,
                        last: bool|
         -> AnyElement {
            let mut tint = tone;
            tint.a = 0.13;
            h_flex()
                .w_full()
                .px(px(16.))
                .py(px(12.))
                .gap(px(11.))
                .items_center()
                .when(last, |this| this.rounded_bl(px(14.)).rounded_br(px(14.)))
                .child(
                    div()
                        .size(px(32.))
                        .flex_none()
                        .rounded(px(8.))
                        .bg(tint)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(old_svg(icon_svg, 17., 17., tone)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(3.))
                        .child(div().text_size(px(13.)).text_color(p.ink).child(title))
                        .child(div().text_size(px(11.5)).text_color(p.muted).child(sub)),
                )
                .into_any_element()
        };
        let risk_panel = div().w(px(438.)).flex_none().child(
            TableCard::cockpit(cockpit_card_head("风险雷达", "点开进入对应项目", p), p).rows([
                risk_row(
                    old_icons::RISK_ALERT,
                    format!("{blockers} 条 Bug 阻断当前版本"),
                    if blockers == 0 {
                        "当前没有阻断发布的 Bug".into()
                    } else {
                        "任一未关，对应版本不建议发布".into()
                    },
                    p.cockpit_red,
                    false,
                ),
                risk_row(
                    old_icons::RISK_CLOCK,
                    format!("{stale} 项超过 7 天没动"),
                    if stale == 0 {
                        "所有任务都在 7 天内有更新".into()
                    } else {
                        format!(
                            "{stale} 条任务 · {} 个项目（最久 {oldest_project_name}）",
                            stale_project_ids.len()
                        )
                    },
                    p.cockpit_amber,
                    false,
                ),
                risk_row(
                    old_icons::RISK_TAG,
                    format!("{no_version} 条需求没挂版本"),
                    "不会进入任何发版范围".into(),
                    p.cockpit_blue,
                    false,
                ),
                risk_row(
                    old_icons::RISK_LAYERS,
                    format!("{verifying} 条待验证堆积"),
                    format!("{verify_old} 条超过 3 天"),
                    p.cockpit_amber,
                    true,
                ),
            ]),
        );

        // ── 项目进度表（旧端 .cockpit-health：项目 / 需求统计 / BUG 统计 / 版本 / 最近改动） ──
        let start_of_today = now
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .and_then(|naive| naive.and_local_timezone(Local).single())
            .unwrap_or(now);

        #[derive(Clone)]
        struct HealthRow {
            project_id: String,
            project_name: String,
            icon_path: Option<std::path::PathBuf>,
            initial: String,
            req_done: usize,
            req_total: usize,
            req_today: usize,
            bug_done: usize,
            bug_total: usize,
            bug_today: usize,
            version: Option<(String, &'static str)>,
            last_change_days: Option<i64>,
        }

        let mut health: Vec<HealthRow> = self
            .projects
            .iter()
            .filter(|project| !hidden.contains(&project.id))
            .map(|project| {
                let project_reqs: Vec<&&TaskItem> = reqs
                    .iter()
                    .filter(|item| item.project_id == project.id)
                    .collect();
                let project_bugs: Vec<&&TaskItem> = bugs
                    .iter()
                    .filter(|item| item.project_id == project.id)
                    .collect();
                let active_reqs: Vec<&&TaskItem> = project_reqs
                    .iter()
                    .copied()
                    .filter(|item| item.status != "dropped")
                    .collect();
                let active_bugs: Vec<&&TaskItem> = project_bugs
                    .iter()
                    .copied()
                    .filter(|item| !matches!(item.status.as_str(), "wontfix" | "cannot_repro"))
                    .collect();
                let updated_today = |item: &TaskItem| {
                    parse_rfc3339_local(&item.update_time)
                        .map(|dt| dt >= start_of_today)
                        .unwrap_or(false)
                };
                let req_done = active_reqs
                    .iter()
                    .filter(|item| item.status == "done")
                    .count();
                let req_today = active_reqs
                    .iter()
                    .filter(|item| item.status == "done" && updated_today(item))
                    .count();
                let bug_done = active_bugs
                    .iter()
                    .filter(|item| item.status == "verified")
                    .count();
                let bug_today = active_bugs
                    .iter()
                    .filter(|item| item.status == "verified" && updated_today(item))
                    .count();
                let project_versions: Vec<&VersionItem> = self
                    .all_versions
                    .iter()
                    .filter(|version| version.project_id == project.id)
                    .collect();
                let latest_version = project_versions
                    .iter()
                    .max_by(|a, b| a.update_time.cmp(&b.update_time))
                    .map(|version| (version.version.clone(), status_label_for(&version.status)));
                let mut latest_change: Option<chrono::DateTime<Local>> = None;
                for item in project_reqs.iter().chain(project_bugs.iter()) {
                    if let Some(dt) = parse_rfc3339_local(&item.update_time) {
                        latest_change = Some(latest_change.map_or(dt, |old| old.max(dt)));
                    }
                }
                for version in &project_versions {
                    if let Some(dt) = parse_rfc3339_local(&version.update_time) {
                        latest_change = Some(latest_change.map_or(dt, |old| old.max(dt)));
                    }
                }
                HealthRow {
                    project_id: project.id.clone(),
                    project_name: project.name.clone(),
                    icon_path: self.project_icon_paths.get(&project.id).cloned(),
                    initial: project.initial(),
                    req_done,
                    req_total: active_reqs.len(),
                    req_today,
                    bug_done,
                    bug_total: active_bugs.len(),
                    bug_today,
                    version: latest_version,
                    last_change_days: latest_change.map(|dt| (now - dt).num_days().max(0)),
                }
            })
            .collect();
        // 旧端数据里项目都有任务；预览库里没有任务/版本的空项目不进表，
        // 避免进度表被 0/0 的空项目占满。
        health.retain(|row| row.req_total > 0 || row.bug_total > 0 || row.version.is_some());
        health.sort_by(|a, b| {
            b.last_change_days
                .unwrap_or(999)
                .cmp(&a.last_change_days.unwrap_or(999))
        });

        let health_head = |labels: [&'static str; 5]| -> AnyElement {
            h_flex()
                .w_full()
                .items_center()
                .gap(px(12.))
                .px(px(16.))
                .min_h(px(34.))
                .text_size(px(11.5))
                .text_color(p.muted)
                .child(div().flex_1().min_w_0().child(labels[0]))
                .child(div().w(px(220.)).flex_none().child(labels[1]))
                .child(div().w(px(220.)).flex_none().child(labels[2]))
                .child(div().w(px(198.)).flex_none().child(labels[3]))
                .child(div().w(px(143.)).flex_none().child(labels[4]))
                .into_any_element()
        };

        let mut health_rows: Vec<AnyElement> = Vec::new();
        let health_len = health.len();
        for (idx, row) in health.into_iter().enumerate() {
            let is_last = idx + 1 == health_len;
            let project_id = row.project_id.clone();
            let (version_text, version_status, version_color) = match row.version.as_ref() {
                Some((version, status)) => (format!("v{version}"), *status, p.ink2),
                None => ("—".to_string(), "没有版本", p.ink2),
            };
            let stale_text = match row.last_change_days {
                None => "—".to_string(),
                Some(0) => "今天".to_string(),
                Some(1) => "1 天前".to_string(),
                Some(days) => format!("{days} 天前"),
            };
            let stale_color = if row.last_change_days.unwrap_or(0) >= 7 {
                p.cockpit_amber
            } else {
                p.muted
            };
            health_rows.push(
                h_flex()
                    .id(SharedString::from(format!(
                        "cockpit-health-{}",
                        row.project_id
                    )))
                    .w_full()
                    .items_center()
                    .gap(px(12.))
                    .px(px(16.))
                    .py(px(9.))
                    .min_h(px(54.))
                    .text_size(px(12.))
                    .text_color(p.ink2)
                    .when(is_last, |this| this.rounded_bl(px(14.)).rounded_br(px(14.)))
                    .cursor_pointer()
                    .hover(|this| this.bg(p.cockpit_header))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_project(project_id.clone());
                        this.module = Module::ProjectHome;
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(9.))
                            .items_center()
                            .child(project_table_avatar(
                                &row.initial,
                                row.icon_path.as_deref(),
                                p,
                            ))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.ink)
                                    .child(row.project_name.clone()),
                            ),
                    )
                    // 每个统计列包在与表头相同宽度的列容器里（220px），
                    // 内部 `.stat` 才按旧端 max-width 152px 左对齐——
                    // 这样表头文字与数值列起点严格对齐。
                    .child(div().w(px(220.)).flex_none().child(cockpit_progress_stat(
                        row.req_done,
                        row.req_total,
                        row.req_today,
                        p.type_req,
                        p,
                    )))
                    .child(div().w(px(220.)).flex_none().child(cockpit_progress_stat(
                        row.bug_done,
                        row.bug_total,
                        row.bug_today,
                        p.type_bug,
                        p,
                    )))
                    .child(
                        h_flex()
                            .w(px(198.))
                            .flex_none()
                            .flex_wrap()
                            .items_center()
                            .gap_x(px(6.))
                            .gap_y(px(2.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(version_color)
                                    .child(version_text),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(p.muted)
                                    .child(version_status),
                            ),
                    )
                    .child(
                        div()
                            .w(px(143.))
                            .flex_none()
                            .text_size(px(11.5))
                            .text_color(stale_color)
                            .child(stale_text),
                    )
                    .test_support()
                    .into_any_element(),
            );
        }

        let mut progress_rows = vec![health_head([
            "项目",
            "需求统计",
            "BUG 统计",
            "版本",
            "最近改动",
        ])];
        if health_rows.is_empty() {
            progress_rows.push(
                div()
                    .w_full()
                    .py(px(28.))
                    .px(px(16.))
                    .text_center()
                    .text_size(px(12.5))
                    .text_color(p.muted)
                    .child("还没有项目任务")
                    .into_any_element(),
            );
        } else {
            progress_rows.extend(health_rows);
        }
        let progress_card =
            TableCard::cockpit(cockpit_card_head("项目进度", "按「最久没改动」排序", p), p)
                .rows(progress_rows);

        let todo_card = TableCard::cockpit(
            cockpit_card_head("今日待办", "按「阻断 → 优先级 → 等待时长」排序", p),
            p,
        )
        .rows(todo_rows);

        v_flex()
            .size_full()
            .h_full()
            .id("cockpit-scroll")
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .gap(px(18.))
                    .px(px(40.))
                    .pt(px(24.))
                    .pb(px(32.))
                    .child(header)
                    .child(filter_block)
                    .child(stats)
                    .child(
                        h_flex()
                            .w_full()
                            .items_start()
                            .gap(px(18.))
                            .child(div().flex_1().min_w_0().child(todo_card))
                            .child(risk_panel),
                    )
                    .child(progress_card),
            )
            .into_any_element()
    }

    fn set_inspiration_status(&mut self, id: &str, status: &str) {
        let result = self
            .db
            .as_ref()
            .map(|db| db.update_inspiration_status(id, status));
        match result {
            Some(Ok(_)) => {
                self.reload_project();
                self.global_inspirations = self
                    .db
                    .as_ref()
                    .map(|db| db.all_inspirations().unwrap_or_default())
                    .unwrap_or_default();
            }
            Some(Err(error)) => eprintln!("更新灵感状态失败: {error}"),
            None => {}
        }
    }

    fn submit_inspiration(
        &mut self,
        editing_id: Option<String>,
        project_id: &str,
        content: &str,
        source: Option<&str>,
        tags: &[String],
    ) {
        let result = self.db.as_ref().map(|db| match editing_id.as_deref() {
            Some(id) => db.update_inspiration(id, project_id, content, source, tags),
            None => db
                .create_inspiration(project_id, content, source, tags)
                .map(|_| 1),
        });
        match result {
            Some(Ok(_)) => {
                if editing_id.is_none() {
                    self.inspiration_status_filter = None;
                }
                self.reload_project();
                self.global_inspirations = self
                    .db
                    .as_ref()
                    .map(|db| db.all_inspirations().unwrap_or_default())
                    .unwrap_or_default();
            }
            Some(Err(error)) => eprintln!("保存灵感失败: {error}"),
            None => {}
        }
    }

    fn open_inspiration_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        editing_id: Option<String>,
    ) {
        let editing = editing_id
            .as_deref()
            .and_then(|id| self.global_inspirations.iter().find(|item| item.id == id))
            .cloned();
        let is_edit = editing.is_some();
        let p = self.palette();
        let content_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .map(|item| item.content.clone())
                        .unwrap_or_default(),
                )
                .placeholder("灵感内容（必填，支持 Markdown）")
        });
        let source_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .and_then(|item| item.source.clone())
                        .unwrap_or_default(),
                )
                .placeholder("来源（可选）")
        });
        let tags_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .map(|item| item.tags.join(", "))
                        .unwrap_or_default(),
                )
                .placeholder("标签，逗号分隔（可选）")
        });

        let mut project_labels: Vec<SharedString> = self
            .projects
            .iter()
            .map(|project| SharedString::from(project.name.clone()))
            .collect();
        let project_map: Vec<(String, String)> = self
            .projects
            .iter()
            .map(|project| (project.name.clone(), project.id.clone()))
            .collect();
        project_labels.push(SharedString::from("全局（未归属）"));
        let initial_index = if let Some(item) = editing.as_ref() {
            if item.project_id.trim().is_empty() {
                project_labels.len() - 1
            } else {
                self.projects
                    .iter()
                    .position(|project| project.id == item.project_id)
                    .unwrap_or(0)
            }
        } else {
            self.projects
                .iter()
                .position(|project| Some(&project.id) == self.active_project_id.as_ref())
                .unwrap_or(0)
        };
        let project_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(project_labels),
                Some(gpui_kit::component::IndexPath::default().row(initial_index)),
                window,
                cx,
            )
        });
        let app_handle = cx.entity();
        let dialog_title = if is_edit {
            "编辑灵感"
        } else {
            "新建灵感"
        };
        let save_label = if is_edit { "保存" } else { "创建" };

        window.open_dialog(cx, move |dialog, _, _| {
            let app = app_handle.clone();
            let content = content_input.clone();
            let source = source_input.clone();
            let tags = tags_input.clone();
            let project_select = project_select.clone();
            let project_map = project_map.clone();
            let editing_id = editing_id.clone();
            dialog
                .w(px(560.))
                .title(dialog_title)
                .child(
                    v_flex()
                        .gap(px(10.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(p.muted)
                                .child("所属项目"),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex_none()
                                .child(Select::new(&project_select)),
                        )
                        .child(div().text_size(px(12.)).text_color(p.muted).child("内容"))
                        .child(Textarea::new(&content).h(px(170.)))
                        .child(div().text_size(px(12.)).text_color(p.muted).child("来源"))
                        .child(Input::new(&source))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(p.muted)
                                .child("标签（逗号分隔）"),
                        )
                        .child(Input::new(&tags)),
                )
                .footer(
                    h_flex()
                        .gap(px(8.))
                        .justify_end()
                        .child(
                            Button::new("cancel-inspiration")
                                .outline()
                                .label("取消")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("save-inspiration")
                                .primary()
                                .label(save_label)
                                .on_click(move |_, window, cx| {
                                    let content_text = content.read(cx).value().trim().to_string();
                                    if content_text.is_empty() {
                                        return;
                                    }
                                    let project_label = project_select
                                        .read(cx)
                                        .selected_value()
                                        .map(|value| value.to_string())
                                        .unwrap_or_default();
                                    let project_id = project_map
                                        .iter()
                                        .find(|(name, _)| name == &project_label)
                                        .map(|(_, id)| id.clone())
                                        .unwrap_or_default();
                                    let source_text = source.read(cx).value().trim().to_string();
                                    let tags = parse_tags(&tags.read(cx).value().to_string());
                                    let editing = editing_id.clone();
                                    app.update(cx, |this, cx| {
                                        this.submit_inspiration(
                                            editing.clone(),
                                            &project_id,
                                            &content_text,
                                            if source_text.is_empty() {
                                                None
                                            } else {
                                                Some(source_text.as_str())
                                            },
                                            &tags,
                                        );
                                        cx.notify();
                                    });
                                    window.close_dialog(cx);
                                }),
                        ),
                )
        });
    }

    fn render_global_inspirations(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let total = self.global_inspirations.len();
        let count = |status: &str| {
            self.global_inspirations
                .iter()
                .filter(|item| item.status == status)
                .count()
        };
        let storage_count = count("storage");
        let adopted_count = count("adopted");
        let dropped_count = count("dropped");

        let tabs: [(&str, String, Option<&str>); 4] = [
            ("all", format!("全部 {total}"), None),
            (
                "storage",
                format!("存储中 {storage_count}"),
                Some("storage"),
            ),
            (
                "adopted",
                format!("已采纳 {adopted_count}"),
                Some("adopted"),
            ),
            (
                "dropped",
                format!("已放弃 {dropped_count}"),
                Some("dropped"),
            ),
        ];
        let tab_row = h_flex()
            .gap(px(2.))
            .self_start()
            .rounded(px(8.))
            .bg(p.fill)
            .p(px(2.))
            .children(tabs.into_iter().map(|(slug, label, value)| {
                let active = self.inspiration_status_filter.as_deref() == value;
                div()
                    .id(SharedString::from(format!(
                        "inspiration-status-filter-{slug}"
                    )))
                    .h(px(28.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .rounded(px(6.))
                    .text_size(px(12.))
                    .cursor_pointer()
                    .when(active, |this| {
                        this.bg(p.surface)
                            .text_color(p.ink)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!active, |this| this.text_color(p.muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.inspiration_status_filter = value.map(|value| value.to_string());
                        cx.notify();
                    }))
                    .child(label)
                    .test_support()
            }));

        let filtered: Vec<&InspirationItem> = self
            .global_inspirations
            .iter()
            .filter(|item| match self.inspiration_status_filter.as_deref() {
                None => true,
                Some(status) => item.status == status,
            })
            .collect();

        let mut cards: Vec<AnyElement> = Vec::new();
        for item in filtered {
            let project_name = self
                .projects
                .iter()
                .find(|project| project.id == item.project_id)
                .map(|project| project.name.clone())
                .unwrap_or_else(|| "未知项目".into());
            let (status_label, status_fg, status_bg) = match item.status.as_str() {
                "adopted" => ("已采纳", p.verify_fg, p.verify_bg),
                "dropped" => ("已放弃", p.muted, p.fill),
                _ => ("存储中", p.high_fg, p.high_bg),
            };
            let content_preview = {
                let lines: Vec<&str> = item
                    .content
                    .lines()
                    .filter(|line| !line.trim().is_empty())
                    .take(5)
                    .collect();
                lines.join("\n")
            };
            let project_id = item.project_id.clone();
            let item_id = item.id.clone();
            let mut actions = h_flex().gap(px(5.));
            {
                let app = cx.entity();
                let id = item_id.clone();
                actions = actions.child(
                    Button::new(SharedString::from(format!("inspiration-edit-{}", item_id)))
                        .outline()
                        .small()
                        .label("编辑")
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            app.update(cx, |this, cx| {
                                this.open_inspiration_editor(window, cx, Some(id.clone()));
                            });
                        }),
                );
            }
            if item.status != "adopted" {
                let app = cx.entity();
                let id = item_id.clone();
                actions = actions.child(
                    Button::new(SharedString::from(format!("inspiration-adopt-{}", item_id)))
                        .outline()
                        .small()
                        .label("采纳")
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            app.update(cx, |this, cx| {
                                this.set_inspiration_status(&id, "adopted");
                                cx.notify();
                            });
                        }),
                );
            }
            if item.status != "dropped" {
                let app = cx.entity();
                let id = item_id.clone();
                actions = actions.child(
                    Button::new(SharedString::from(format!("inspiration-drop-{}", item_id)))
                        .outline()
                        .small()
                        .label("放弃")
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            app.update(cx, |this, cx| {
                                this.set_inspiration_status(&id, "dropped");
                                cx.notify();
                            });
                        }),
                );
            }
            if item.status != "storage" {
                let app = cx.entity();
                let id = item_id.clone();
                actions = actions.child(
                    Button::new(SharedString::from(format!(
                        "inspiration-restore-{}",
                        item_id
                    )))
                    .outline()
                    .small()
                    .label("恢复")
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        app.update(cx, |this, cx| {
                            this.set_inspiration_status(&id, "storage");
                            cx.notify();
                        });
                    }),
                );
            }
            let mut card = v_flex()
                .id(SharedString::from(format!(
                    "global-inspiration-card-{}",
                    item.id
                )))
                .w_full()
                .gap(px(7.))
                .p(px(14.))
                .rounded(px(12.))
                .border_1()
                .border_color(p.line)
                .cursor_pointer()
                .hover(|this| this.bg(p.card))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_project(project_id.clone());
                    this.module = Module::ProjectHome;
                    this.home_tab = HomeTab::Inspiration;
                    cx.notify();
                }))
                .test_support()
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .items_center()
                        .child(pill(status_label, status_fg, status_bg))
                        .child(pill(&project_name, p.ink2, p.fill))
                        .when_some(item.source.clone(), |this, source| {
                            this.child(pill(&source, p.muted, p.fill))
                        })
                        .child(div().flex_1())
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(p.muted)
                                .child(date_only(&item.create_time)),
                        )
                        .child(actions),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(relative(1.5))
                        .text_color(p.ink)
                        .child(content_preview),
                );
            if !item.tags.is_empty() {
                card = card.child(
                    h_flex().w_full().gap(px(5.)).flex_wrap().children(
                        item.tags
                            .iter()
                            .map(|tag| pill(format!("#{tag}"), p.muted, p.fill)),
                    ),
                );
            }
            if item.requirement_id.is_some() {
                card = card.child(
                    div()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .child("已关联需求"),
                );
            }
            cards.push(card.into_any_element());
        }

        let body: AnyElement = if cards.is_empty() {
            v_flex()
                .w_full()
                .min_h(px(160.))
                .items_center()
                .justify_center()
                .rounded(px(12.))
                .border_1()
                .border_color(p.line)
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child("当前筛选下没有灵感"),
                )
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap(px(8.))
                .children(cards)
                .into_any_element()
        };

        v_flex()
            .size_full()
            .h_full()
            .id("global-inspirations-scroll")
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .px(px(32.))
                    .pt(px(22.))
                    .pb(px(40.))
                    .gap(px(12.))
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_start()
                            .child(
                                v_flex()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .text_size(px(20.))
                                            .font_weight(FontWeight::BOLD)
                                            .child("灵感"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .text_color(p.muted)
                                            .child(format!("跨项目全局灵感池 · 共 {total} 条")),
                                    ),
                            )
                            .child(
                                Button::new("new-inspiration-button")
                                    .outline()
                                    .small()
                                    .icon(IconName::Plus)
                                    .label("新建灵感")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_inspiration_editor(window, cx, None);
                                    })),
                            ),
                    )
                    .child(tab_row)
                    .child(body),
            )
            .into_any_element()
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let groups: [(&str, Vec<SettingsSection>); 4] = [
            (
                "个人",
                vec![
                    SettingsSection::General,
                    SettingsSection::Appearance,
                    SettingsSection::Storage,
                ],
            ),
            ("项目", vec![SettingsSection::Categories]),
            (
                "集成",
                vec![
                    SettingsSection::Mcp,
                    SettingsSection::VaultPermissions,
                    SettingsSection::DiscoveryRules,
                ],
            ),
            (
                "其他",
                vec![SettingsSection::Updates, SettingsSection::About],
            ),
        ];

        let mut nav = v_flex()
            .w(px(224.))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(p.line)
            .pt(px(18.))
            .pb(px(16.));
        nav = nav.child(
            div()
                .px(px(18.))
                .pb(px(12.))
                .text_size(px(18.))
                .font_weight(FontWeight::BOLD)
                .child("设置"),
        );
        for (group, items) in groups {
            nav = nav.child(
                div()
                    .px(px(18.))
                    .pt(px(10.))
                    .pb(px(4.))
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.muted)
                    .child(group),
            );
            for section in items {
                let active = self.settings_section == section;
                nav = nav.child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-section-{}",
                            section.slug()
                        )))
                        .mx(px(8.))
                        .h(px(30.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .rounded(px(7.))
                        .cursor_pointer()
                        .when(active, |this| {
                            this.bg(p.rail_active)
                                .text_color(p.ink)
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(!active, |this| this.text_color(p.ink2))
                        .when(!active, |this| this.hover(|s| s.bg(p.rail_hover)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings_section = section;
                            cx.notify();
                        }))
                        .child(section.label())
                        .test_support(),
                );
            }
        }

        let section = self.settings_section;
        let mut content = v_flex().w_full().gap(px(14.)).child(
            div()
                .text_size(px(20.))
                .font_weight(FontWeight::BOLD)
                .child(section.label()),
        );

        match section {
            SettingsSection::General => {
                let db_path = FishboneDb::default_database_path()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "—".into());
                content = content.child(settings_card(
                    p,
                    vec![
                        ("应用", "FishBone · Rust 重写版".into()),
                        ("版本", "0.1.0（fishbone-rust）".into()),
                        (
                            "当前项目",
                            self.active_project()
                                .map(|project| project.name.clone())
                                .unwrap_or_else(|| "—".into()),
                        ),
                        ("界面", "GPUI Kit 1.1 · GPUI 0.3".into()),
                        ("数据来源", db_path),
                    ],
                ));
                content = content.child(
                    div().text_size(px(12.)).text_color(p.muted).child("当前版本先复刻了项目、任务、版本、知识库预览/编辑、项目记忆与全局搜索；其余设置将在后续迭代迁移。"),
                );
            }
            SettingsSection::Appearance => {
                content = content.child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .p(px(16.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(p.line)
                        .child(
                            v_flex()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("主题"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(p.muted)
                                        .child("当前为深色 / 浅色主题，旧端默认跟随系统。"),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(
                                    Button::new("settings-light")
                                        .outline()
                                        .small()
                                        .label("浅色")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.dark = false;
                                            sync_native_appearance(false, window, cx);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("settings-dark")
                                        .outline()
                                        .small()
                                        .label("深色")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.dark = true;
                                            sync_native_appearance(true, window, cx);
                                            cx.notify();
                                        })),
                                ),
                        ),
                );
                content =
                    content.child(div().text_size(px(12.)).text_color(p.muted).child(format!(
                        "当前主题：{}（顶部右上角月亮/太阳图标同样可切换）",
                        if self.dark { "深色" } else { "浅色" }
                    )));
            }
            SettingsSection::Storage => {
                let db = self.db.as_ref();
                let db_path = FishboneDb::default_database_path()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "—".into());
                content = content.child(settings_card(
                    p,
                    vec![
                        ("数据库路径", db_path),
                        (
                            "连接状态",
                            if db.is_some() {
                                "已打开（读写）".into()
                            } else {
                                "未打开".into()
                            },
                        ),
                        ("项目", self.projects.len().to_string()),
                        (
                            "当前项目需求 / BUG",
                            format!("{} / {}", self.requirements.len(), self.bugs.len()),
                        ),
                        (
                            "当前项目版本 / 发布记录",
                            format!("{} / {}", self.versions.len(), self.version_builds.len()),
                        ),
                        ("当前项目知识库文档", self.docs.len().to_string()),
                    ],
                ));
                content = content.child(
                    div().text_size(px(12.)).text_color(p.muted)
                        .child("写入开发提示：与旧端共用 fishbone.sqlite；请用 FISHBONE_DB 指向 /tmp 副本做测试。"),
                );
            }
            SettingsSection::About => {
                content = content.child(settings_card(
                    p,
                    vec![
                        ("应用", "FishBone Rust（fishbone-rust）".into()),
                        ("定位", "个人开发者的项目管理桌面工作台".into()),
                        ("界面栈", "GPUI Kit 1.1 / GPUI 0.3".into()),
                        (
                            "许可",
                            "FishBone Non-Commercial License 1.0（非 OSI 开源）".into(),
                        ),
                        ("仓库", "github.com/taokoplay/FishBone".into()),
                    ],
                ));
            }
            SettingsSection::Mcp => {
                let path = mcp_config_path();
                let parsed = std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
                if let Some(config) = parsed {
                    let enabled = config
                        .get("enabled")
                        .and_then(|value| value.as_bool())
                        .unwrap_or(false);
                    let allow_write = config
                        .get("allowWrite")
                        .and_then(|value| value.as_bool())
                        .unwrap_or(false);
                    let http = config.get("http");
                    let http_enabled = http
                        .and_then(|value| value.get("enabled"))
                        .and_then(|value| value.as_bool())
                        .unwrap_or(false);
                    let port = http
                        .and_then(|value| value.get("port"))
                        .and_then(|value| value.as_u64())
                        .unwrap_or(0);
                    let keys = http
                        .and_then(|value| value.get("keys"))
                        .and_then(|value| value.as_array())
                        .cloned()
                        .unwrap_or_default();
                    content = content.child(settings_card(
                        p,
                        vec![
                            ("配置文件".into(), path.display().to_string()),
                            (
                                "MCP 总开关".into(),
                                if enabled { "已启用" } else { "已停用" }.into(),
                            ),
                            (
                                "允许写入".into(),
                                if allow_write {
                                    "是"
                                } else {
                                    "否（只读）"
                                }
                                .into(),
                            ),
                            (
                                "HTTP 服务".into(),
                                if http_enabled {
                                    "已启用"
                                } else {
                                    "已停用"
                                }
                                .into(),
                            ),
                            (
                                "端口".into(),
                                if port > 0 {
                                    port.to_string()
                                } else {
                                    "—".into()
                                },
                            ),
                            (
                                "端点".into(),
                                if port > 0 {
                                    format!("http://127.0.0.1:{port}/mcp")
                                } else {
                                    "—".into()
                                },
                            ),
                            ("凭证".into(), format!("{} 个", keys.len())),
                            (
                                "Rust stdio 模式".into(),
                                "fishbone --mcp-stdio · 11 个 tools（7 只读 + 4 写入）".into(),
                            ),
                            (
                                "Rust HTTP 模式".into(),
                                "fishbone --mcp-http [port] · Bearer（复用 mcp.json keys）".into(),
                            ),
                        ],
                    ));
                    content = content.child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink2)
                            .child("接入凭证（token 已隐藏）"),
                    );
                    let mut key_rows = v_flex().w_full().gap(px(4.));
                    for key in keys {
                        let name = key
                            .get("name")
                            .and_then(|value| value.as_str())
                            .unwrap_or("未命名")
                            .to_string();
                        let profile = key
                            .get("profile")
                            .and_then(|value| value.as_str())
                            .unwrap_or("core")
                            .to_string();
                        let key_write = key
                            .get("allowWrite")
                            .and_then(|value| value.as_bool())
                            .unwrap_or(false);
                        let last_used = key
                            .get("lastUsedAt")
                            .and_then(|value| value.as_str())
                            .unwrap_or("");
                        let created = key
                            .get("createdAt")
                            .and_then(|value| value.as_str())
                            .unwrap_or("");
                        key_rows = key_rows.child(
                            h_flex()
                                .w_full()
                                .px(px(12.))
                                .py(px(8.))
                                .gap(px(8.))
                                .items_center()
                                .rounded(px(8.))
                                .border_1()
                                .border_color(p.line)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(12.5))
                                        .text_color(p.ink)
                                        .truncate()
                                        .child(name),
                                )
                                .child(pill(profile, p.ink2, p.fill))
                                .child(pill(
                                    if key_write { "可写" } else { "只读" },
                                    if key_write { p.high_fg } else { p.muted },
                                    p.fill,
                                ))
                                .child(div().text_size(px(10.5)).text_color(p.muted).child(
                                    if last_used.is_empty() {
                                        format!("创建于 {}", date_only(created))
                                    } else {
                                        format!("最近使用 {}", date_only(last_used))
                                    },
                                )),
                        );
                    }
                    content = content.child(key_rows);
                    content = content.child(div().text_size(px(12.)).text_color(p.muted).child("Rust 重写端支持 --mcp-stdio 与 --mcp-http（Bearer）；GUI 内服务开关、凭证增删与技能管理尚未迁移。"));
                } else {
                    content = content.child(settings_card(
                        p,
                        vec![
                            ("配置文件".into(), path.display().to_string()),
                            ("状态".into(), "未找到旧端 mcp.json".into()),
                        ],
                    ));
                    content = content.child(
                        div()
                            .text_size(px(12.))
                            .text_color(p.muted)
                            .child("MCP 与技能管理尚未迁移。"),
                    );
                }
            }
            SettingsSection::Updates => {
                content = content.child(settings_card(
                    p,
                    vec![
                        ("当前版本".into(), "fishbone-rust 0.1.0".into()),
                        (
                            "旧端对照".into(),
                            "FishBone Electron v0.26.0（数据快照）".into(),
                        ),
                        (
                            "更新通道".into(),
                            "未接入自动更新；暂无应用内下载/安装".into(),
                        ),
                        (
                            "手动更新".into(),
                            "从 GitHub Releases 下载旧端正式包".into(),
                        ),
                    ],
                ));
                content = content.child(
                    h_flex().gap(px(8.)).child(
                        Button::new("open-releases")
                            .outline()
                            .small()
                            .label("打开 GitHub Releases")
                            .on_click(|_, _, cx| {
                                cx.open_url("https://github.com/taokoplay/FishBone/releases");
                            }),
                    ),
                );
                content = content.child(
                    div()
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child("Rust 端尚不支持自动更新、下载安装与更新日志弹窗。"),
                );
            }
            SettingsSection::Categories => {
                content = content.child(
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .items_center()
                        .child(
                            div()
                                .w(px(300.))
                                .child(Input::new(&self.new_category_input)),
                        )
                        .child(
                            Button::new("add-project-category")
                                .primary()
                                .small()
                                .label("添加分类")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let value =
                                        this.new_category_input.read(cx).value().trim().to_string();
                                    if value.is_empty() {
                                        return;
                                    }
                                    let updated = match this.db.as_ref() {
                                        Some(db) => match db.add_project_category(&value) {
                                            Ok(_) => Some(db.categories().unwrap_or_default()),
                                            Err(error) => {
                                                eprintln!("添加项目分类失败: {error}");
                                                None
                                            }
                                        },
                                        None => None,
                                    };
                                    if let Some(list) = updated {
                                        this.categories = list;
                                        this.new_category_input.update(cx, |state, cx| {
                                            state.set_value("", window, cx)
                                        });
                                    }
                                    cx.notify();
                                })),
                        ),
                );
                let mut category_list = v_flex().w_full().gap(px(4.));
                for name in &self.categories {
                    let category = name.clone();
                    category_list =
                        category_list.child(
                            h_flex()
                                .w_full()
                                .h(px(34.))
                                .px(px(12.))
                                .justify_between()
                                .rounded(px(8.))
                                .border_1()
                                .border_color(p.line)
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(p.ink)
                                        .child(category.clone()),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "delete-category-{}",
                                        category
                                    )))
                                    .outline()
                                    .small()
                                    .label("删除")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let updated = match this.db.as_ref() {
                                            Some(db) => match db.delete_project_category(&category)
                                            {
                                                Ok(_) => Some(db.categories().unwrap_or_default()),
                                                Err(error) => {
                                                    eprintln!("删除项目分类失败: {error}");
                                                    None
                                                }
                                            },
                                            None => None,
                                        };
                                        if let Some(list) = updated {
                                            this.categories = list;
                                        }
                                        cx.notify();
                                    })),
                                ),
                        );
                }
                content = content.child(category_list);
                content = content.child(div().text_size(px(12.)).text_color(p.muted).child("分类来自旧端 db_project_categories；删除分类不会修改已有项目的 category 文本。"));
            }
            SettingsSection::VaultPermissions => {
                let perms: Vec<VaultPermission> = self
                    .db
                    .as_ref()
                    .map(|db| db.all_vault_permissions().unwrap_or_default())
                    .unwrap_or_default();
                let current_project_id = self.active_project_id.clone().unwrap_or_default();
                let current_name = self
                    .active_project()
                    .map(|project| project.name.clone())
                    .unwrap_or_else(|| "—".into());
                let current_count = perms
                    .iter()
                    .filter(|perm| perm.project_id == current_project_id)
                    .count();
                content = content.child(settings_card(
                    p,
                    vec![
                        ("当前项目".into(), current_name.clone()),
                        (
                            "当前项目知识库".into(),
                            format!(
                                "{} 篇文档 · {} 个文件夹",
                                self.docs.len(),
                                self.doc_folder_count
                            ),
                        ),
                        ("当前项目显式限制".into(), format!("{current_count} 条")),
                        ("全库显式限制".into(), format!("{} 条", perms.len())),
                        (
                            "作用范围".into(),
                            "仅 MCP 工具入口；桌面端界面与 Obsidian 不受影响".into(),
                        ),
                    ],
                ));
                if perms.is_empty() {
                    content = content.child(
                        v_flex()
                            .w_full()
                            .min_h(px(120.))
                            .items_center()
                            .justify_center()
                            .gap(px(4.))
                            .rounded(px(12.))
                            .border_1()
                            .border_color(p.line)
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(p.ink2)
                                    .child("当前没有显式访问限制"),
                            )
                            .child(div().text_size(px(12.)).text_color(p.muted).child(
                                "MCP 可读写全部知识库内容（仍受 MCP 总开关与凭证 allowWrite 约束）",
                            )),
                    );
                } else {
                    let names: std::collections::HashMap<&str, &str> = self
                        .projects
                        .iter()
                        .map(|project| (project.id.as_str(), project.name.as_str()))
                        .collect();
                    let mut rows = v_flex().w_full().gap(px(4.));
                    for perm in perms {
                        let project_name = names
                            .get(perm.project_id.as_str())
                            .copied()
                            .unwrap_or("未知项目")
                            .to_string();
                        rows = rows.child(
                            h_flex()
                                .w_full()
                                .px(px(12.))
                                .py(px(8.))
                                .gap(px(8.))
                                .items_center()
                                .rounded(px(8.))
                                .border_1()
                                .border_color(p.line)
                                .child(pill(project_name, p.ink2, p.fill))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(12.5))
                                        .text_color(p.ink)
                                        .truncate()
                                        .child(perm.path),
                                )
                                .child(pill(
                                    if perm.kind == "dir" {
                                        "目录"
                                    } else {
                                        "文件"
                                    },
                                    p.muted,
                                    p.fill,
                                ))
                                .when(perm.deny_read, |this| {
                                    this.child(pill("禁止读取", p.type_bug, p.fill))
                                })
                                .when(perm.deny_write, |this| {
                                    this.child(pill("禁止写入", p.high_fg, p.high_bg))
                                }),
                        );
                    }
                    content = content.child(rows);
                }
                content = content.child(div().text_size(px(12.)).text_color(p.muted).child("Rust 端目前只读展示旧端 db_vault_permissions；两把锁的编辑 / 继承规则尚未迁移。"));
            }
            SettingsSection::DiscoveryRules => {
                content = content.child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .p(px(14.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(p.line)
                        .child(
                            h_flex()
                                .gap(px(10.))
                                .items_center()
                                .child(icon(IconName::Github, 24., p.ink2))
                                .child(
                                    v_flex()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_size(px(13.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(p.ink)
                                                .child("GitHub"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(p.muted)
                                                .child("仓库发现规则 · 2 个发现项 · 4 个详情页签"),
                                        ),
                                ),
                        )
                        .child(
                            Button::new("open-discovery-rule-editor")
                                .outline()
                                .small()
                                .icon(IconName::FilePen)
                                .label("编辑规则")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_discovery_rule_editor(cx);
                                })),
                        ),
                );
                content = content.child(settings_card(
                    p,
                    vec![
                        (
                            "发现缓存".into(),
                            format!("{} 条（来自 db_discovery）", self.discovery_items.len()),
                        ),
                        ("当前来源".into(), "GitHub 趋势（旧端缓存）".into()),
                        ("在线抓取".into(), "未接入".into()),
                        (
                            "规则管理".into(),
                            "来源 / 关键词 / 排序规则编辑尚未迁移".into(),
                        ),
                    ],
                ));
                content = content.child(div().text_size(px(12.)).text_color(p.muted).child(
                    "「发现」页当前只展示旧端已缓存的条目；自定义规则、导入规则与自动刷新未迁移。",
                ));
            }
        }

        let content_pane = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .id("settings-scroll")
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .px(px(30.))
                    .pt(px(22.))
                    .pb(px(40.))
                    .gap(px(14.))
                    .child(content),
            );

        h_flex()
            .size_full()
            .h_full()
            .items_start()
            .child(nav)
            .child(content_pane)
            .into_any_element()
    }

    fn render_global_search(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let raw_query = self.global_search.read(cx).value().trim().to_string();
        let query = raw_query.to_lowercase();
        let all_scope = self.global_search_all;
        let project_name = self
            .active_project()
            .map(|project| project.name.clone())
            .unwrap_or_default();
        let project_names: std::collections::HashMap<&str, &str> = self
            .projects
            .iter()
            .map(|project| (project.id.as_str(), project.name.as_str()))
            .collect();
        let scope_tabs = h_flex()
            .gap(px(2.))
            .rounded(px(8.))
            .bg(p.fill)
            .p(px(2.))
            .self_start()
            .children(
                [("current", "当前项目", false), ("all", "全部项目", true)]
                    .into_iter()
                    .map(|(slug, label, value)| {
                        let active = all_scope == value;
                        div()
                            .id(SharedString::from(format!("global-search-scope-{}", slug)))
                            .h(px(26.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .rounded(px(5.))
                            .text_size(px(11.5))
                            .cursor_pointer()
                            .when(active, |this| {
                                this.bg(p.surface)
                                    .text_color(p.ink)
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(!active, |this| this.text_color(p.muted))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.global_search_all = value;
                                cx.notify();
                            }))
                            .child(label)
                            .test_support()
                    }),
            );
        let mut sections: Vec<AnyElement> = Vec::new();
        let mut total = 0usize;

        if !query.is_empty() {
            let matches_text = |text: &str| text.to_lowercase().contains(&query);

            let mut task_matches: Vec<(&TaskItem, TaskKind)> = if all_scope {
                self.cockpit_requirements
                    .iter()
                    .map(|item| (item, TaskKind::Requirement))
                    .chain(self.cockpit_bugs.iter().map(|item| (item, TaskKind::Bug)))
                    .collect()
            } else {
                self.requirements
                    .iter()
                    .map(|item| (item, TaskKind::Requirement))
                    .chain(self.bugs.iter().map(|item| (item, TaskKind::Bug)))
                    .collect()
            };
            task_matches.retain(|(item, _)| {
                matches_text(&item.title)
                    || matches_text(item.description.as_deref().unwrap_or(""))
                    || item.tags.iter().any(|tag| matches_text(tag))
                    || matches_text(item.category.as_deref().unwrap_or(""))
                    || matches_text(item.version.as_deref().unwrap_or(""))
            });
            if !task_matches.is_empty() {
                total += task_matches.len();
                let rows = task_matches
                    .iter()
                    .map(|(item, kind)| {
                        let id = item.id.clone();
                        let kind = *kind;
                        let project_id = item.project_id.clone();
                        let project_label = project_names
                            .get(item.project_id.as_str())
                            .copied()
                            .unwrap_or("")
                            .to_string();
                        h_flex()
                            .id(SharedString::from(format!("global-task-{}", item.id)))
                            .w_full()
                            .px(px(10.))
                            .py(px(8.))
                            .gap(px(10.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(|this| this.bg(p.card))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if all_scope
                                    && this.active_project_id.as_deref()
                                        != Some(project_id.as_str())
                                {
                                    this.select_project(project_id.clone());
                                }
                                this.module = Module::Tasks;
                                this.task_tab = kind;
                                this.open_task_detail_dialog(window, cx, kind, id.clone());
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(11.))
                                    .text_color(if kind == TaskKind::Requirement {
                                        p.type_req
                                    } else {
                                        p.type_bug
                                    })
                                    .child(if kind == TaskKind::Requirement {
                                        "需求"
                                    } else {
                                        "BUG"
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.))
                                    .text_color(p.ink)
                                    .truncate()
                                    .child(item.title.clone()),
                            )
                            .when(all_scope, |this| {
                                this.child(
                                    div()
                                        .flex_none()
                                        .text_size(px(11.))
                                        .text_color(p.muted)
                                        .child(project_label.clone()),
                                )
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(11.5))
                                    .text_color(p.muted)
                                    .child(status_label(kind, &item.status)),
                            )
                            .test_support()
                    })
                    .collect::<Vec<_>>();
                sections.push(
                    v_flex()
                        .w_full()
                        .gap(px(3.))
                        .child(section_label(
                            format!("任务 · {}", task_matches.len()),
                            p.muted,
                        ))
                        .children(rows)
                        .into_any_element(),
                );
            }

            let version_source: &[VersionItem] = if all_scope {
                &self.all_versions
            } else {
                &self.versions
            };
            let version_matches: Vec<&VersionItem> = version_source
                .iter()
                .filter(|version| {
                    matches_text(&version.version)
                        || matches_text(version.notes.as_deref().unwrap_or(""))
                })
                .collect();
            if !version_matches.is_empty() {
                total += version_matches.len();
                let rows = version_matches
                    .iter()
                    .map(|version| {
                        let id = version.id.clone();
                        let project_id = version.project_id.clone();
                        let project_label = project_names
                            .get(version.project_id.as_str())
                            .copied()
                            .unwrap_or("")
                            .to_string();
                        h_flex()
                            .id(SharedString::from(format!("global-version-{}", version.id)))
                            .w_full()
                            .px(px(10.))
                            .py(px(8.))
                            .gap(px(10.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(|this| this.bg(p.card))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if all_scope
                                    && this.active_project_id.as_deref()
                                        != Some(project_id.as_str())
                                {
                                    this.select_project(project_id.clone());
                                }
                                this.module = Module::Versions;
                                this.open_version_editor(window, cx, Some(id.clone()));
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(11.))
                                    .text_color(p.type_ver)
                                    .child("版本"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.))
                                    .text_color(p.ink)
                                    .truncate()
                                    .child(format!("v{}", version.version)),
                            )
                            .when(all_scope, |this| {
                                this.child(
                                    div()
                                        .flex_none()
                                        .text_size(px(11.))
                                        .text_color(p.muted)
                                        .child(project_label.clone()),
                                )
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(11.5))
                                    .text_color(p.muted)
                                    .child(status_label_for(&version.status)),
                            )
                            .test_support()
                    })
                    .collect::<Vec<_>>();
                sections.push(
                    v_flex()
                        .w_full()
                        .gap(px(3.))
                        .child(section_label(
                            format!("版本 · {}", version_matches.len()),
                            p.muted,
                        ))
                        .children(rows)
                        .into_any_element(),
                );
            }

            let inspiration_source: &[InspirationItem] = if all_scope {
                &self.global_inspirations
            } else {
                &self.inspirations
            };
            let inspiration_matches: Vec<&InspirationItem> = inspiration_source
                .iter()
                .filter(|item| {
                    matches_text(&item.content) || item.tags.iter().any(|tag| matches_text(tag))
                })
                .collect();
            if !inspiration_matches.is_empty() {
                total += inspiration_matches.len();
                let rows = inspiration_matches
                    .iter()
                    .map(|item| {
                        let project_id = item.project_id.clone();
                        let project_label = project_names
                            .get(item.project_id.as_str())
                            .copied()
                            .unwrap_or("")
                            .to_string();
                        h_flex()
                            .id(SharedString::from(format!(
                                "global-inspiration-{}",
                                item.id
                            )))
                            .w_full()
                            .px(px(10.))
                            .py(px(8.))
                            .gap(px(10.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(|this| this.bg(p.card))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if all_scope
                                    && !project_id.is_empty()
                                    && this.active_project_id.as_deref()
                                        != Some(project_id.as_str())
                                {
                                    this.select_project(project_id.clone());
                                }
                                this.module = Module::ProjectHome;
                                this.home_tab = HomeTab::Inspiration;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(11.))
                                    .text_color(p.type_ins)
                                    .child("灵感"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.))
                                    .text_color(p.ink)
                                    .truncate()
                                    .child(item.content.clone()),
                            )
                            .when(all_scope, |this| {
                                this.child(
                                    div()
                                        .flex_none()
                                        .text_size(px(11.))
                                        .text_color(p.muted)
                                        .child(project_label.clone()),
                                )
                            })
                            .test_support()
                    })
                    .collect::<Vec<_>>();
                sections.push(
                    v_flex()
                        .w_full()
                        .gap(px(3.))
                        .child(section_label(
                            format!("灵感 · {}", inspiration_matches.len()),
                            p.muted,
                        ))
                        .children(rows)
                        .into_any_element(),
                );
            }

            let doc_matches: Vec<&DocEntry> = self
                .docs
                .iter()
                .filter(|doc| matches_text(&doc.title) || matches_text(&doc.rel_path))
                .collect();
            if !doc_matches.is_empty() {
                total += doc_matches.len();
                let rows = doc_matches
                    .iter()
                    .map(|doc| {
                        let rel = doc.rel_path.clone();
                        h_flex()
                            .id(SharedString::from(format!("global-doc-{}", doc.rel_path)))
                            .w_full()
                            .px(px(10.))
                            .py(px(8.))
                            .gap(px(10.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(|this| this.bg(p.card))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.module = Module::Knowledge;
                                this.open_document(rel.clone(), cx);
                                cx.notify();
                            }))
                            .child(icon(IconName::FileText, 15., p.muted))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.))
                                    .text_color(p.ink)
                                    .truncate()
                                    .child(doc.title.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(doc.rel_path.clone()),
                            )
                            .test_support()
                    })
                    .collect::<Vec<_>>();
                sections.push(
                    v_flex()
                        .w_full()
                        .gap(px(3.))
                        .child(section_label(
                            if all_scope {
                                format!("知识库（当前项目） · {}", doc_matches.len())
                            } else {
                                format!("知识库 · {}", doc_matches.len())
                            },
                            p.muted,
                        ))
                        .children(rows)
                        .into_any_element(),
                );
            }
        }

        let mut body = v_flex()
            .size_full()
            .h_full()
            .id("global-search-scroll")
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .px(px(32.))
                    .pt(px(22.))
                    .pb(px(40.))
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .child("全局搜索"),
                    )
                    .child(div().text_size(px(12.5)).text_color(p.muted).child(if all_scope {
                        "全部项目 · 需求 / BUG / 版本 / 灵感（知识库文档仍限当前项目）".to_string()
                    } else if project_name.is_empty() {
                        "当前项目：—".to_string()
                    } else {
                        format!("当前项目：{project_name} · 需求 / BUG / 版本 / 灵感 / 知识库文档")
                    }))
                    .child(scope_tabs)
                    .child(div().w(px(620.)).child(Input::new(&self.global_search)))
                    .when(!query.is_empty(), |this| {
                        this.child(div().text_size(px(11.5)).text_color(p.muted).child(
                            if total == 0 {
                                format!("没有找到与「{raw_query}」匹配的结果")
                            } else {
                                format!("共 {total} 条结果")
                            },
                        ))
                    })
                    .children(sections),
            );
        body = body.when(query.is_empty(), |this| {
            this.child(
                div()
                    .px(px(32.))
                    .text_size(px(12.5))
                    .text_color(p.muted)
                    .child("输入关键词开始搜索；点击结果可跳转到对应页面。"),
            )
        });
        body.into_any_element()
    }

    fn render_project_content(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.module {
            Module::ProjectHome => self.render_home(cx),
            Module::Tasks => self.render_tasks(cx),
            Module::Versions => self.render_versions(cx),
            Module::Knowledge => self.render_knowledge(cx),
            _ => self.render_global_content(cx),
        }
    }

    // ─────────────────────────── Project home ───────────────────────────

    fn render_home(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(project) = self.active_project() else {
            return div().size_full().into_any_element();
        };
        let p = self.palette();
        let name = project.name.clone();
        let description = if project.description.trim().is_empty() {
            "尚未填写项目简介".to_string()
        } else {
            project.description.clone()
        };

        let hero = h_flex()
            .items_start()
            .justify_between()
            .w_full()
            .pb(px(18.))
            .border_b_1()
            .border_color(p.line)
            .child(
                h_flex()
                    .gap(px(14.))
                    .child(project_avatar(
                        &project.initial(),
                        self.project_icon_paths
                            .get(&project.id)
                            .map(|path| path.as_path()),
                        56.,
                        p,
                    ))
                    .child(
                        v_flex()
                            .min_w_0()
                            .gap(px(5.))
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(name),
                            )
                            .child(
                                div()
                                    .max_w(px(860.))
                                    .text_size(px(13.))
                                    .text_color(p.muted)
                                    .line_clamp(2)
                                    .child(description),
                            ),
                    ),
            );

        let tabs = h_flex()
            .self_start()
            .gap(px(2.))
            .rounded(px(8.))
            .bg(p.fill)
            .p(px(2.))
            .children(HomeTab::ALL.into_iter().map(|tab| {
                let active = self.home_tab == tab;
                div()
                    .id(SharedString::from(format!("home-tab-{}", tab.slug())))
                    .h(px(28.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .rounded(px(6.))
                    .text_size(px(12.5))
                    .cursor_pointer()
                    .when(active, |this| {
                        this.bg(p.surface)
                            .text_color(p.ink)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!active, |this| {
                        this.text_color(p.muted).font_weight(FontWeight::MEDIUM)
                    })
                    .when(!active, |this| this.hover(|s| s.text_color(p.ink2)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.home_tab = tab;
                        cx.notify();
                    }))
                    .child(tab.label())
                    .test_support()
            }));

        let body: AnyElement = match self.home_tab {
            HomeTab::Data => self.render_home_data(cx),
            HomeTab::Inspiration => self.render_inspiration_list(cx),
            HomeTab::Details => self.render_home_details(project, cx),
            HomeTab::Gantt => self.render_gantt(cx),
            HomeTab::Code => self.render_home_code(),
            HomeTab::Memory => self.render_home_memory(project, cx),
        };

        v_flex()
            .size_full()
            .h_full()
            .id("project-home-scroll")
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .px(px(32.))
                    .pt(px(22.))
                    .pb(px(40.))
                    .gap(px(18.))
                    .child(hero)
                    .child(tabs)
                    .child(body),
            )
            .into_any_element()
    }

    fn render_placeholder(&self, title: &str, message: &str) -> AnyElement {
        let p = self.palette();
        v_flex()
            .w_full()
            .min_h(px(240.))
            .items_center()
            .justify_center()
            .gap(px(8.))
            .rounded(px(12.))
            .border_1()
            .border_color(p.line)
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.to_string()),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(p.muted)
                    .child(message.to_string()),
            )
            .into_any_element()
    }

    fn render_gantt(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let today = Local::now().date_naive();
        let (win_start, win_end) = gantt_window(today, self.gantt_range);
        let span_ms = (win_end - win_start).num_days().max(1) as f64;
        let today_date = today;

        let range_tabs = h_flex()
            .gap(px(2.))
            .rounded(px(8.))
            .bg(p.fill)
            .p(px(2.))
            .children(
                [GanttRange::Month, GanttRange::Quarter, GanttRange::Year]
                    .into_iter()
                    .map(|range| {
                        let active = self.gantt_range == range;
                        div()
                            .id(SharedString::from(format!("gantt-range-{}", range.label())))
                            .h(px(24.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .rounded(px(5.))
                            .text_size(px(11.))
                            .cursor_pointer()
                            .when(active, |this| {
                                this.bg(p.surface)
                                    .text_color(p.ink)
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(!active, |this| this.text_color(p.muted))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.gantt_range = range;
                                cx.notify();
                            }))
                            .child(range.label())
                            .test_support()
                    }),
            );

        let header = h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .child(
                v_flex()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("甘特图"),
                    )
                    .child(div().text_size(px(11.5)).text_color(p.muted).child(format!(
                        "{} ~ {} · 按创建时间起算，未闭环的行延伸到今天",
                        win_start, win_end
                    ))),
            )
            .child(range_tabs);

        let mut rows: Vec<AnyElement> = Vec::new();
        let mut push_bar = |label: String,
                            kind_label: &'static str,
                            color: Hsla,
                            start: Option<chrono::NaiveDate>,
                            end: Option<chrono::NaiveDate>| {
            let Some(start) = start else { return };
            let end = end.unwrap_or(today_date);
            let end = end.max(start);
            if start >= win_end || end < win_start {
                return;
            }
            let left_f = ((start - win_start).num_days() as f64 / span_ms).clamp(0.0, 1.0);
            let left = left_f as f32;
            let width_f = (((end - start).num_days() as f64 + 1.0) / span_ms)
                .max(1.0 / span_ms)
                .min((1.0 - left_f).max(0.002));
            let width = width_f as f32;
            rows.push(
                h_flex()
                    .w_full()
                    .h(px(24.))
                    .gap(px(8.))
                    .items_center()
                    .child(
                        div()
                            .w(px(28.))
                            .flex_none()
                            .text_size(px(10.))
                            .text_color(color)
                            .child(kind_label),
                    )
                    .child(
                        div()
                            .w(px(220.))
                            .flex_none()
                            .min_w_0()
                            .text_size(px(11.5))
                            .text_color(p.ink2)
                            .truncate()
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(px(12.))
                            .flex()
                            .items_center()
                            .child(div().w(relative(left.max(0.0))).flex_none().h(px(1.)))
                            .child(
                                div()
                                    .w(relative(width.max(0.002)))
                                    .flex_none()
                                    .h(px(10.))
                                    .rounded(px(5.))
                                    .bg(color),
                            ),
                    )
                    .into_any_element(),
            );
        };

        for version in &self.versions {
            let start = version
                .planned_at
                .as_deref()
                .and_then(parse_date_value)
                .or_else(|| parse_date_value(&version.create_time));
            let end = version.release_at.as_deref().and_then(parse_date_value);
            push_bar(
                format!("v{}", version.version),
                "版本",
                p.type_ver,
                start,
                end,
            );
        }
        for item in &self.requirements {
            let done = item.status == "done";
            let end = if done {
                parse_date_value(&item.update_time)
            } else {
                None
            };
            push_bar(
                item.title.clone(),
                "需求",
                p.type_req,
                parse_date_value(&item.create_time),
                end,
            );
        }
        for item in &self.bugs {
            let verified = item.status == "verified";
            let end = if verified {
                parse_date_value(&item.update_time)
            } else {
                None
            };
            push_bar(
                item.title.clone(),
                "BUG",
                p.type_bug,
                parse_date_value(&item.create_time),
                end,
            );
        }

        let empty = rows.is_empty();
        v_flex()
            .w_full()
            .gap(px(10.))
            .rounded(px(12.))
            .border_1()
            .border_color(p.line)
            .p(px(14.))
            .child(header)
            .when(empty, |this| {
                this.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(p.muted)
                        .child("当前时间窗口内没有可绘制的任务 / 版本。"),
                )
            })
            .when(!empty, |this| {
                this.child(v_flex().w_full().gap(px(1.)).children(rows))
            })
            .into_any_element()
    }

    fn render_home_data(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let o = &self.overview;

        let req_open = o.requirements_open().to_string();
        let bug_open = o.bugs_open().to_string();
        let ins_open = o.inspirations_open().to_string();

        let kpis = h_flex()
            .w_full()
            .items_stretch()
            .gap(px(14.))
            .child(kpi_card(
                "需求",
                req_open,
                format!("共 {} 条", o.requirements_total),
                Some(self.trend.spark7_req.clone()),
                p.type_req,
                p,
            ))
            .child(kpi_card(
                "BUG",
                bug_open,
                format!("共 {} 条", o.bugs_total),
                Some(self.trend.spark7_bug.clone()),
                p.type_bug,
                p,
            ))
            .child(kpi_card(
                "版本",
                o.versions_total.to_string(),
                o.latest_version
                    .as_ref()
                    .map(|v| format!("最新 v{v}"))
                    .unwrap_or_else(|| "尚未创建".into()),
                None,
                p.type_ver,
                p,
            ))
            .child(kpi_card(
                "灵感",
                ins_open,
                format!("共 {} 条", o.inspirations_total),
                Some(self.trend.spark7_ins.clone()),
                p.type_ins,
                p,
            ))
            .child(kpi_card(
                "知识库",
                self.docs.len().to_string(),
                if self
                    .active_project()
                    .and_then(|p| p.vault_root.as_ref())
                    .is_some()
                {
                    format!("{} 个文件夹", self.doc_folder_count)
                } else {
                    "尚未绑定".into()
                },
                None,
                p.ink2,
                p,
            ));

        let range_tabs = h_flex()
            .gap(px(2.))
            .rounded(px(7.))
            .bg(p.fill)
            .p(px(2.))
            .children(
                [(7u32, "7 天"), (14, "14 天"), (30, "30 天"), (90, "90 天")]
                    .into_iter()
                    .map(|(range, label)| {
                        let active = self.trend_range == range;
                        div()
                            .id(SharedString::from(format!("trend-range-{range}")))
                            .h(px(22.))
                            .px(px(9.))
                            .flex()
                            .items_center()
                            .rounded(px(5.))
                            .text_size(px(11.))
                            .cursor_pointer()
                            .when(active, |this| {
                                this.bg(p.surface)
                                    .text_color(p.ink)
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(!active, |this| this.text_color(p.muted))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_trend_range(range);
                                cx.notify();
                            }))
                            .child(label)
                    }),
            );

        let mut created = ChartData::new([
            ("需求", p.type_req),
            ("BUG", p.type_bug),
            ("灵感", p.type_ins),
        ]);
        for day in &self.trend.created {
            created.push(
                day.label.clone(),
                project_trend_caption(&day.key),
                [day.req as f64, day.bug as f64, day.ins as f64],
            );
        }
        let mut completed = ChartData::new([("需求", p.type_req), ("BUG", p.type_bug)]);
        for day in &self.trend.completed {
            completed.push(
                day.label.clone(),
                project_trend_caption(&day.key),
                [day.req as f64, day.bug as f64],
            );
        }
        let charts = h_flex()
            .w_full()
            .items_stretch()
            .gap(px(14.))
            .child(
                TrendChart::new("project-created", "新增趋势", created, p)
                    .tools(range_tabs)
                    .empty_title(format!("最近 {} 天暂无新增", self.trend_range))
                    .empty_hint("新建需求 / BUG 或记录灵感后，这里会画出趋势"),
            )
            .child(
                TrendChart::new("project-completed", "完成趋势", completed, p)
                    .empty_title(format!("最近 {} 天暂无完成", self.trend_range))
                    .empty_hint("需求标记已完成、BUG 标记已验证后，这里会画出趋势"),
            );

        v_flex()
            .w_full()
            .gap(px(18.))
            .child(kpis)
            .child(charts)
            .into_any_element()
    }

    fn render_inspiration_list(&self, _cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let items = &self.inspirations;
        if items.is_empty() {
            return self.render_placeholder("灵感", "当前项目还没有灵感。");
        }
        let cards = items
            .iter()
            .map(|item| {
                let status = match item.status.as_str() {
                    "adopted" => "已采纳",
                    "dropped" => "已放弃",
                    _ => "存储中",
                };
                let date = date_only(&item.create_time);
                v_flex()
                    .w_full()
                    .p(px(16.))
                    .gap(px(8.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(p.line)
                    .bg(p.card)
                    .child(
                        h_flex()
                            .justify_between()
                            .child(pill(status.to_string(), p.ink2, p.fill))
                            .child(div().text_size(px(11.5)).text_color(p.muted).child(date)),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(p.ink)
                            .child(item.content.clone()),
                    )
                    .when(!item.tags.is_empty(), |this| {
                        this.child(
                            h_flex().gap(px(6.)).children(
                                item.tags
                                    .iter()
                                    .map(|tag| pill(format!("#{tag}"), p.muted, p.fill)),
                            ),
                        )
                    })
            })
            .collect::<Vec<_>>();
        v_flex()
            .w_full()
            .gap(px(10.))
            .children(cards)
            .into_any_element()
    }

    fn render_home_code(&self) -> AnyElement {
        let p = self.palette();
        let today = Local::now().date_naive();
        let total_commits: usize = self.repo_stats.iter().map(|repo| repo.commits_90).sum();
        let total_additions: i64 = self.repo_stats.iter().map(|repo| repo.additions).sum();
        let total_deletions: i64 = self.repo_stats.iter().map(|repo| repo.deletions).sum();

        let header = h_flex().w_full().justify_between().items_end().child(
            v_flex()
                .gap(px(3.))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("代码"),
                )
                .child(div().text_size(px(11.5)).text_color(p.muted).child(format!(
                    "已绑定 {} 个仓库 · 近 90 天统计（本机 git 只读）",
                    self.repo_stats.len()
                ))),
        );

        let stat_card = |label: &str, value: String, tone: Hsla| -> AnyElement {
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .p(px(14.))
                .rounded(px(12.))
                .border_1()
                .border_color(p.line)
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink2)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_size(px(24.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(tone)
                        .child(value),
                )
                .into_any_element()
        };
        let summary = h_flex()
            .w_full()
            .gap(px(10.))
            .child(stat_card(
                "近 90 天提交",
                total_commits.to_string(),
                p.type_req,
            ))
            .child(stat_card(
                "新增行",
                format!("+{total_additions}"),
                p.type_ver,
            ))
            .child(stat_card(
                "删除行",
                format!("-{total_deletions}"),
                p.type_bug,
            ))
            .child(stat_card(
                "绑定仓库",
                self.repo_stats.len().to_string(),
                p.ink2,
            ));

        let mut cards: Vec<AnyElement> = Vec::new();
        for repo in &self.repo_stats {
            let name = std::path::Path::new(&repo.path)
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| repo.path.clone());
            let mut card = v_flex()
                .w_full()
                .gap(px(10.))
                .rounded(px(12.))
                .border_1()
                .border_color(p.line)
                .p(px(14.))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_start()
                        .child(
                            v_flex()
                                .gap(px(2.))
                                .child(
                                    h_flex()
                                        .gap(px(8.))
                                        .items_center()
                                        .child(icon(IconName::Folder, 16., p.muted))
                                        .child(
                                            div()
                                                .text_size(px(13.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(name),
                                        )
                                        .when(!repo.branch.is_empty(), |this| {
                                            this.child(pill(&repo.branch, p.ink2, p.fill))
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(p.muted)
                                        .child(repo.path.clone()),
                                ),
                        )
                        .when(repo.error.is_none(), |this| {
                            this.child(
                                v_flex()
                                    .items_end()
                                    .gap(px(2.))
                                    .child(div().text_size(px(11.5)).text_color(p.ink2).child(
                                        format!("最近提交 {}", date_only(&repo.last_commit)),
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(p.muted)
                                            .child(format!("总提交 {}", repo.total_commits)),
                                    ),
                            )
                        }),
                );

            if let Some(error) = &repo.error {
                card = card.child(
                    v_flex()
                        .w_full()
                        .rounded(px(8.))
                        .bg(p.fill)
                        .p(px(10.))
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(p.ink2)
                                .child(error.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(p.muted)
                                .child("未读取到 Git 统计"),
                        ),
                );
            } else {
                card = card.child(
                    h_flex()
                        .gap(px(16.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(p.ink2)
                                .child(format!("近 90 天 {} 次提交", repo.commits_90)),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(p.type_ver)
                                .child(format!("+{}", repo.additions)),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(p.type_bug)
                                .child(format!("-{}", repo.deletions)),
                        ),
                );

                let counts: std::collections::HashMap<&str, usize> = repo
                    .daily
                    .iter()
                    .map(|(date, count)| (date.as_str(), *count))
                    .collect();
                let mut weeks: Vec<AnyElement> = Vec::new();
                let start = today - chrono::Duration::days(89);
                for week in 0..13 {
                    let mut cells: Vec<AnyElement> = Vec::new();
                    for weekday in 0..7 {
                        let date = start + chrono::Duration::days(week * 7 + weekday);
                        if date > today {
                            cells.push(div().size(px(9.)).into_any_element());
                        } else {
                            let key = date.format("%Y-%m-%d").to_string();
                            let count = counts.get(key.as_str()).copied().unwrap_or(0);
                            let mut cell = div().size(px(9.)).rounded(px(2.)).bg(if count == 0 {
                                p.fill
                            } else {
                                p.type_req
                            });
                            if count == 1 {
                                cell = cell.opacity(0.35);
                            } else if count == 2 {
                                cell = cell.opacity(0.6);
                            }
                            cells.push(cell.into_any_element());
                        }
                    }
                    weeks.push(v_flex().gap(px(2.)).children(cells).into_any_element());
                }
                card = card.child(
                    v_flex()
                        .w_full()
                        .gap(px(4.))
                        .child(h_flex().gap(px(2.)).children(weeks))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(p.muted)
                                .child("90 天提交热力：每格 = 一天，颜色越深提交越多"),
                        ),
                );
            }
            cards.push(card.into_any_element());
        }

        let body: AnyElement = if cards.is_empty() {
            v_flex()
                .w_full()
                .min_h(px(160.))
                .items_center()
                .justify_center()
                .gap(px(6.))
                .rounded(px(12.))
                .border_1()
                .border_color(p.line)
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child("当前项目还没有绑定 Git 仓库"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child("在旧端项目设置里绑定仓库后，这里会显示提交与增删行统计"),
                )
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap(px(10.))
                .children(cards)
                .into_any_element()
        };

        v_flex()
            .w_full()
            .gap(px(12.))
            .child(header)
            .child(summary)
            .child(body)
            .into_any_element()
    }

    fn render_home_memory(&self, project: &Project, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let memory = project.memory.clone();
        let editing = self.memory_editing;

        let header = h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .child(
                v_flex()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink)
                            .child("项目记忆"),
                    )
                    .child(div().text_size(px(12.)).text_color(p.muted).child(
                        "每个项目独立的 Markdown 约定，可写代码规范、协作约定或知识库索引。",
                    )),
            )
            .child(if editing {
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("cancel-memory")
                            .outline()
                            .small()
                            .label("取消")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.memory_editing = false;
                                this.memory_editor = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("save-memory")
                            .primary()
                            .small()
                            .label("保存")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_project_memory(cx);
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            } else {
                Button::new("edit-memory")
                    .outline()
                    .small()
                    .icon(IconName::FilePen)
                    .label("编辑")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let Some(project) = this.active_project() else {
                            return;
                        };
                        let content = project.memory.clone();
                        let editor =
                            cx.new(|cx| TextareaState::new(window, cx).default_value(content));
                        this.memory_editor = Some(editor);
                        this.memory_editing = true;
                        cx.notify();
                    }))
                    .into_any_element()
            });

        let body: AnyElement = if editing {
            if let Some(editor) = self.memory_editor.clone() {
                v_flex()
                    .w_full()
                    .gap(px(8.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(p.line)
                    .p(px(10.))
                    .child(Textarea::new(&editor).h(px(360.)))
                    .into_any_element()
            } else {
                div().into_any_element()
            }
        } else if memory.trim().is_empty() {
            v_flex()
                .w_full()
                .min_h(px(160.))
                .items_center()
                .justify_center()
                .gap(px(6.))
                .rounded(px(12.))
                .border_1()
                .border_color(p.line)
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child("还没有项目记忆"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child("点击右上角「编辑」写一段 Markdown 约定"),
                )
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .rounded(px(12.))
                .border_1()
                .border_color(p.line)
                .p(px(16.))
                .child(TextView::markdown("project-memory-preview", memory).selectable(true))
                .into_any_element()
        };

        v_flex()
            .w_full()
            .gap(px(12.))
            .child(header)
            .child(body)
            .into_any_element()
    }

    fn save_project_memory(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.memory_editor.as_ref() else {
            return;
        };
        let content = editor.read(cx).value().to_string();
        let Some(project_id) = self.active_project_id.clone() else {
            return;
        };
        let Some(db) = self.db.as_ref() else { return };
        if let Err(error) = db.update_project_memory(&project_id, &content) {
            eprintln!("保存项目记忆失败: {error}");
            return;
        }
        self.projects = db.projects().unwrap_or_default();
        self.memory_editing = false;
        self.memory_editor = None;
    }

    fn render_home_details(&self, project: &Project, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let edit_id = project.id.clone();
        let mut rows: Vec<(&str, String)> = vec![
            ("名称", project.name.clone()),
            (
                "简介",
                if project.description.is_empty() {
                    "—".into()
                } else {
                    project.description.clone()
                },
            ),
            (
                "目录",
                project.directory.clone().unwrap_or_else(|| "—".into()),
            ),
            (
                "分类",
                if project.category.is_empty() {
                    "—".into()
                } else {
                    project.category.clone()
                },
            ),
            (
                "支持设备",
                if project.types.is_empty() {
                    "—".into()
                } else {
                    project.types.join("、")
                },
            ),
            (
                "支持语言",
                if project.languages.is_empty() {
                    "—".into()
                } else {
                    project.languages.join("、")
                },
            ),
            (
                "知识库",
                project.vault_root.clone().unwrap_or_else(|| "—".into()),
            ),
            ("创建时间", date_time_short(&project.create_time)),
            ("更新时间", date_time_short(&project.update_time)),
        ];
        let mut col = v_flex()
            .w_full()
            .rounded(px(12.))
            .border_1()
            .border_color(p.line)
            .overflow_hidden();
        for (index, (label, value)) in rows.drain(..).enumerate() {
            col = col.child(
                h_flex()
                    .w_full()
                    .px(px(16.))
                    .py(px(11.))
                    .gap(px(16.))
                    .when(index > 0, |this| this.border_t_1().border_color(p.line))
                    .child(
                        div()
                            .w(px(92.))
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(p.muted)
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.5))
                            .text_color(p.ink2)
                            .child(value),
                    ),
            );
        }
        v_flex()
            .w_full()
            .gap(px(12.))
            .child(
                h_flex().w_full().justify_end().child(
                    Button::new("edit-project-button")
                        .outline()
                        .small()
                        .icon(IconName::FilePen)
                        .label("编辑项目")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_project_editor(window, cx, Some(edit_id.clone()));
                        })),
                ),
            )
            .child(col)
            .into_any_element()
    }

    // ─────────────────────────── Project editor ───────────────────────────

    fn open_project_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        editing_id: Option<String>,
    ) {
        let editing = editing_id
            .as_deref()
            .and_then(|id| self.projects.iter().find(|project| project.id == id))
            .cloned();
        let is_edit = editing.is_some();
        let palette = self.palette();

        let name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .map(|project| project.name.clone())
                        .unwrap_or_default(),
                )
                .placeholder("项目名称（必填）")
        });
        let description_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .map(|project| project.description.clone())
                        .unwrap_or_default(),
                )
                .placeholder("项目简介")
        });
        let category_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .map(|project| project.category.clone())
                        .unwrap_or_default(),
                )
                .placeholder("分类，例如 TaokoPlay")
        });
        let directory_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .and_then(|p| p.directory.clone())
                        .unwrap_or_default(),
                )
                .placeholder("项目目录（本机路径）")
        });
        let types_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .map(|project| project.types.join(", "))
                        .unwrap_or_default(),
                )
                .placeholder("支持设备，逗号分隔：iOS, Web, Mac 桌面端")
        });
        let languages_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .map(|project| project.languages.join(", "))
                        .unwrap_or_default(),
                )
                .placeholder("支持语言，逗号分隔：zh-Hans, en-US")
        });
        let vault_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .and_then(|p| p.vault_root.clone())
                        .unwrap_or_default(),
                )
                .placeholder("Obsidian Vault 目录（可选）")
        });
        let icon_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("项目图标图片路径（本地 png / jpg / webp，可选）")
        });
        let app_handle = cx.entity();
        let dialog_title = if is_edit {
            "编辑项目"
        } else {
            "新建项目"
        };
        let submit_label = if is_edit { "保存" } else { "创建" };
        let editing_name = editing
            .as_ref()
            .map(|project| project.name.clone())
            .unwrap_or_default();

        window.open_dialog(cx, move |dialog, _, _| {
            let app = app_handle.clone();
            let editing_id = editing_id.clone();
            let name = name_input.clone();
            let description = description_input.clone();
            let category = category_input.clone();
            let directory = directory_input.clone();
            let types = types_input.clone();
            let languages = languages_input.clone();
            let vault = vault_input.clone();
            let icon = icon_input.clone();
            let label = |text: &'static str| div().text_size(px(12.)).text_color(palette.muted).child(text);
            let _ = label;

            dialog
                .w(px(560.))
                .title(dialog_title)
                .child(
                    v_flex()
                        .gap(px(10.))
                        .child(div().text_size(px(12.)).text_color(palette.muted).child("名称"))
                        .child(Input::new(&name_input))
                        .child(div().text_size(px(12.)).text_color(palette.muted).child("简介"))
                        .child(Textarea::new(&description_input).h(px(80.)))
                        .child(
                            h_flex()
                                .gap(px(10.))
                                .items_start()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap(px(4.))
                                        .child(div().text_size(px(12.)).text_color(palette.muted).child("分类"))
                                        .child(Input::new(&category_input)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap(px(4.))
                                        .child(div().text_size(px(12.)).text_color(palette.muted).child("项目目录"))
                                        .child(Input::new(&directory_input)),
                                ),
                        )
                        .child(div().text_size(px(12.)).text_color(palette.muted).child("支持设备（逗号分隔）"))
                        .child(Input::new(&types_input))
                        .child(div().text_size(px(12.)).text_color(palette.muted).child("支持语言（逗号分隔）"))
                        .child(Input::new(&languages_input))
                        .child(div().text_size(px(12.)).text_color(palette.muted).child("Obsidian Vault（可选）"))
                        .child(Input::new(&vault_input))
                        .child(div().text_size(px(12.)).text_color(palette.muted).child("项目图标（本地图片路径，可选；留空保持原图标）"))
                        .child(Input::new(&icon_input)),
                )
                .footer(
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .justify_between()
                        .child(
                            h_flex().gap(px(8.)).when(is_edit, |this| {
                                let delete_app = app_handle.clone();
                                let delete_id = editing_id.clone().unwrap_or_default();
                                let delete_name = editing_name.clone();
                                this.child(
                                    Button::new("delete-project-button")
                                        .outline()
                                        .danger()
                                        .small()
                                        .label("删除项目")
                                        .on_click(move |_, window, cx| {
                                            let app = delete_app.clone();
                                            let id = delete_id.clone();
                                            let name = delete_name.clone();
                                            window.open_alert_dialog(cx, move |alert, _, _| {
                                                let app = app.clone();
                                                let id = id.clone();
                                                alert
                                                    .title("删除项目")
                                                    .description(format!("「{name}」及其全部需求、BUG、版本与发布记录都会被删除，此操作不可恢复。灵感会保留并退回全局池。"))
                                                    .show_cancel(true)
                                                    .cancel_text("取消")
                                                    .ok_text("删除")
                                                    .ok_variant(ButtonVariant::Danger)
                                                    .on_ok(move |_, window, cx| {
                                                        app.update(cx, |this, cx| {
                                                            this.delete_project_by_id(&id);
                                                            cx.notify();
                                                        });
                                                        window.close_dialog(cx);
                                                        window.close_dialog(cx);
                                                        true
                                                    })
                                            });
                                        }),
                                )
                            }),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(
                                    Button::new("cancel-project")
                                        .outline()
                                        .label("取消")
                                        .on_click(|_, window, cx| window.close_dialog(cx)),
                                )
                                .child(
                                    Button::new("save-project")
                                        .primary()
                                        .label(submit_label)
                                        .on_click(move |_, window, cx| {
                                            let name_text = name.read(cx).value().trim().to_string();
                                            if name_text.is_empty() {
                                                return;
                                            }
                                            let draft = NewProject {
                                                name: name_text,
                                                description: description.read(cx).value().to_string(),
                                                category: category.read(cx).value().to_string(),
                                                directory: Some(directory.read(cx).value().to_string()),
                                                types: parse_tags(&types.read(cx).value().to_string()),
                                                languages: parse_tags(&languages.read(cx).value().to_string()),
                                                vault_root: Some(vault.read(cx).value().to_string()),
                                            };
                                            let icon_path = icon.read(cx).value().trim().to_string();
                                            app.update(cx, |this, cx| {
                                                this.submit_project_editor(
                                                    editing_id.clone(),
                                                    &draft,
                                                    if icon_path.is_empty() { None } else { Some(icon_path.as_str()) },
                                                );
                                                cx.notify();
                                            });
                                            window.close_dialog(cx);
                                        }),
                                ),
                        ),
                )
        });
    }

    fn submit_project_editor(
        &mut self,
        editing_id: Option<String>,
        draft: &NewProject,
        icon_path: Option<&str>,
    ) {
        let result = {
            let Some(db) = self.db.as_ref() else { return };
            match editing_id.as_deref() {
                Some(id) => db.update_project_basics(id, draft).map(|_| id.to_string()),
                None => db.create_project(draft),
            }
        };
        match result {
            Ok(id) => {
                if let Some(path) = icon_path.filter(|path| !path.trim().is_empty()) {
                    self.apply_project_icon(&id, path);
                }
                self.projects = self
                    .db
                    .as_ref()
                    .map(|db| db.projects().unwrap_or_default())
                    .unwrap_or_default();
                self.project_icon_paths = materialize_project_icons(&self.projects);
                if let Some(project) = self.projects.iter().find(|project| project.id == id) {
                    self.active_project_id = Some(project.id.clone());
                    self.module = Module::ProjectHome;
                    self.home_tab = HomeTab::Details;
                    self.task_tab = TaskKind::Requirement;
                    self.reload_project();
                }
            }
            Err(error) => {
                eprintln!("保存项目失败: {error}");
            }
        }
    }

    /// Read a local image path, encode it as a data URL and persist it as the project icon.
    fn apply_project_icon(&mut self, project_id: &str, path: &str) {
        use base64::Engine as _;
        let path = path.trim();
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("读取项目图标失败：{path}");
            return;
        };
        let extension = std::path::Path::new(path)
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("png")
            .to_lowercase();
        let mime = match extension.as_str() {
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "svg" => "image/svg+xml",
            "gif" => "image/gif",
            _ => "image/png",
        };
        let data_url = format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        );
        let Some(db) = self.db.as_ref() else { return };
        if let Err(error) = db.update_project_icon(project_id, Some(&data_url)) {
            eprintln!("保存项目图标失败: {error}");
        }
    }

    fn delete_project_by_id(&mut self, id: &str) {
        let Some(db) = self.db.as_ref() else { return };
        if let Err(error) = db.delete_project(id) {
            eprintln!("删除项目失败: {error}");
            return;
        }
        self.projects = db.projects().unwrap_or_default();
        self.global_inspirations = db.all_inspirations().unwrap_or_default();
        self.cockpit_requirements = db.all_requirements().unwrap_or_default();
        self.cockpit_bugs = db.all_bugs().unwrap_or_default();
        if self.active_project_id.as_deref() == Some(id) {
            if let Some(next) = self.projects.first().map(|project| project.id.clone()) {
                self.select_project(next);
            } else {
                self.active_project_id = None;
                self.module = Module::ProjectHome;
                self.selected_doc = None;
                self.doc_content = None;
                self.doc_backlinks.clear();
                self.reload_project();
            }
        }
    }

    // ─────────────────────────── Task list ───────────────────────────

    fn render_tasks(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let showing_req = self.task_tab == TaskKind::Requirement;
        let items = if showing_req {
            &self.requirements
        } else {
            &self.bugs
        };
        let query = self.task_search.read(cx).value().trim().to_lowercase();
        let total_count = items.len();

        let active_filters = &self.task_filters;
        let related_requirement_ids: std::collections::HashSet<&str> = self
            .inspirations
            .iter()
            .filter_map(|inspiration| inspiration.requirement_id.as_deref())
            .collect();
        let mut filtered: Vec<&TaskItem> = items
            .iter()
            .filter(|item| {
                if active_filters.related_inspiration
                    && !related_requirement_ids.contains(item.id.as_str())
                {
                    return false;
                }
                if let Some(status) = active_filters.status.as_deref() {
                    if item.status != status {
                        return false;
                    }
                }
                if let Some(category) = active_filters.category.as_deref() {
                    if item.category.as_deref() != Some(category) {
                        return false;
                    }
                }
                if let Some(tag) = active_filters.tag.as_deref() {
                    if !item.tags.iter().any(|item_tag| item_tag == tag) {
                        return false;
                    }
                }
                if let Some(version) = active_filters.version.as_deref() {
                    if item.version.as_deref() != Some(version) {
                        return false;
                    }
                }
                if query.is_empty() {
                    return true;
                }
                item.title.to_lowercase().contains(&query)
                    || item
                        .description
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&query)
                    || item
                        .tags
                        .iter()
                        .any(|tag| tag.to_lowercase().contains(&query))
                    || item
                        .category
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&query)
                    || item
                        .version
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&query)
            })
            .collect();
        match self.task_sort {
            TaskSort::CreatedDesc => filtered
                .sort_by(|a, b| sort_time_key(&b.create_time).cmp(&sort_time_key(&a.create_time))),
            TaskSort::UpdatedDesc => filtered
                .sort_by(|a, b| sort_time_key(&b.update_time).cmp(&sort_time_key(&a.update_time))),
            TaskSort::TitleAsc => {
                filtered.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            }
        }
        let filtered = filtered;

        let tabs = h_flex()
            .gap(px(2.))
            .rounded(px(8.))
            .bg(p.fill)
            .p(px(2.))
            .child(self.task_tab_button(
                TaskKind::Requirement,
                format!("需求 {}", self.requirements.len()),
                cx,
            ))
            .child(self.task_tab_button(TaskKind::Bug, format!("BUG {}", self.bugs.len()), cx));

        let top_row = h_flex().w_full().justify_between().child(tabs).child(
            Button::new("new-task-button")
                .outline()
                .small()
                .icon(IconName::Plus)
                .label(if showing_req {
                    "新建需求"
                } else {
                    "新建 BUG"
                })
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_new_task_dialog(window, cx);
                })),
        );

        let header_row = h_flex()
            .w_full()
            .px(px(10.))
            .h(px(36.))
            .items_center()
            .gap(px(12.))
            .text_size(px(12.))
            .text_color(p.muted)
            .child(div().flex_1().min_w_0().child("标题"))
            .child(div().w(px(104.)).flex_none().child("状态"))
            .child(div().w(px(104.)).flex_none().child("创建时间"))
            .child(div().w(px(104.)).flex_none().child("更新时间"))
            .child(div().w(px(22.)).flex_none());

        let rows = filtered
            .iter()
            .map(|item| {
                let id = item.id.clone();
                let kind = item.kind.unwrap_or(TaskKind::Requirement);
                div()
                    .id(SharedString::from(format!("task-row-wrapper-{}", item.id)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_task_detail_dialog(window, cx, kind, id.clone());
                    }))
                    .child(task_row(item, p))
                    .test_support()
                    .into_any_element()
            })
            .collect::<Vec<_>>();

        let status_choices: Vec<(Option<String>, String)> =
            std::iter::once((None, "全部状态".to_string()))
                .chain(
                    status_options(self.task_tab)
                        .iter()
                        .map(|(value, label)| (Some((*value).to_string()), (*label).to_string())),
                )
                .collect();
        let mut category_values: Vec<String> = items
            .iter()
            .filter_map(|item| item.category.clone())
            .filter(|category| !category.trim().is_empty())
            .collect();
        category_values.sort();
        category_values.dedup();
        let category_choices: Vec<(Option<String>, String)> =
            std::iter::once((None, "全部分类".to_string()))
                .chain(
                    category_values
                        .into_iter()
                        .map(|category| (Some(category.clone()), category)),
                )
                .collect();
        let filters_are_active = !self.task_filters.is_empty();
        let mut version_values: Vec<String> = items
            .iter()
            .filter_map(|item| item.version.clone())
            .filter(|version| !version.trim().is_empty())
            .collect();
        version_values.sort_by(|a, b| fishbone_core::compare_version_numbers(b, a));
        version_values.dedup();
        let version_choices: Vec<(Option<String>, String)> =
            std::iter::once((None, "全部版本".to_string()))
                .chain(
                    version_values
                        .into_iter()
                        .map(|version| (Some(version.clone()), format!("v{version}"))),
                )
                .collect();

        let filter_row = h_flex()
            .w_full()
            .gap(px(5.))
            .items_center()
            .flex_wrap()
            .child(div().text_size(px(11.5)).text_color(p.muted).child("状态"))
            .children(status_choices.into_iter().map(|(value, label)| {
                let active = self.task_filters.status.as_deref() == value.as_deref();
                let value_for_click = value.clone();
                div()
                    .id(SharedString::from(format!(
                        "task-status-filter-{}",
                        value.as_deref().unwrap_or("all")
                    )))
                    .h(px(24.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .text_size(px(11.))
                    .cursor_pointer()
                    .when(active, |this| {
                        this.bg(p.ink)
                            .text_color(p.surface)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!active, |this| this.bg(p.fill).text_color(p.ink2))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.task_filters.status = value_for_click.clone();
                        cx.notify();
                    }))
                    .child(label)
                    .test_support()
            }))
            .child(div().w(px(12.)))
            .child(div().text_size(px(11.5)).text_color(p.muted).child("分类"))
            .children(category_choices.into_iter().map(|(value, label)| {
                let active = self.task_filters.category.as_deref() == value.as_deref();
                let value_for_click = value.clone();
                div()
                    .id(SharedString::from(format!(
                        "task-category-filter-{}",
                        value.as_deref().unwrap_or("all")
                    )))
                    .h(px(24.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .text_size(px(11.))
                    .cursor_pointer()
                    .when(active, |this| {
                        this.bg(p.ink)
                            .text_color(p.surface)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!active, |this| this.bg(p.fill).text_color(p.ink2))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.task_filters.category = value_for_click.clone();
                        cx.notify();
                    }))
                    .child(label)
                    .test_support()
            }))
            .child(div().w(px(12.)))
            .child({
                let active = self.task_filters.related_inspiration;
                div()
                    .id("task-related-filter")
                    .h(px(24.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .text_size(px(11.))
                    .cursor_pointer()
                    .when(active, |this| {
                        this.bg(p.ink)
                            .text_color(p.surface)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!active, |this| this.bg(p.fill).text_color(p.ink2))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.task_filters.related_inspiration =
                            !this.task_filters.related_inspiration;
                        cx.notify();
                    }))
                    .child("关联灵感")
                    .test_support()
            });

        let version_filter_row = h_flex()
            .w_full()
            .gap(px(5.))
            .items_center()
            .flex_wrap()
            .child(div().text_size(px(11.5)).text_color(p.muted).child("版本"))
            .children(version_choices.into_iter().map(|(value, label)| {
                let active = self.task_filters.version.as_deref() == value.as_deref();
                let value_for_click = value.clone();
                div()
                    .id(SharedString::from(format!(
                        "task-version-filter-{}",
                        value.as_deref().unwrap_or("all")
                    )))
                    .h(px(24.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .text_size(px(11.))
                    .cursor_pointer()
                    .when(active, |this| {
                        this.bg(p.ink)
                            .text_color(p.surface)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!active, |this| this.bg(p.fill).text_color(p.ink2))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.task_filters.version = value_for_click.clone();
                        cx.notify();
                    }))
                    .child(label)
                    .test_support()
            }));

        v_flex()
            .size_full()
            .h_full()
            .id("tasks-scroll")
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .px(px(32.))
                    .pt(px(22.))
                    .pb(px(40.))
                    .gap(px(14.))
                    .child(top_row)
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(10.))
                            .items_center()
                            .child(
                                div()
                                    .w(px(300.))
                                    .flex_none()
                                    .child(Input::new(&self.task_search)),
                            )
                            .child(
                                h_flex()
                                    .gap(px(2.))
                                    .rounded(px(8.))
                                    .bg(p.fill)
                                    .p(px(2.))
                                    .children(TaskSort::ALL.into_iter().map(|sort| {
                                        let active = self.task_sort == sort;
                                        div()
                                            .id(SharedString::from(format!(
                                                "task-sort-{}",
                                                sort.slug()
                                            )))
                                            .h(px(24.))
                                            .px(px(9.))
                                            .flex()
                                            .items_center()
                                            .rounded(px(5.))
                                            .text_size(px(11.))
                                            .cursor_pointer()
                                            .when(active, |this| {
                                                this.bg(p.surface)
                                                    .text_color(p.ink)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                            })
                                            .when(!active, |this| this.text_color(p.muted))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.task_sort = sort;
                                                cx.notify();
                                            }))
                                            .child(sort.label())
                                            .test_support()
                                    })),
                            )
                            .child(div().flex_1())
                            .child(div().text_size(px(11.5)).text_color(p.muted).child(
                                if query.is_empty() && !filters_are_active {
                                    format!("共 {total_count} 条")
                                } else {
                                    format!("匹配 {} / 共 {total_count} 条", filtered.len())
                                },
                            ))
                            .child(
                                Button::new("clear-task-filter")
                                    .outline()
                                    .small()
                                    .label("清空筛选")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.task_search.update(cx, |state, cx| {
                                            state.set_value("", window, cx)
                                        });
                                        this.task_sort = TaskSort::CreatedDesc;
                                        this.task_filters = TaskFilters::default();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(filter_row)
                    .child(version_filter_row)
                    .child(header_row)
                    .child(v_flex().w_full().gap(px(2.)).children(rows)),
            )
            .into_any_element()
    }

    fn open_task_detail_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        kind: TaskKind,
        id: String,
    ) {
        let item = match kind {
            TaskKind::Requirement => self.requirements.iter().find(|item| item.id == id),
            TaskKind::Bug => self.bugs.iter().find(|item| item.id == id),
        }
        .cloned();
        let Some(item) = item else { return };
        let source = item.source.clone().unwrap_or_default();
        let attachments: Vec<TaskAttachment> = self
            .db
            .as_ref()
            .map(|db| db.task_attachments(kind, &id).unwrap_or_default())
            .unwrap_or_default();

        let level = if kind == TaskKind::Requirement {
            item.priority.clone().unwrap_or_else(|| "P2".into())
        } else {
            item.severity.clone().unwrap_or_else(|| "major".into())
        };
        let status = item.status.clone();
        let category = item.category.clone().unwrap_or_default();
        let tags = item.tags.clone();
        let created = date_time_short(&item.create_time);
        let updated = date_time_short(&item.update_time);

        let title_input =
            cx.new(|cx| InputState::new(window, cx).default_value(item.title.clone()));
        let description_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .default_value(item.description.clone().unwrap_or_default())
                .placeholder("描述（可选）")
        });
        let category_input =
            cx.new(|cx| InputState::new(window, cx).default_value(category.clone()));
        let tags_input = cx.new(|cx| InputState::new(window, cx).default_value(tags.join(", ")));
        let level_labels: Vec<&'static str> =
            level_rows(kind).iter().map(|(_, label)| *label).collect();
        let level_start = level_index(kind, &level);
        let level_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(level_labels),
                Some(gpui_kit::component::IndexPath::default().row(level_start)),
                window,
                cx,
            )
        });
        let app_handle = cx.entity();
        let id_owned = id.clone();
        let is_req = kind == TaskKind::Requirement;
        let dialog_title = if is_req { "需求详情" } else { "BUG 详情" };
        let palette = self.palette();

        window.open_dialog(cx, move |dialog, _, _| {
            let app_save = app_handle.clone();
            let app_cancel = app_handle.clone();
            let app_delete = app_handle.clone();
            let title_save = title_input.clone();
            let description_save = description_input.clone();
            let id_save = id_owned.clone();
            let id_delete = id_owned.clone();
            let level_save = level.clone();
            let status_save = status.clone();
            let level_select_save = level_select.clone();
            let category_input_save = category_input.clone();
            let tags_input_save = tags_input.clone();
            let source_view = source.clone();
            let attachments_view = attachments.clone();

            let mut attachment_cards = h_flex().w_full().flex_wrap().gap(px(8.));
            for attachment in &attachments_view {
                let full_path = app_support_dir().join("attachments").join(&attachment.path);
                let preview: AnyElement = if attachment.kind == "image" && full_path.exists() {
                    img(full_path)
                        .w(px(92.))
                        .h(px(64.))
                        .object_fit(ObjectFit::Cover)
                        .into_any_element()
                } else {
                    v_flex()
                        .w(px(92.))
                        .h(px(64.))
                        .items_center()
                        .justify_center()
                        .bg(palette.fill)
                        .child(icon(IconName::FileText, 20., palette.muted))
                        .into_any_element()
                };
                attachment_cards = attachment_cards.child(
                    v_flex()
                        .w(px(150.))
                        .gap(px(3.))
                        .child(
                            div()
                                .w_full()
                                .h(px(64.))
                                .rounded(px(6.))
                                .overflow_hidden()
                                .bg(palette.fill)
                                .child(preview),
                        )
                        .child(
                            div()
                                .w_full()
                                .text_size(px(10.5))
                                .text_color(palette.ink2)
                                .truncate()
                                .child(attachment.name.clone()),
                        )
                        .child(div().text_size(px(10.)).text_color(palette.muted).child(
                            fishbone_core::vault::format_bytes(attachment.size.max(0) as u64),
                        )),
                );
            }

            let mut status_buttons = h_flex().gap(px(5.)).flex_wrap();
            for (value, label) in status_options(kind) {
                let app = app_handle.clone();
                let id_status = id_owned.clone();
                let value = *value;
                status_buttons = status_buttons.child(
                    Button::new(SharedString::from(format!("task-status-{}", value)))
                        .small()
                        .outline()
                        .label(*label)
                        .on_click(move |_, window, cx| {
                            app.update(cx, |this, cx| {
                                this.set_task_status(kind, &id_status, value);
                                cx.notify();
                            });
                            window.close_dialog(cx);
                        }),
                );
            }

            dialog
                .w(px(620.))
                .title(dialog_title)
                .child(
                    v_flex()
                        .gap(px(10.))
                        .child(
                            h_flex()
                                .gap(px(10.))
                                .text_size(px(11.5))
                                .text_color(palette.muted)
                                .child(format!("创建 {created}"))
                                .child("·")
                                .child(format!("更新 {updated}")),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("标题"),
                        )
                        .child(Input::new(&title_input))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("描述"),
                        )
                        .child(Textarea::new(&description_input).h(px(140.)))
                        .child(
                            h_flex()
                                .gap(px(10.))
                                .items_start()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(palette.muted)
                                                .child(if is_req {
                                                    "优先级"
                                                } else {
                                                    "严重程度"
                                                }),
                                        )
                                        .child(Select::new(&level_select)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(palette.muted)
                                                .child("分类"),
                                        )
                                        .child(Input::new(&category_input)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("标签（逗号分隔）"),
                        )
                        .child(Input::new(&tags_input))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("来源"),
                        )
                        .child(div().text_size(px(12.5)).text_color(palette.ink2).child(
                            if source_view.trim().is_empty() {
                                "—".to_string()
                            } else {
                                source_view.clone()
                            },
                        ))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child(format!("附件（{}）", attachments_view.len())),
                        )
                        .child(if attachments_view.is_empty() {
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("暂无附件")
                                .into_any_element()
                        } else {
                            attachment_cards.into_any_element()
                        })
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child(format!("当前状态 · {}", status_label(kind, &status))),
                        )
                        .child(
                            v_flex()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(palette.muted)
                                        .child("快速切换状态"),
                                )
                                .child(status_buttons),
                        ),
                )
                .footer(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .child(
                            Button::new("delete-task")
                                .outline()
                                .danger()
                                .small()
                                .label("删除")
                                .on_click(move |_, window, cx| {
                                    let app = app_delete.clone();
                                    let id = id_delete.clone();
                                    window.open_alert_dialog(cx, move |alert, _, _| {
                                        let app = app.clone();
                                        let id = id.clone();
                                        alert
                                            .title("删除任务")
                                            .description("删除后无法恢复。确定要删除这条任务吗？")
                                            .show_cancel(true)
                                            .cancel_text("取消")
                                            .ok_text("删除")
                                            .ok_variant(ButtonVariant::Danger)
                                            .on_ok(move |_, window, cx| {
                                                app.update(cx, |this, cx| {
                                                    this.delete_task(kind, &id);
                                                    cx.notify();
                                                });
                                                window.close_dialog(cx);
                                                true
                                            })
                                    });
                                }),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(Button::new("cancel-task").outline().label("取消").on_click(
                                    move |_, window, cx| {
                                        let _ = &app_cancel;
                                        window.close_dialog(cx);
                                    },
                                ))
                                .child(Button::new("save-task").primary().label("保存").on_click(
                                    move |_, window, cx| {
                                        let new_title =
                                            title_save.read(cx).value().trim().to_string();
                                        if new_title.is_empty() {
                                            return;
                                        }
                                        let new_description =
                                            description_save.read(cx).value().to_string();
                                        let new_level =
                                            match level_select_save.read(cx).selected_value() {
                                                Some(label) => level_code(kind, &label.to_string()),
                                                None => level_save.clone(),
                                            };
                                        let new_category =
                                            category_input_save.read(cx).value().to_string();
                                        let raw_tags = tags_input_save.read(cx).value().to_string();
                                        let new_tags = parse_tags(&raw_tags);
                                        app_save.update(cx, |this, cx| {
                                            this.save_task_edit(
                                                kind,
                                                &id_save,
                                                &new_title,
                                                &new_description,
                                                &new_level,
                                                &status_save,
                                                &new_category,
                                                &new_tags,
                                            );
                                            cx.notify();
                                        });
                                        window.close_dialog(cx);
                                    },
                                )),
                        ),
                )
        });
    }

    fn save_task_edit(
        &mut self,
        kind: TaskKind,
        id: &str,
        title: &str,
        description: &str,
        level: &str,
        status: &str,
        category: &str,
        tags: &[String],
    ) {
        let Some(db) = self.db.as_ref() else { return };
        if let Err(error) = db.update_task_fields(
            kind,
            id,
            title,
            description,
            Some(level),
            status,
            if category.trim().is_empty() {
                None
            } else {
                Some(category)
            },
            tags,
        ) {
            eprintln!("保存任务失败: {error}");
            return;
        }
        self.reload_project();
    }

    fn set_task_status(&mut self, kind: TaskKind, id: &str, status: &str) {
        let Some(db) = self.db.as_ref() else { return };
        if let Err(error) = db.update_task_status(kind, id, status) {
            eprintln!("更新任务状态失败: {error}");
            return;
        }
        self.reload_project();
    }

    fn delete_task(&mut self, kind: TaskKind, id: &str) {
        let Some(db) = self.db.as_ref() else { return };
        if let Err(error) = db.delete_task(kind, id) {
            eprintln!("删除任务失败: {error}");
            return;
        }
        self.reload_project();
    }

    fn open_new_task_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kind = self.task_tab;
        let is_req = kind == TaskKind::Requirement;
        let title_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if is_req {
                "需求标题"
            } else {
                "BUG 标题"
            })
        });
        let description_input =
            cx.new(|cx| TextareaState::new(window, cx).placeholder("描述（可选）"));
        let category_input = cx.new(|cx| InputState::new(window, cx).placeholder("分类（可选）"));
        let tags_input = cx.new(|cx| InputState::new(window, cx).placeholder("标签，用逗号分隔"));
        let level_labels: Vec<&'static str> =
            level_rows(kind).iter().map(|(_, label)| *label).collect();
        let level_start = if is_req { 2 } else { 2 };
        let level_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(level_labels),
                Some(gpui_kit::component::IndexPath::default().row(level_start)),
                window,
                cx,
            )
        });
        let app_handle = cx.entity();
        let palette = self.palette();
        let level_caption = if is_req { "优先级" } else { "严重程度" };

        window.open_dialog(cx, move |dialog, _, _| {
            let title = title_input.clone();
            let description = description_input.clone();
            let category = category_input.clone();
            let tags = tags_input.clone();
            let level_select = level_select.clone();
            let app_handle = app_handle.clone();
            let dialog_title = if is_req { "新建需求" } else { "新建 BUG" };

            dialog
                .w(px(520.))
                .title(dialog_title)
                .child(
                    v_flex()
                        .gap(px(10.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("标题"),
                        )
                        .child(Input::new(&title))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("描述"),
                        )
                        .child(Textarea::new(&description).h(px(110.)))
                        .child(
                            h_flex()
                                .gap(px(10.))
                                .items_start()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(palette.muted)
                                                .child(level_caption),
                                        )
                                        .child(Select::new(&level_select)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(palette.muted)
                                                .child("分类"),
                                        )
                                        .child(Input::new(&category)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("标签（逗号分隔）"),
                        )
                        .child(Input::new(&tags)),
                )
                .footer(
                    h_flex()
                        .gap(px(8.))
                        .justify_end()
                        .child(
                            Button::new("cancel-new-task")
                                .outline()
                                .label("取消")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("create-new-task")
                                .primary()
                                .label("创建")
                                .on_click(move |_, window, cx| {
                                    let title_text = title.read(cx).value().trim().to_string();
                                    if title_text.is_empty() {
                                        return;
                                    }
                                    let description_text = description.read(cx).value().to_string();
                                    let level_value = match level_select.read(cx).selected_value() {
                                        Some(label) => level_code(kind, &label.to_string()),
                                        None => {
                                            if is_req {
                                                "P2".into()
                                            } else {
                                                "major".into()
                                            }
                                        }
                                    };
                                    let category_text = category.read(cx).value().to_string();
                                    let raw_tags = tags.read(cx).value().to_string();
                                    let tag_values = parse_tags(&raw_tags);
                                    app_handle.update(cx, |this, cx| {
                                        this.submit_new_task(
                                            kind,
                                            &title_text,
                                            &description_text,
                                            &level_value,
                                            &category_text,
                                            &tag_values,
                                        );
                                        cx.notify();
                                    });
                                    window.close_dialog(cx);
                                }),
                        ),
                )
        });
    }

    fn submit_new_task(
        &mut self,
        kind: TaskKind,
        title: &str,
        description: &str,
        level: &str,
        category: &str,
        tags: &[String],
    ) {
        let Some(project_id) = self.active_project_id.clone() else {
            return;
        };
        let Some(db) = self.db.as_ref() else { return };
        match db.create_task(
            &project_id,
            kind,
            title,
            description,
            level,
            if category.trim().is_empty() {
                None
            } else {
                Some(category)
            },
            tags,
        ) {
            Ok(_) => {
                self.task_tab = kind;
                self.reload_project();
            }
            Err(error) => {
                eprintln!("创建任务失败: {error}");
            }
        }
    }

    fn task_tab_button(&self, kind: TaskKind, label: String, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let active = self.task_tab == kind;
        div()
            .id(if kind == TaskKind::Requirement {
                "task-tab-req"
            } else {
                "task-tab-bug"
            })
            .h(px(28.))
            .px(px(12.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .text_size(px(12.5))
            .cursor_pointer()
            .when(active, |this| {
                this.bg(p.surface)
                    .text_color(p.ink)
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .when(!active, |this| {
                this.text_color(p.muted).font_weight(FontWeight::MEDIUM)
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.task_tab = kind;
                this.task_filters = TaskFilters::default();
                cx.notify();
            }))
            .child(label)
            .test_support()
            .into_any_element()
    }

    // ─────────────────────────── Versions ───────────────────────────

    fn render_versions(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let total = self.versions.len();
        let is_open = |status: &str| matches!(status, "planning" | "developing" | "testing");
        let open_count = self.versions.iter().filter(|v| is_open(&v.status)).count();
        let released_count = self
            .versions
            .iter()
            .filter(|v| v.status == "released")
            .count();
        let deprecated_count = self
            .versions
            .iter()
            .filter(|v| v.status == "deprecated")
            .count();

        let status_choices: [(&str, String, Option<&str>); 4] = [
            ("all", format!("全部 {total}"), None),
            ("open", format!("进行中 {open_count}"), Some("open")),
            (
                "released",
                format!("已发布 {released_count}"),
                Some("released"),
            ),
            (
                "deprecated",
                format!("已废弃 {deprecated_count}"),
                Some("deprecated"),
            ),
        ];

        let header = h_flex()
            .w_full()
            .justify_between()
            .items_start()
            .child(
                v_flex()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .child("版本迭代"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(p.muted)
                            .child(format!("共 {total} 个版本，按版本号从新到旧排列。")),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("new-version-build-button")
                            .outline()
                            .small()
                            .icon(IconName::Plus)
                            .label("新建发布记录")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_version_build_dialog(window, cx);
                            })),
                    )
                    .child(
                        Button::new("new-version-button")
                            .outline()
                            .small()
                            .icon(IconName::Plus)
                            .label("新建版本")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_version_editor(window, cx, None);
                            })),
                    ),
            );

        let status_tabs = h_flex()
            .gap(px(2.))
            .self_start()
            .rounded(px(8.))
            .bg(p.fill)
            .p(px(2.))
            .children(status_choices.into_iter().map(|(slug, label, value)| {
                let active = match (&self.version_status_filter, value) {
                    (None, None) => true,
                    (Some(current), Some(v)) => current == v,
                    _ => false,
                };
                div()
                    .id(SharedString::from(format!("version-status-filter-{slug}")))
                    .h(px(28.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .rounded(px(6.))
                    .text_size(px(12.))
                    .cursor_pointer()
                    .when(active, |this| {
                        this.bg(p.surface)
                            .text_color(p.ink)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!active, |this| this.text_color(p.muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.version_status_filter = value.map(|value| value.to_string());
                        cx.notify();
                    }))
                    .child(label)
                    .test_support()
            }));

        let filtered: Vec<&VersionItem> = self
            .versions
            .iter()
            .filter(|version| match self.version_status_filter.as_deref() {
                None | Some("all") => true,
                Some("open") => is_open(&version.status),
                Some("released") => version.status == "released",
                Some("deprecated") => version.status == "deprecated",
                Some(_) => true,
            })
            .collect();

        let list: AnyElement = if self.versions.is_empty() {
            self.render_placeholder("版本迭代", "当前项目还没有版本。")
        } else if filtered.is_empty() {
            self.render_placeholder("版本迭代", "当前筛选下没有版本。")
        } else {
            v_flex()
                .w_full()
                .gap(px(8.))
                .children(filtered.into_iter().map(|version| {
                    let id = version.id.clone();
                    let builds: Vec<&VersionBuild> = self
                        .version_builds
                        .iter()
                        .filter(|build| build.version_id == version.id)
                        .collect();
                    let build_rows: Vec<AnyElement> = builds
                        .iter()
                        .map(|build| {
                            let kind_label = match build.kind.as_str() {
                                "beta" => "公测",
                                "production" => "正式",
                                _ => "内测",
                            };
                            let build_notes = build
                                .notes
                                .as_deref()
                                .map(|notes| notes.split_whitespace().collect::<Vec<_>>().join(" "))
                                .unwrap_or_default();
                            h_flex()
                                .w_full()
                                .pl(px(48.))
                                .pr(px(16.))
                                .py(px(5.))
                                .gap(px(8.))
                                .child(pill(kind_label, p.ink2, p.fill))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(p.ink2)
                                        .child(build.build_number.clone()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(11.5))
                                        .text_color(p.muted)
                                        .truncate()
                                        .child(build_notes),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(p.muted)
                                        .child(date_only(&build.released_at)),
                                )
                                .into_any_element()
                        })
                        .collect();

                    v_flex()
                        .w_full()
                        .gap(px(2.))
                        .child(
                            div()
                                .id(SharedString::from(format!("version-row-{}", version.id)))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_version_editor(window, cx, Some(id.clone()));
                                }))
                                .child(version_row(version, p))
                                .test_support(),
                        )
                        .when(!build_rows.is_empty(), |this| {
                            this.child(v_flex().w_full().children(build_rows))
                        })
                }))
                .into_any_element()
        };

        v_flex()
            .size_full()
            .h_full()
            .id("versions-scroll")
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .px(px(32.))
                    .pt(px(22.))
                    .pb(px(40.))
                    .gap(px(12.))
                    .child(header)
                    .child(status_tabs)
                    .child(list),
            )
            .into_any_element()
    }

    fn open_version_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        editing_id: Option<String>,
    ) {
        let editing = editing_id
            .as_deref()
            .and_then(|id| self.versions.iter().find(|version| version.id == id))
            .cloned();
        let is_edit = editing.is_some();
        let palette = self.palette();

        let version_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .map(|v| v.version.clone())
                        .unwrap_or_default(),
                )
                .placeholder("版本号，例如 0.2.0（可带 v 前缀）")
        });
        let planned_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .and_then(|v| v.planned_at.clone())
                        .unwrap_or_default(),
                )
                .placeholder("计划日期 YYYY-MM-DD（可选）")
        });
        let notes_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .default_value(
                    editing
                        .as_ref()
                        .and_then(|v| v.notes.clone())
                        .unwrap_or_default(),
                )
                .placeholder("版本内容介绍（Markdown）")
        });

        let status_rows = version_status_rows();
        let status_labels: Vec<&'static str> =
            status_rows.iter().map(|(_, label)| *label).collect();
        let status_start = editing
            .as_ref()
            .and_then(|v| status_rows.iter().position(|(code, _)| *code == v.status))
            .unwrap_or(0);
        let status_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(status_labels),
                Some(gpui_kit::component::IndexPath::default().row(status_start)),
                window,
                cx,
            )
        });

        let app_handle = cx.entity();
        let dialog_title = if is_edit {
            "编辑版本"
        } else {
            "新建版本"
        };

        window.open_dialog(cx, move |dialog, _, _| {
            let app = app_handle.clone();
            let editing_id = editing_id.clone();
            let editing_id_for_delete = editing_id.clone().unwrap_or_default();
            let version_input = version_input.clone();
            let planned_input = planned_input.clone();
            let notes_input = notes_input.clone();
            let status_select = status_select.clone();
            let status_label_fallback = status_label_for(editing.as_ref().map(|v| v.status.as_str()).unwrap_or("planning"));
            let planned_fallback = editing.as_ref().and_then(|v| v.planned_at.clone()).unwrap_or_default();
            let notes_fallback = editing.as_ref().and_then(|v| v.notes.clone()).unwrap_or_default();

            dialog
                .w(px(540.))
                .title(dialog_title)
                .child(
                    v_flex()
                        .gap(px(10.))
                        .child(div().text_size(px(12.)).text_color(palette.muted).child("版本号"))
                        .child(Input::new(&version_input))
                        .child(div().text_size(px(12.)).text_color(palette.muted).child("状态"))
                        .child(div().w_full().flex_none().child(Select::new(&status_select)))
                        .child(div().text_size(px(12.)).text_color(palette.muted).child("计划日期"))
                        .child(Input::new(&planned_input))
                        .child(div().text_size(px(12.)).text_color(palette.muted).child("内容介绍"))
                        .child(Textarea::new(&notes_input).h(px(170.))),
                )
                .footer(
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .justify_between()
                        .child(
                            h_flex().gap(px(8.)).when(is_edit, |this| {
                                let delete_app = app_handle.clone();
                                let delete_id = editing_id_for_delete.clone();
                                this.child(
                                    Button::new("delete-version-button")
                                        .outline()
                                        .danger()
                                        .small()
                                        .label("删除版本")
                                        .on_click(move |_, window, cx| {
                                            let app = delete_app.clone();
                                            let id = delete_id.clone();
                                            window.open_alert_dialog(cx, move |alert, _, _| {
                                                let app = app.clone();
                                                let id = id.clone();
                                                alert
                                                    .title("删除版本")
                                                    .description("会删除该版本的发布记录并解绑关联的需求 / BUG，无法恢复。")
                                                    .show_cancel(true)
                                                    .cancel_text("取消")
                                                    .ok_text("删除")
                                                    .ok_variant(ButtonVariant::Danger)
                                                    .on_ok(move |_, window, cx| {
                                                        app.update(cx, |this, cx| {
                                                            this.delete_version_by_id(&id);
                                                            cx.notify();
                                                        });
                                                        window.close_dialog(cx);
                                                        window.close_dialog(cx);
                                                        true
                                                    })
                                            });
                                        }),
                                )
                            }),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(
                                    Button::new("cancel-version")
                                        .outline()
                                        .label("取消")
                                        .on_click(|_, window, cx| window.close_dialog(cx)),
                                )
                                .child(
                                    Button::new("save-version")
                                        .primary()
                                        .label(if is_edit { "保存" } else { "创建" })
                                        .on_click(move |_, window, cx| {
                                    let raw_version = version_input.read(cx).value().trim().to_string();
                                    if normalize_version_input(&raw_version).is_none() {
                                        return;
                                    }
                                    let selected_status = status_select
                                        .read(cx)
                                        .selected_value()
                                        .map(|label| version_status_code(&label.to_string()).to_string())
                                        .unwrap_or_else(|| status_code_for(&status_label_fallback).to_string());
                                    let planned_raw = planned_input.read(cx).value().trim().to_string();
                                    let planned = if planned_raw.is_empty() { None } else { Some(planned_raw) };
                                    let notes_raw = notes_input.read(cx).value().to_string();
                                    let notes = if notes_raw.trim().is_empty() { None } else { Some(notes_raw) };
                                    let draft = VersionDraft {
                                        version: raw_version,
                                        status: selected_status,
                                        planned_at: planned,
                                        notes,
                                    };
                                    let _ = (&planned_fallback, &notes_fallback);
                                    app.update(cx, |this, cx| {
                                        this.submit_version_editor(editing_id.clone(), &draft);
                                        cx.notify();
                                    });
                                    window.close_dialog(cx);
                                }),
                                ),
                        ),
                )
        });
    }

    fn delete_version_by_id(&mut self, id: &str) {
        let Some(db) = self.db.as_ref() else { return };
        match db.delete_version(id) {
            Ok(()) => self.reload_project(),
            Err(error) => eprintln!("删除版本失败: {error}"),
        }
    }

    fn open_version_build_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.versions.is_empty() {
            return;
        }
        let palette = self.palette();
        let version_labels: Vec<SharedString> = self
            .versions
            .iter()
            .map(|version| SharedString::from(format!("v{}", version.version)))
            .collect();
        let default_build_number = self
            .version_builds
            .iter()
            .filter(|build| {
                Some(build.version_id.as_str()) == self.versions.first().map(|v| v.id.as_str())
            })
            .count()
            + 1;
        let version_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(version_labels),
                Some(gpui_kit::component::IndexPath::default()),
                window,
                cx,
            )
        });
        let kind_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(vec!["内测", "公测", "正式"]),
                Some(gpui_kit::component::IndexPath::default()),
                window,
                cx,
            )
        });
        let build_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(default_build_number.to_string())
                .placeholder("Build 号，例如 1 或 v0.26.0-1")
        });
        let date_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("发布日期 YYYY-MM-DD（可选）"));
        let notes_input =
            cx.new(|cx| TextareaState::new(window, cx).placeholder("更新说明（可选）"));
        let app_handle = cx.entity();

        window.open_dialog(cx, move |dialog, _, _| {
            let app = app_handle.clone();
            let version_select = version_select.clone();
            let kind_select = kind_select.clone();
            let build_input = build_input.clone();
            let date_input = date_input.clone();
            let notes_input = notes_input.clone();
            dialog
                .w(px(520.))
                .title("新建发布记录")
                .child(
                    v_flex()
                        .gap(px(10.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("所属版本"),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex_none()
                                .child(Select::new(&version_select)),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("类型"),
                        )
                        .child(div().w_full().flex_none().child(Select::new(&kind_select)))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("Build 号"),
                        )
                        .child(Input::new(&build_input))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("发布日期"),
                        )
                        .child(Input::new(&date_input))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child("更新说明"),
                        )
                        .child(Textarea::new(&notes_input).h(px(120.))),
                )
                .footer(
                    h_flex()
                        .gap(px(8.))
                        .justify_end()
                        .child(
                            Button::new("cancel-version-build")
                                .outline()
                                .label("取消")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("save-version-build")
                                .primary()
                                .label("创建")
                                .on_click(move |_, window, cx| {
                                    let version_label = version_select
                                        .read(cx)
                                        .selected_value()
                                        .map(|value| value.to_string())
                                        .unwrap_or_default();
                                    let kind_label = kind_select
                                        .read(cx)
                                        .selected_value()
                                        .map(|value| value.to_string())
                                        .unwrap_or_else(|| "内测".to_string());
                                    let build_number =
                                        build_input.read(cx).value().trim().to_string();
                                    if build_number.is_empty() || version_label.is_empty() {
                                        return;
                                    }
                                    let released_at = date_input.read(cx).value().to_string();
                                    let notes = notes_input.read(cx).value().to_string();
                                    app.update(cx, |this, cx| {
                                        this.submit_version_build(
                                            &version_label,
                                            &kind_label,
                                            &build_number,
                                            &released_at,
                                            &notes,
                                        );
                                        cx.notify();
                                    });
                                    window.close_dialog(cx);
                                }),
                        ),
                )
        });
    }

    fn submit_version_build(
        &mut self,
        version_label: &str,
        kind_label: &str,
        build_number: &str,
        released_at: &str,
        notes: &str,
    ) {
        let Some(project_id) = self.active_project_id.clone() else {
            return;
        };
        let Some(db) = self.db.as_ref() else { return };
        let Some(version) = self
            .versions
            .iter()
            .find(|version| format!("v{}", version.version) == version_label.trim())
        else {
            eprintln!("找不到版本 {version_label}");
            return;
        };
        let kind = match kind_label {
            "公测" => "beta",
            "正式" => "production",
            _ => "internal",
        };
        let notes = if notes.trim().is_empty() {
            None
        } else {
            Some(notes)
        };
        match db.create_version_build(
            &project_id,
            &version.id,
            kind,
            build_number,
            released_at,
            notes,
        ) {
            Ok(_) => self.reload_project(),
            Err(error) => eprintln!("创建发布记录失败: {error}"),
        }
    }

    fn submit_version_editor(&mut self, editing_id: Option<String>, draft: &VersionDraft) {
        let Some(db) = self.db.as_ref() else { return };
        let result = match editing_id.as_deref() {
            Some(id) => db.update_version(id, draft).map(|_| ()),
            None => match self.active_project_id.as_deref() {
                Some(project_id) => db.create_version(project_id, draft).map(|_| ()),
                None => return,
            },
        };
        match result {
            Ok(()) => self.reload_project(),
            Err(error) => eprintln!("保存版本失败: {error}"),
        }
    }

    // ─────────────────────────── Knowledge ───────────────────────────

    fn render_knowledge(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let Some(project) = self.active_project() else {
            return div().size_full().into_any_element();
        };
        let vault = project.vault_root.clone().unwrap_or_default();
        let header = v_flex()
            .w_full()
            .flex_none()
            .px(px(28.))
            .pt(px(22.))
            .pb(px(14.))
            .gap(px(4.))
            .border_b_1()
            .border_color(p.line)
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .child("知识库"),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(p.muted)
                    .child(if vault.is_empty() {
                        "尚未绑定 Obsidian Vault。".to_string()
                    } else {
                        format!(
                            "{} · {} 篇 Markdown · {} 个文件夹 · 可阅读 / 编辑",
                            vault,
                            self.docs.len(),
                            self.doc_folder_count
                        )
                    }),
            );

        if self.docs.is_empty() {
            return v_flex()
                .size_full()
                .h_full()
                .child(header)
                .child(
                    v_flex()
                        .flex_1()
                        .w_full()
                        .items_center()
                        .justify_center()
                        .child(div().text_size(px(13.)).text_color(p.muted).child(
                            if vault.is_empty() {
                                "未绑定知识库"
                            } else {
                                "知识库目录里还没有 Markdown 文档"
                            },
                        )),
                )
                .into_any_element();
        }

        let mut grouped: std::collections::BTreeMap<String, Vec<&DocEntry>> =
            std::collections::BTreeMap::new();
        for doc in self.docs.iter().take(300) {
            let folder = doc
                .rel_path
                .rsplit_once('/')
                .map(|(folder, _)| folder.to_string())
                .unwrap_or_default();
            grouped.entry(folder).or_default().push(doc);
        }
        let mut docs: Vec<AnyElement> = Vec::new();
        for (folder, folder_docs) in grouped {
            let collapsed = self.collapsed_doc_folders.contains(&folder);
            let folder_label = if folder.is_empty() {
                "根目录".to_string()
            } else {
                folder.clone()
            };
            let folder_for_click = folder.clone();
            docs.push(
                h_flex()
                    .id(SharedString::from(format!("knowledge-folder-{}", folder)))
                    .w_full()
                    .px(px(12.))
                    .py(px(5.))
                    .gap(px(4.))
                    .items_center()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .hover(|this| this.bg(p.card))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.collapsed_doc_folders.remove(&folder_for_click) {
                            this.collapsed_doc_folders.insert(folder_for_click.clone());
                        }
                        cx.notify();
                    }))
                    .child(icon(
                        if collapsed {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronDown
                        },
                        12.,
                        p.muted,
                    ))
                    .child(icon(IconName::Folder, 13., p.muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink2)
                            .truncate()
                            .child(folder_label),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(p.muted)
                            .child(folder_docs.len().to_string()),
                    )
                    .test_support()
                    .into_any_element(),
            );
            if collapsed {
                continue;
            }
            for doc in folder_docs {
                let rel = doc.rel_path.clone();
                let selected = self.selected_doc.as_deref() == Some(doc.rel_path.as_str());
                docs.push(
                    h_flex()
                        .id(SharedString::from(format!(
                            "knowledge-doc-{}",
                            doc.rel_path
                        )))
                        .w_full()
                        .pl(px(22.))
                        .pr(px(10.))
                        .py(px(6.))
                        .gap(px(8.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(selected, |this| this.bg(p.fill))
                        .when(!selected, |this| this.hover(|s| s.bg(p.card)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_document(rel.clone(), cx);
                            cx.notify();
                        }))
                        .child(icon(
                            IconName::FileText,
                            14.,
                            if selected { p.ink } else { p.muted },
                        ))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(1.))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(p.ink)
                                        .truncate()
                                        .child(doc.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(p.muted)
                                        .truncate()
                                        .child(doc.rel_path.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(p.muted)
                                .child(fishbone_core::vault::format_bytes(doc.size)),
                        )
                        .test_support()
                        .into_any_element(),
                );
            }
        }

        let left = v_flex()
            .w(px(300.))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(p.line)
            .child(
                div()
                    .px(px(18.))
                    .pt(px(14.))
                    .pb(px(8.))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.muted)
                    .child(format!("文档 · {}", self.docs.len())),
            )
            .child(
                div()
                    .id("knowledge-doc-list")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .px(px(8.))
                    .children(docs),
            );

        let right: AnyElement = match (&self.selected_doc, &self.doc_content) {
            (Some(selected), Some(content)) => {
                let char_count = content.chars().count();
                let preview_id = SharedString::from(format!("knowledge-preview-{}", selected));
                let edit_controls: AnyElement = if self.doc_editing {
                    h_flex()
                        .gap(px(6.))
                        .child(
                            Button::new("cancel-doc-edit")
                                .outline()
                                .small()
                                .label("取消")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cancel_document_edit();
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("save-doc-edit")
                                .primary()
                                .small()
                                .label("保存")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save_document_edit(cx);
                                    cx.notify();
                                })),
                        )
                        .into_any_element()
                } else {
                    Button::new("edit-doc")
                        .outline()
                        .small()
                        .icon(IconName::FilePen)
                        .label("编辑")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.begin_document_edit(window, cx);
                            cx.notify();
                        }))
                        .into_any_element()
                };

                let body: AnyElement = if self.doc_editing {
                    if let Some(editor) = self.doc_editor.clone() {
                        v_flex()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .px(px(22.))
                            .pt(px(10.))
                            .child(Textarea::new(&editor).h_full())
                            .into_any_element()
                    } else {
                        div().into_any_element()
                    }
                } else {
                    let rendered = wikilink_to_markdown(content);
                    let link_app = cx.entity();
                    let preview_text = if let Some(view) = self.doc_view.as_ref() {
                        TextView::new(view)
                    } else {
                        TextView::markdown(preview_id, rendered)
                    };
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .px(px(22.))
                        .pt(px(10.))
                        .child(
                            preview_text
                                .scrollable(true)
                                .selectable(true)
                                .on_link_click(move |url, _, _, cx| {
                                    let url = url.to_string();
                                    if let Some(target) = url.strip_prefix("#wiki:") {
                                        let target = target.replace("%20", " ");
                                        link_app.update(cx, |this, cx| {
                                            this.open_wikilink(&target, cx);
                                            cx.notify();
                                        });
                                    } else if url.ends_with(".md") {
                                        link_app.update(cx, |this, cx| {
                                            this.open_wikilink(&url, cx);
                                            cx.notify();
                                        });
                                    } else if url.starts_with("http://")
                                        || url.starts_with("https://")
                                    {
                                        cx.open_url(&url);
                                    }
                                }),
                        )
                        .into_any_element()
                };

                let backlink_bar: AnyElement = if self.doc_backlinks.is_empty() {
                    div().into_any_element()
                } else {
                    h_flex()
                        .w_full()
                        .flex_none()
                        .px(px(22.))
                        .py(px(7.))
                        .gap(px(6.))
                        .items_center()
                        .border_b_1()
                        .border_color(p.line)
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(p.muted)
                                .child(format!("被 {} 篇引用", self.doc_backlinks.len())),
                        )
                        .children(self.doc_backlinks.iter().map(|(rel, title)| {
                            let rel = rel.clone();
                            div()
                                .id(SharedString::from(format!("knowledge-backlink-{}", rel)))
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(px(5.))
                                .bg(p.fill)
                                .text_size(px(11.))
                                .text_color(p.ink2)
                                .cursor_pointer()
                                .hover(|this| this.bg(p.fill_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_document(rel.clone(), cx);
                                    cx.notify();
                                }))
                                .child(title.clone())
                                .test_support()
                        }))
                        .into_any_element()
                };

                let outline_bar: AnyElement = if self.doc_headings.is_empty() {
                    div().into_any_element()
                } else {
                    h_flex()
                        .w_full()
                        .flex_none()
                        .flex_wrap()
                        .px(px(22.))
                        .py(px(6.))
                        .gap(px(5.))
                        .items_center()
                        .border_b_1()
                        .border_color(p.line)
                        .child(div().text_size(px(11.)).text_color(p.muted).child("大纲"))
                        .children(self.doc_headings.iter().enumerate().map(
                            |(index, (title, start, end))| {
                                let start = *start;
                                let end = *end;
                                div()
                                    .id(SharedString::from(format!("knowledge-heading-{}", index)))
                                    .px(px(6.))
                                    .py(px(2.))
                                    .rounded(px(5.))
                                    .text_size(px(11.))
                                    .text_color(p.ink2)
                                    .cursor_pointer()
                                    .hover(|this| this.bg(p.fill))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(view) = this.doc_view.as_ref() {
                                            view.update(cx, |state, cx| {
                                                let rendered_range = state
                                                    .rendered_text()
                                                    .range_for_source(start..end);
                                                if let Some(range) = rendered_range {
                                                    let _ = state.reveal_range(range, cx);
                                                }
                                            });
                                            cx.notify();
                                        }
                                    }))
                                    .child(title.clone())
                                    .test_support()
                            },
                        ))
                        .into_any_element()
                };

                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(
                        h_flex()
                            .w_full()
                            .flex_none()
                            .px(px(22.))
                            .py(px(12.))
                            .gap(px(8.))
                            .border_b_1()
                            .border_color(p.line)
                            .child(icon(IconName::FileText, 15., p.muted))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(12.5))
                                    .text_color(p.ink2)
                                    .truncate()
                                    .child(selected.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .child(format!("{char_count} 字符")),
                            )
                            .child(edit_controls),
                    )
                    .child(backlink_bar)
                    .child(outline_bar)
                    .child(body)
                    .into_any_element()
            }
            _ => v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .child(icon(IconName::BookOpen, 28., p.muted))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child("从左侧选择一篇文档开始阅读"),
                )
                .into_any_element(),
        };

        v_flex()
            .size_full()
            .h_full()
            .child(header)
            .child(
                h_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(left)
                    .child(right),
            )
            .into_any_element()
    }
}

impl Render for FishboneApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        v_flex()
            .id("fishbone-root")
            .relative()
            .size_full()
            .bg(shell_background(p))
            .text_color(p.ink)
            .track_focus(&self.focus_handle)
            .key_context("Fishbone")
            .on_action(cx.listener(|this, _: &OpenGlobalSearch, window, cx| {
                this.module = Module::GlobalSearch;
                this.global_search
                    .update(cx, |state, cx| state.focus(window, cx));
                cx.notify();
            }))
            .child(self.render_topbar(cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .w_full()
                    .child(self.render_function_rail(cx))
                    .child(self.render_work_area(cx)),
            )
            .child(self.render_discovery_rule_editor(cx))
    }
}

// ───────────────────────────── helpers ─────────────────────────────

/// macOS uses the native blurred window background (NSVisualEffectView via
/// GPUI's `WindowBackgroundAppearance::Blurred`). The old Electron client used
/// the same `vibrancy: 'sidebar'` glass layering.
fn vibrancy_enabled() -> bool {
    cfg!(target_os = "macos")
}

/// 自绘主题切换后同步 AppKit 的 NSAppearance：否则 NSVisualEffectView 仍是
/// light 外观，dark 主题的顶栏/功能栏会透出灰白材质（旧端用 nativeTheme
/// .themeSource = 'dark' 做同一件事）。
fn sync_native_appearance(dark: bool, window: &mut Window, cx: &mut Context<FishboneApp>) {
    if vibrancy_enabled() {
        cx.set_window_appearance(Some(if dark {
            WindowAppearance::Dark
        } else {
            WindowAppearance::Light
        }));
        #[cfg(target_os = "macos")]
        {
            // "Third effect" from the AppKit comparison: NSVisualEffectView
            // Sidebar as window contentView (same structure as the working
            // Swift test). If it cannot install, keep the opaque fallback.
            if crate::glass::install_sidebar_glass(window, dark) {
                // gpui-component's Root plugin paints `tokens.background` over
                // the whole window on every render. That opaque white layer was
                // hiding the native glass; clear it so transparent areas show
                // the NSVisualEffectView.
                let theme = gpui_kit::component::Theme::global_mut(cx);
                let mut clear = theme.tokens.background.color;
                clear.a = 0.0;
                theme.tokens.background = clear.into();
                theme.colors.background = clear;
            } else {
                window.set_background_appearance(WindowBackgroundAppearance::Opaque);
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = window;
    }
}

fn shell_background(p: Palette) -> Hsla {
    if vibrancy_enabled() {
        #[cfg(target_os = "macos")]
        if crate::glass::glass_active() {
            // Native NSVisualEffectView Sidebar is behind the window; let it
            // show through the topbar / function rail. Light mode layers a
            // translucent white tint (0.55) to lift the Sidebar material tone;
            // dark mode is fully transparent.
            return p.glass_shell_tint;
        }
        // Opaque fallback shell from the palette (dark #202022 / light #fafafa).
        p.shell_bg
    } else {
        p.app_bg
    }
}

/// Secondary rail (project rail / 首页二级栏): old CSS `project-rail` glass —
/// rgba(28,28,28,.72) in dark, translucent white in light — layered over the
/// window's NSVisualEffectView. Slightly lighter than the opaque app_bg.
fn secondary_rail_background(p: Palette) -> Hsla {
    if vibrancy_enabled() {
        #[cfg(target_os = "macos")]
        if crate::glass::glass_active() {
            // dark #1d1d1d（图1）/ light 旧端白色玻璃 0.34
            return p.secondary_bg;
        }
    }
    p.app_bg
}

fn transparent(p: Palette) -> Hsla {
    let mut color = p.app_bg;
    color.a = 0.0;
    color
}

/// Renders one of the old Electron app's SVGs at an exact size, tinted via
/// `currentColor` (the old files used currentColor / CSS masks).
fn old_svg(data: &'static str, width: f32, height: f32, color: Hsla) -> impl IntoElement {
    svg()
        .data(data.as_bytes())
        .w(px(width))
        .h(px(height))
        .flex_none()
        .text_color(color)
}

/// Old `waitingLabel`: 今天 / N 天.
fn waiting_label(days: i64) -> String {
    if days <= 0 {
        "今天".into()
    } else {
        format!("{days} 天")
    }
}

/// The old `.fn-btn`: 40/37.5px square, radius 12, active background +
/// currentColor icon; sizes/colors follow the old CSS (idle #808080 for
/// home/projects/inspirations/settings, rail_icon for collections/discovery).
fn old_fn_button(
    id: &'static str,
    data: &'static str,
    button_size: f32,
    icon_w: f32,
    icon_h: f32,
    color: Hsla,
    active: bool,
    p: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(button_size))
        .rounded(px(12.))
        .cursor_pointer()
        .when(active, |this| this.bg(p.rail_active))
        .hover(|style| style.bg(p.rail_hover))
        .child(old_svg(data, icon_w, icon_h, color))
}

fn settings_card(p: Palette, rows: Vec<(&str, String)>) -> AnyElement {
    let mut col = v_flex()
        .w_full()
        .rounded(px(12.))
        .border_1()
        .border_color(p.line)
        .overflow_hidden();
    for (index, (label, value)) in rows.into_iter().enumerate() {
        col = col.child(
            h_flex()
                .w_full()
                .px(px(16.))
                .py(px(11.))
                .gap(px(16.))
                .when(index > 0, |this| this.border_t_1().border_color(p.line))
                .child(
                    div()
                        .w(px(140.))
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.5))
                        .text_color(p.ink2)
                        .child(value),
                ),
        );
    }
    col.into_any_element()
}

fn kpi_card(
    label: &str,
    value: String,
    sub: String,
    spark: Option<Vec<i64>>,
    tone: Hsla,
    p: Palette,
) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(3.))
        .p(px(16.))
        .rounded(px(12.))
        .border_1()
        .border_color(p.line)
        .child(
            div()
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink2)
                .child(label.to_string()),
        )
        .child(
            h_flex()
                .items_end()
                .justify_between()
                .child(
                    v_flex()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(28.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.ink)
                                .child(value),
                        )
                        .child(div().text_size(px(12.)).text_color(p.muted).child(sub)),
                )
                .when_some(spark, |this, values| {
                    this.child(spark_bars(&values, tone, 38., 34.))
                }),
        )
        .into_any_element()
}

fn task_row(item: &TaskItem, p: Palette) -> AnyElement {
    let kind = item.kind.unwrap_or(TaskKind::Requirement);
    let level_code_text = if kind == TaskKind::Requirement {
        item.priority.clone().unwrap_or_else(|| "P2".into())
    } else {
        item.severity.clone().unwrap_or_else(|| "major".into())
    };
    let level_display = if kind == TaskKind::Requirement {
        level_code_text.clone()
    } else {
        severity_label(&level_code_text)
    };
    let (badge_fg, badge_bg) = level_colors(&level_code_text, p);

    let description = item
        .description
        .as_deref()
        .map(|text| {
            text.lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("")
                .to_string()
        })
        .filter(|text| !text.is_empty());

    let mut chips: Vec<AnyElement> = Vec::new();
    if let Some(category) = item
        .category
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        chips.push(task_chip(category.to_string(), p));
    }
    if let Some(version) = item
        .version
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        chips.push(task_chip(version.to_string(), p));
    }
    for tag in &item.tags {
        if !tag.trim().is_empty() {
            chips.push(task_chip(format!("#{tag}"), p));
        }
    }

    h_flex()
        .w_full()
        .py(px(12.))
        .px(px(10.))
        .gap(px(12.))
        .items_start()
        .border_b_1()
        .border_color(p.line)
        .hover(|this| this.bg(p.card))
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_start()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(40.))
                        .rounded(px(11.))
                        .bg(badge_bg)
                        .text_color(badge_fg)
                        .text_size(px(15.))
                        .font_weight(FontWeight::BOLD)
                        .child(level_display),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(p.ink)
                                .truncate()
                                .child(item.title.clone()),
                        )
                        .when_some(description, |this, text| {
                            this.child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(text),
                            )
                        })
                        .when(!chips.is_empty(), |this| {
                            this.child(
                                h_flex()
                                    .flex_wrap()
                                    .gap(px(5.))
                                    .items_center()
                                    .children(chips),
                            )
                        }),
                ),
        )
        .child(
            div()
                .w(px(104.))
                .flex_none()
                .flex()
                .items_center()
                .child(status_pill(kind, &item.status, p)),
        )
        .child(
            div()
                .w(px(104.))
                .flex_none()
                .text_size(px(12.))
                .text_color(p.ink2)
                .child(cn_date(&item.create_time)),
        )
        .child(
            div()
                .w(px(104.))
                .flex_none()
                .text_size(px(12.))
                .text_color(p.ink2)
                .child(cn_date(&item.update_time)),
        )
        .child(
            div()
                .w(px(22.))
                .flex_none()
                .flex()
                .justify_end()
                .child(icon(IconName::Ellipsis, 16., p.muted)),
        )
        .into_any_element()
}

fn task_chip(label: String, p: Palette) -> AnyElement {
    div()
        .px(px(7.))
        .py(px(1.))
        .rounded(px(5.))
        .bg(p.fill)
        .text_color(p.ink2)
        .text_size(px(11.))
        .child(label)
        .into_any_element()
}

fn level_colors(level: &str, p: Palette) -> (Hsla, Hsla) {
    match level {
        "P0" | "blocker" | "critical" | "致命" | "严重" => (p.high_fg, p.high_bg),
        "P1" | "P2" | "major" | "一般" => (p.mid_fg, p.mid_bg),
        _ => (p.ink2, p.fill),
    }
}

fn status_pill(kind: TaskKind, status: &str, p: Palette) -> AnyElement {
    let label = status_label(kind, status);
    let closed = matches!(
        (kind, status),
        (TaskKind::Requirement, "done" | "dropped")
            | (TaskKind::Bug, "verified" | "cannot_repro" | "wontfix")
    );
    let warn = matches!(
        (kind, status),
        (TaskKind::Requirement, "inbox" | "evaluating" | "planned") | (TaskKind::Bug, "open")
    );
    let verify = matches!(
        (kind, status),
        (TaskKind::Requirement, "doing" | "verifying")
            | (TaskKind::Bug, "in_progress" | "pending_verify")
    );

    let (fg, bg) = if closed {
        (p.muted, None)
    } else if warn {
        (p.mid_fg, Some(p.mid_bg))
    } else if verify {
        (p.verify_fg, Some(p.verify_bg))
    } else {
        (p.ink2, Some(p.fill))
    };

    let mut pill = div()
        .flex()
        .items_center()
        .h(px(24.))
        .px(px(10.))
        .rounded_full()
        .text_size(px(12.))
        .text_color(fg)
        .child(label);
    if let Some(bg) = bg {
        pill = pill.bg(bg);
    } else {
        pill = pill.border_1().border_color(p.line);
    }
    pill.into_any_element()
}

fn sort_time_key(value: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|date| date.timestamp_millis())
        .unwrap_or(0)
}

/// Extract Markdown headings as (title, byte_start, byte_end); fenced code skipped.
fn extract_headings(content: &str) -> Vec<(String, usize, usize)> {
    let mut headings = Vec::new();
    let mut in_fence = false;
    let mut offset = 0usize;
    for line in content.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            offset += line.len();
            continue;
        }
        if !in_fence {
            let hashes = trimmed.chars().take_while(|ch| *ch == '#').count();
            if (1..=6).contains(&hashes) {
                let rest = &trimmed[hashes..];
                if rest.starts_with(' ') || rest.starts_with('\t') {
                    let title = rest.trim().trim_end_matches('#').trim().to_string();
                    if !title.is_empty() {
                        let start = offset + (line.len() - trimmed.len());
                        let end = offset + line.trim_end_matches(['\r', '\n']).len();
                        headings.push((title, start, end));
                    }
                }
            }
        }
        offset += line.len();
    }
    headings
}

/// Extract raw `[[target]]` targets from a Markdown document (fenced code skipped).
fn wiki_link_targets(content: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let mut in_fence = false;
    for line in content.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let mut rest = line;
        while let Some(open) = rest.find("[[") {
            let after = &rest[open + 2..];
            let Some(close) = after.find("]]") else { break };
            let inner = &after[..close];
            let target = inner
                .split('|')
                .next()
                .unwrap_or(inner)
                .split('#')
                .next()
                .unwrap_or(inner)
                .trim();
            if !target.is_empty() {
                targets.push(target.to_string());
            }
            rest = &after[close + 2..];
        }
    }
    targets
}

/// Convert Obsidian-style `[[Target]]` / `[[Target|alias]]` links into
/// Markdown links that carry a `#wiki:` marker; TextView::on_link_click then
/// routes them to `open_wikilink`. Fenced code blocks are left untouched.
fn wikilink_to_markdown(content: &str) -> String {
    let mut out = String::with_capacity(content.len() + 64);
    let mut in_fence = false;
    for line in content.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            out.push_str(line);
            continue;
        }
        if in_fence {
            out.push_str(line);
            continue;
        }
        let mut rest = line;
        while let Some(open) = rest.find("[[") {
            out.push_str(&rest[..open]);
            let after = &rest[open + 2..];
            let Some(close) = after.find("]]") else {
                out.push_str(&rest[open..]);
                rest = "";
                break;
            };
            let inner = &after[..close];
            let (target, alias) = match inner.split_once('|') {
                Some((target, alias)) => (target.trim(), alias.trim()),
                None => (inner.trim(), inner.trim()),
            };
            let target = target.split('#').next().unwrap_or(target).trim();
            let encoded = target.replace(' ', "%20");
            out.push('[');
            out.push_str(alias);
            out.push_str("](#wiki:");
            out.push_str(&encoded);
            out.push(')');
            rest = &after[close + 2..];
        }
        out.push_str(rest);
    }
    out
}

/// Decode `db_projects.icon` data URLs into temp files so GPUI's `img`
/// can render the real project icons (letters remain as fallback).
fn materialize_project_icons(
    projects: &[Project],
) -> std::collections::HashMap<String, std::path::PathBuf> {
    use base64::Engine as _;
    let mut paths = std::collections::HashMap::new();
    let dir = std::env::temp_dir().join("fishbone-rust-project-icons");
    if std::fs::create_dir_all(&dir).is_err() {
        return paths;
    }
    for project in projects {
        let Some(icon) = project.icon.as_deref() else {
            continue;
        };
        let Some((header, data)) = icon.split_once(',') else {
            continue;
        };
        if !header.contains(";base64") {
            continue;
        }
        let extension = if header.contains("image/webp") {
            "webp"
        } else if header.contains("image/jpeg") || header.contains("image/jpg") {
            "jpg"
        } else if header.contains("image/svg") {
            "svg"
        } else {
            "png"
        };
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data.trim()) else {
            continue;
        };
        // Include a content hash in the filename: GPUI caches decoded images by
        // path, so rewriting the same path would keep showing the old icon.
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        std::hash::Hash::hash(&bytes, &mut hasher);
        let hash = std::hash::Hasher::finish(&hasher);
        let path = dir.join(format!("{}-{:x}.{}", project.id, hash, extension));
        if std::fs::write(&path, bytes).is_ok() {
            paths.insert(project.id.clone(), path);
        }
    }
    paths
}

fn app_support_dir() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    std::path::PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("FishBone")
}

fn mcp_config_path() -> std::path::PathBuf {
    app_support_dir().join("mcp.json")
}

/// Resolve the old app's material collection directory: settings.json
/// `materialCollectionPath` → defaultProjectDir/Asset/Collect → ~/Documents/FishBoneLib/Asset/Collect.
fn collections_root() -> std::path::PathBuf {
    let settings_path = Some(app_support_dir().join("settings.json"));
    let mut default_project_dir: Option<std::path::PathBuf> = None;
    if let Some(settings_path) = settings_path {
        if let Ok(text) = std::fs::read_to_string(&settings_path) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(path) = value
                    .get("materialCollectionPath")
                    .and_then(|value| value.as_str())
                    .map(str::trim)
                    .filter(|path| !path.is_empty())
                {
                    return std::path::PathBuf::from(path);
                }
                if let Some(path) = value
                    .get("defaultProjectDir")
                    .and_then(|value| value.as_str())
                    .map(str::trim)
                    .filter(|path| !path.is_empty())
                {
                    default_project_dir = Some(std::path::PathBuf::from(path));
                }
            }
        }
    }
    if let Some(dir) = default_project_dir {
        return dir.join("Asset").join("Collect");
    }
    let home = std::env::var("HOME").unwrap_or_default();
    std::path::PathBuf::from(home)
        .join("Documents")
        .join("FishBoneLib")
        .join("Asset")
        .join("Collect")
}

fn format_compact_number(value: &str) -> String {
    let Ok(number) = value.trim().parse::<u64>() else {
        return value.to_string();
    };
    if number >= 1_000_000 {
        format!("{:.1}m", number as f64 / 1_000_000.0)
    } else if number >= 1_000 {
        format!("{:.1}k", number as f64 / 1_000.0)
    } else {
        number.to_string()
    }
}

fn parse_rfc3339_local(value: &str) -> Option<chrono::DateTime<chrono::Local>> {
    chrono::DateTime::parse_from_rfc3339(value.trim())
        .ok()
        .map(|datetime| datetime.with_timezone(&Local))
}

fn parse_date_value(value: &str) -> Option<chrono::NaiveDate> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(datetime) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(datetime.with_timezone(&Local).date_naive());
    }
    chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}

fn month_start(year: i32, month: u32) -> chrono::NaiveDate {
    chrono::NaiveDate::from_ymd_opt(year, month, 1)
        .unwrap_or_else(|| chrono::NaiveDate::from_ymd_opt(2000, 1, 1).unwrap())
}

fn gantt_window(
    today: chrono::NaiveDate,
    range: GanttRange,
) -> (chrono::NaiveDate, chrono::NaiveDate) {
    use chrono::Datelike;
    let year = today.year();
    let month = today.month();
    match range {
        GanttRange::Year => (month_start(year, 1), month_start(year + 1, 1)),
        GanttRange::Quarter => {
            let q = (month - 1) / 3;
            let start = month_start(year, q * 3 + 1);
            let next = if q * 3 + 4 > 12 {
                month_start(year + 1, 1)
            } else {
                month_start(year, q * 3 + 4)
            };
            (start, next)
        }
        GanttRange::Month => {
            let next = if month == 12 {
                month_start(year + 1, 1)
            } else {
                month_start(year, month + 1)
            };
            (month_start(year, month), next)
        }
    }
}

fn cn_date(value: &str) -> String {
    let date = date_only(value);
    let parts: Vec<&str> = date.split('-').collect();
    if parts.len() == 3 {
        let year = parts[0].trim_start_matches('0');
        let month = parts[1].parse::<u32>().unwrap_or(0);
        let day = parts[2].parse::<u32>().unwrap_or(0);
        format!("{year}年{month}月{day}日")
    } else {
        date
    }
}

fn version_status_rows() -> &'static [(&'static str, &'static str)] {
    &[
        ("planning", "规划中"),
        ("developing", "开发中"),
        ("testing", "测试中"),
        ("released", "已发布"),
        ("deprecated", "已废弃"),
    ]
}

fn status_label_for(code: &str) -> &'static str {
    version_status_rows()
        .iter()
        .find(|(status, _)| *status == code)
        .map(|(_, label)| *label)
        .unwrap_or("规划中")
}

fn version_status_code(label: &str) -> &'static str {
    version_status_rows()
        .iter()
        .find(|(_, text)| *text == label)
        .map(|(status, _)| *status)
        .unwrap_or("planning")
}

fn status_code_for(label: &str) -> &'static str {
    version_status_code(label)
}

fn version_row(v: &VersionItem, p: Palette) -> AnyElement {
    let status = match v.status.as_str() {
        "released" => "已发布",
        "testing" => "测试中",
        "developing" => "开发中",
        "deprecated" => "已废弃",
        _ => "规划中",
    };
    let date = v
        .release_at
        .as_deref()
        .or(v.planned_at.as_deref())
        .map(date_only)
        .unwrap_or_else(|| "—".into());
    let note = v
        .notes
        .as_deref()
        .map(|n| {
            n.lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .filter(|n| !n.is_empty());

    h_flex()
        .w_full()
        .px(px(14.))
        .py(px(10.))
        .gap(px(12.))
        .rounded(px(10.))
        .border_1()
        .border_color(p.line)
        .child(icon(IconName::Tag, 16., p.type_ver))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(3.))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("v{}", v.version)),
                        )
                        .child(pill(status.to_string(), p.ink2, p.fill)),
                )
                .when_some(note, |this, note| {
                    this.child(
                        div()
                            .text_size(px(12.))
                            .text_color(p.muted)
                            .truncate()
                            .child(note),
                    )
                }),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(p.muted)
                .flex_none()
                .child(date),
        )
        .into_any_element()
}

fn level_rows(kind: TaskKind) -> &'static [(&'static str, &'static str)] {
    match kind {
        TaskKind::Requirement => &[("P0", "P0"), ("P1", "P1"), ("P2", "P2"), ("P3", "P3")],
        TaskKind::Bug => &[
            ("blocker", "致命"),
            ("critical", "严重"),
            ("major", "一般"),
            ("minor", "轻微"),
        ],
    }
}

fn level_index(kind: TaskKind, code: &str) -> usize {
    level_rows(kind)
        .iter()
        .position(|(value, _)| *value == code)
        .unwrap_or(2)
}

/// Translate the label shown in a Select back to the value stored in SQLite.
fn level_code(kind: TaskKind, label: &str) -> String {
    level_rows(kind)
        .iter()
        .find(|(value, text)| *text == label || *value == label)
        .map(|(value, _)| (*value).to_string())
        .unwrap_or_else(|| {
            if kind == TaskKind::Requirement {
                "P2".into()
            } else {
                "major".into()
            }
        })
}

/// Split a comma-separated tag input, dropping `#` prefixes and empty entries.
fn parse_tags(raw: &str) -> Vec<String> {
    let mut clean: Vec<String> = Vec::new();
    for part in raw.split(|c| c == ',' || c == '，' || c == '\n') {
        let tag = part.trim().trim_start_matches('#').trim();
        if !tag.is_empty() && !clean.iter().any(|existing| existing == tag) {
            clean.push(tag.to_string());
        }
    }
    clean
}

fn status_options(kind: TaskKind) -> &'static [(&'static str, &'static str)] {
    match kind {
        TaskKind::Requirement => &[
            ("inbox", "收集箱"),
            ("evaluating", "待评估"),
            ("planned", "待排期"),
            ("doing", "进行中"),
            ("verifying", "待验证"),
            ("done", "已完成"),
            ("dropped", "已放弃"),
        ],
        TaskKind::Bug => &[
            ("open", "待修复"),
            ("in_progress", "修复中"),
            ("pending_verify", "待验证"),
            ("verified", "已验证关闭"),
            ("cannot_repro", "无法复现"),
            ("wontfix", "不修复"),
        ],
    }
}

fn status_label(kind: TaskKind, status: &str) -> String {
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

fn severity_label(value: &str) -> String {
    match value {
        "blocker" => "致命",
        "critical" => "严重",
        "major" => "一般",
        "minor" => "轻微",
        _ => value,
    }
    .to_string()
}

fn date_only(value: &str) -> String {
    if value.len() >= 10 {
        value[..10].to_string()
    } else {
        value.to_string()
    }
}

fn date_time_short(value: &str) -> String {
    if value.len() >= 16 {
        value[..16].replace('T', " ")
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::project_trend_caption;

    #[test]
    fn project_hover_uses_the_bucket_year_and_zero_based_month() {
        assert_eq!(project_trend_caption("2026-11-17"), "周四");
        assert_eq!(project_trend_caption("2027-0-1"), "周五");
        assert_eq!(project_trend_caption("w-2026-11-17"), "当周合计");
    }
}
