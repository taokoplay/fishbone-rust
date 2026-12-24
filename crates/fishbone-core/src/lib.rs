//! FishBone domain core — the UI-agnostic data layer for the Rust rewrite.
//!
//! It reads the same SQLite database as the Electron client and exposes
//! plain serde models. No GPUI type is allowed in this crate.

pub mod activity;
pub mod db;
pub mod mcp;
pub mod model;
pub mod stats;
pub mod vault;
pub mod version;

pub use db::{FishboneDb, json_string_vec};
pub use model::{
    DiscoveryItem, InspirationItem, MaterialItem, NewProject, Project, ProjectOverview,
    ProjectRepo, TaskAttachment, TaskItem, TaskKind, TrendData, TrendPoint, VaultPermission,
    VersionBuild, VersionDraft, VersionItem,
};
pub use version::{compare_version_numbers, normalize_version_input};
