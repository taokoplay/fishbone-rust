//! Serde-friendly domain models read from the FishBone SQLite database.
//!
//! These mirror the Electron client's shared types. Keep this crate free of
//! any UI dependency so a future shell can be swapped without touching it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    pub status: String,
    pub category: String,
    pub types: Vec<String>,
    pub languages: Vec<String>,
    pub directory: Option<String>,
    pub vault_root: Option<String>,
    pub create_time: String,
    pub update_time: String,
    pub memory: String,
}

impl Project {
    /// The letter shown in the project avatar when there is no custom icon.
    pub fn initial(&self) -> String {
        self.name
            .chars()
            .next()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "?".into())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    Requirement,
    Bug,
}

impl TaskKind {
    pub fn slug(self) -> &'static str {
        match self {
            TaskKind::Requirement => "requirement",
            TaskKind::Bug => "bug",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TaskItem {
    pub id: String,
    pub project_id: String,
    pub kind: Option<TaskKind>,
    pub title: String,
    pub source: Option<String>,
    pub description: Option<String>,
    pub priority: Option<String>,
    pub severity: Option<String>,
    pub status: String,
    pub category: Option<String>,
    pub tags: Vec<String>,
    pub version: Option<String>,
    pub version_id: Option<String>,
    pub create_time: String,
    pub update_time: String,
    pub acceptance: Option<String>,
    pub repro_steps: Option<String>,
    pub environment: Option<String>,
    pub expected: Option<String>,
    pub actual: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VersionItem {
    pub id: String,
    pub project_id: String,
    pub version: String,
    pub status: String,
    pub planned_at: Option<String>,
    pub release_at: Option<String>,
    pub notes: Option<String>,
    pub download_url: Option<String>,
    pub channel_type: Option<String>,
    pub device_type: Option<String>,
    pub create_time: String,
    pub update_time: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InspirationItem {
    pub id: String,
    pub project_id: String,
    pub content: String,
    pub source: Option<String>,
    pub status: String,
    pub tags: Vec<String>,
    pub requirement_id: Option<String>,
    pub create_time: String,
    pub update_time: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MaterialItem {
    pub id: String,
    pub project_id: String,
    pub rel_path: String,
    pub name: String,
    pub kind: String,
    pub note: Option<String>,
    pub create_time: String,
    pub update_time: String,
    pub size: i64,
    pub tags: Vec<String>,
    pub source: Option<String>,
    pub folder_id: Option<String>,
    pub folder_name: String,
    pub rating: Option<i64>,
    pub status: Option<String>,
}

/// Aggregated numbers for the project overview ("数据" tab).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectOverview {
    pub requirements_total: i64,
    pub requirements_done: i64,
    pub bugs_total: i64,
    pub bugs_verified: i64,
    pub versions_total: i64,
    pub latest_version: Option<String>,
    pub inspirations_total: i64,
    pub inspirations_adopted: i64,
    pub materials_total: i64,
    pub folders_total: i64,
    pub repos_total: i64,
}

impl ProjectOverview {
    /// "还要动手的" requirements — the big number on the overview card.
    pub fn requirements_open(&self) -> i64 {
        self.requirements_total - self.requirements_done
    }
    /// Bugs that are not verified yet.
    pub fn bugs_open(&self) -> i64 {
        self.bugs_total - self.bugs_verified
    }
    pub fn inspirations_open(&self) -> i64 {
        self.inspirations_total - self.inspirations_adopted
    }
}

/// One x-axis bucket for the created/completed trend charts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrendPoint {
    /// Stable key (local calendar date, or `w-<date>` for weekly buckets).
    pub key: String,
    /// `M/D` label shown under the x axis.
    pub label: String,
    pub req: i64,
    pub bug: i64,
    pub ins: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrendData {
    pub created: Vec<TrendPoint>,
    pub completed: Vec<TrendPoint>,
    /// Counts for the last 7 days, oldest first, for the KPI card mini bars.
    pub spark7_req: Vec<i64>,
    pub spark7_bug: Vec<i64>,
    pub spark7_ins: Vec<i64>,
}

/// Input for creating a project from the Rust client. Only `name` is required.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NewProject {
    pub name: String,
    pub description: String,
    pub category: String,
    pub directory: Option<String>,
    pub types: Vec<String>,
    pub languages: Vec<String>,
    pub vault_root: Option<String>,
}

/// Editable fields of a version container (the old app's `db_versions` row).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VersionDraft {
    pub version: String,
    pub status: String,
    pub planned_at: Option<String>,
    pub notes: Option<String>,
}

/// One row from `db_version_builds`: a release / test build attached to a
/// version container. `build_number` is a string because the old client uses
/// both numeric ("1", "2") and dotted labels ("v0.26.0").
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VersionBuild {
    pub id: String,
    pub project_id: String,
    pub version_id: String,
    pub kind: String,
    pub build_number: String,
    pub download_url: Option<String>,
    pub released_at: String,
    pub notes: Option<String>,
    pub channel_type: Option<String>,
    pub device_type: Option<String>,
    pub create_time: String,
    pub update_time: String,
}

/// One row from `db_project_repos`: a local folder / git repo bound to a project.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectRepo {
    pub project_id: String,
    pub path: String,
    pub source: String,
    pub kind: String,
    pub update_time: String,
}

/// One item from the cached `db_discovery` feed (GitHub trending etc.).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiscoveryItem {
    pub uid: String,
    pub source: String,
    pub title: String,
    pub author: String,
    pub url: String,
    pub description: String,
    pub lang: String,
    pub metric: String,
    pub forks: Option<String>,
}

/// Explicit MCP knowledge-base access restriction (`db_vault_permissions`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VaultPermission {
    pub project_id: String,
    pub path: String,
    pub kind: String,
    pub deny_read: bool,
    pub deny_write: bool,
    pub vault_root: String,
    pub update_time: String,
}

/// One entry of a task's JSON `attachments` column (read-only in the Rust UI for now).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TaskAttachment {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub path: String,
}
