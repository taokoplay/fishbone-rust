//! Read-only access to the existing Electron FishBone SQLite database.
//!
//! The new Rust app reads the very same database and schema, so project data
//! stays compatible during the rewrite. Writes will land behind the same
//! repository API later; this first slice is intentionally read-only.

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Local, SecondsFormat, Utc};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::Value;
use uuid::Uuid;

use crate::model::{
    DiscoveryItem, InspirationItem, MaterialItem, NewProject, Project, ProjectOverview,
    ProjectRepo, TaskAttachment, TaskItem, TaskKind, TrendData, VaultPermission, VersionBuild,
    VersionDraft, VersionItem,
};
use crate::stats::{BuildTrendInput, build_completed, build_created, spark_last_7};
use crate::version::{compare_version_numbers, normalize_version_input};

pub struct FishboneDb {
    conn: Connection,
    path: PathBuf,
}

impl FishboneDb {
    /// Open the database for reading and writing (the same file the Electron
    /// client uses). A short busy timeout avoids an instant SQLITE_BUSY when
    /// the old client is writing at the same time.
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let conn = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(Duration::from_millis(1500))?;
        Ok(Self { conn, path })
    }

    /// Read-only connection for inspection / tests.
    pub fn open_read_only(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let conn = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Ok(Self { conn, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Default FishBone user-data database, matching Electron's `userData`:
    /// macOS `~/Library/Application Support/FishBone`, Windows `%APPDATA%\FishBone`
    /// and Linux `~/.config/FishBone`.
    pub fn default_database_path() -> Option<PathBuf> {
        if let Some(path) = std::env::var_os("FISHBONE_DB") {
            return Some(PathBuf::from(path));
        }
        if cfg!(target_os = "macos") || cfg!(target_os = "windows") {
            dirs::data_dir().map(|dir| dir.join("FishBone").join("fishbone.sqlite"))
        } else {
            dirs::config_dir().map(|dir| dir.join("FishBone").join("fishbone.sqlite"))
        }
    }

    pub fn projects(&self) -> rusqlite::Result<Vec<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, description, icon, status, category, types, languages, directory, vaultRoot, createTime, updateTime, memory
             FROM db_projects ORDER BY updateTime DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Project {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                icon: row.get(3)?,
                status: row.get(4)?,
                category: row.get(5)?,
                types: json_string_vec(row.get_ref(6)?.as_str().unwrap_or("")),
                languages: json_string_vec(row.get_ref(7)?.as_str().unwrap_or("")),
                directory: row.get(8)?,
                vault_root: row.get(9)?,
                create_time: row.get(10)?,
                update_time: row.get(11)?,
                memory: row.get::<_, Option<String>>(12)?.unwrap_or_default(),
            })
        })?;
        rows.collect()
    }

    pub fn project(&self, id: &str) -> rusqlite::Result<Option<Project>> {
        Ok(self.projects()?.into_iter().find(|p| p.id == id))
    }

    pub fn categories(&self) -> rusqlite::Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT name FROM db_project_categories ORDER BY name")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect()
    }

    pub fn overview(&self, project_id: &str) -> rusqlite::Result<ProjectOverview> {
        let requirements_total: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM db_requirements WHERE projectId = ?1",
            [project_id],
            |r| r.get(0),
        )?;
        let requirements_done: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM db_requirements WHERE projectId = ?1 AND status = 'done'",
            [project_id],
            |r| r.get(0),
        )?;
        let bugs_total: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM db_bugs WHERE projectId = ?1",
            [project_id],
            |r| r.get(0),
        )?;
        let bugs_verified: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM db_bugs WHERE projectId = ?1 AND status = 'verified'",
            [project_id],
            |r| r.get(0),
        )?;

        let versions = self.versions(project_id)?;
        let latest_version = versions
            .iter()
            .map(|v| v.version.as_str())
            .reduce(|latest, current| {
                if compare_version_numbers(current, latest).is_gt() {
                    current
                } else {
                    latest
                }
            })
            .map(str::to_string);

        let inspirations_total: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM db_inspirations WHERE projectId = ?1",
            [project_id],
            |r| r.get(0),
        )?;
        let inspirations_adopted: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM db_inspirations WHERE projectId = ?1 AND status = 'adopted'",
            [project_id],
            |r| r.get(0),
        )?;
        let materials_total: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM db_materials WHERE projectId = ?1",
            [project_id],
            |r| r.get(0),
        )?;
        let folders_total: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM db_material_folders WHERE projectId = ?1",
            [project_id],
            |r| r.get(0),
        )?;
        let repos_total: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM db_project_repos WHERE projectId = ?1",
            [project_id],
            |r| r.get(0),
        )?;

        Ok(ProjectOverview {
            requirements_total,
            requirements_done,
            bugs_total,
            bugs_verified,
            versions_total: versions.len() as i64,
            latest_version,
            inspirations_total,
            inspirations_adopted,
            materials_total,
            folders_total,
            repos_total,
        })
    }

    pub fn requirements(&self, project_id: &str) -> rusqlite::Result<Vec<TaskItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, projectId, title, source, description, priority, status, category, tags, version, versionId, createTime, updateTime, acceptance
             FROM db_requirements WHERE projectId = ?1 ORDER BY createTime DESC",
        )?;
        let rows = stmt.query_map([project_id], |row| {
            Ok(TaskItem {
                id: row.get(0)?,
                project_id: row.get(1)?,
                kind: Some(TaskKind::Requirement),
                title: row.get(2)?,
                source: row.get(3)?,
                description: row.get(4)?,
                priority: row.get(5)?,
                severity: None,
                status: row.get(6)?,
                category: row.get(7)?,
                tags: json_string_vec(row.get_ref(8)?.as_str().unwrap_or("")),
                version: row.get(9)?,
                version_id: row.get(10)?,
                create_time: row.get(11)?,
                update_time: row.get(12)?,
                acceptance: row.get(13)?,
                repro_steps: None,
                environment: None,
                expected: None,
                actual: None,
            })
        })?;
        rows.collect()
    }

    /// All requirements across every project (Cockpit / global dashboards).
    pub fn all_requirements(&self) -> rusqlite::Result<Vec<TaskItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, projectId, title, source, description, priority, status, category, tags, version, versionId, createTime, updateTime, acceptance
             FROM db_requirements ORDER BY createTime DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(TaskItem {
                id: row.get(0)?,
                project_id: row.get(1)?,
                kind: Some(TaskKind::Requirement),
                title: row.get(2)?,
                source: row.get(3)?,
                description: row.get(4)?,
                priority: row.get(5)?,
                severity: None,
                status: row.get(6)?,
                category: row.get(7)?,
                tags: json_string_vec(row.get_ref(8)?.as_str().unwrap_or("")),
                version: row.get(9)?,
                version_id: row.get(10)?,
                create_time: row.get(11)?,
                update_time: row.get(12)?,
                acceptance: row.get(13)?,
                repro_steps: None,
                environment: None,
                expected: None,
                actual: None,
            })
        })?;
        rows.collect()
    }

    /// All BUGs across every project.
    pub fn all_bugs(&self) -> rusqlite::Result<Vec<TaskItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, projectId, title, source, description, severity, status, category, tags, version, versionId, createTime, updateTime, acceptance, environment, reproSteps, expected, actual
             FROM db_bugs ORDER BY createTime DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(TaskItem {
                id: row.get(0)?,
                project_id: row.get(1)?,
                kind: Some(TaskKind::Bug),
                title: row.get(2)?,
                source: row.get(3)?,
                description: row.get(4)?,
                priority: None,
                severity: row.get(5)?,
                status: row.get(6)?,
                category: row.get(7)?,
                tags: json_string_vec(row.get_ref(8)?.as_str().unwrap_or("")),
                version: row.get(9)?,
                version_id: row.get(10)?,
                create_time: row.get(11)?,
                update_time: row.get(12)?,
                acceptance: row.get(13)?,
                environment: row.get(14)?,
                repro_steps: row.get(15)?,
                expected: row.get(16)?,
                actual: row.get(17)?,
            })
        })?;
        rows.collect()
    }

    pub fn bugs(&self, project_id: &str) -> rusqlite::Result<Vec<TaskItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, projectId, title, source, description, severity, status, category, tags, version, versionId, createTime, updateTime, acceptance, environment, reproSteps, expected, actual
             FROM db_bugs WHERE projectId = ?1 ORDER BY createTime DESC",
        )?;
        let rows = stmt.query_map([project_id], |row| {
            Ok(TaskItem {
                id: row.get(0)?,
                project_id: row.get(1)?,
                kind: Some(TaskKind::Bug),
                title: row.get(2)?,
                source: row.get(3)?,
                description: row.get(4)?,
                priority: None,
                severity: row.get(5)?,
                status: row.get(6)?,
                category: row.get(7)?,
                tags: json_string_vec(row.get_ref(8)?.as_str().unwrap_or("")),
                version: row.get(9)?,
                version_id: row.get(10)?,
                create_time: row.get(11)?,
                update_time: row.get(12)?,
                acceptance: row.get(13)?,
                environment: row.get(14)?,
                repro_steps: row.get(15)?,
                expected: row.get(16)?,
                actual: row.get(17)?,
            })
        })?;
        rows.collect()
    }

    pub fn versions(&self, project_id: &str) -> rusqlite::Result<Vec<VersionItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, projectId, version, status, plannedAt, releaseAt, notes, downloadUrl, channelType, deviceType, createTime, updateTime
             FROM db_versions WHERE projectId = ?1",
        )?;
        let rows = stmt.query_map([project_id], |row| {
            Ok(VersionItem {
                id: row.get(0)?,
                project_id: row.get(1)?,
                version: row.get(2)?,
                status: row.get(3)?,
                planned_at: row.get(4)?,
                release_at: row.get(5)?,
                notes: row.get(6)?,
                download_url: row.get(7)?,
                channel_type: row.get(8)?,
                device_type: row.get(9)?,
                create_time: row.get(10)?,
                update_time: row.get(11)?,
            })
        })?;
        let mut versions: Vec<VersionItem> = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        versions.sort_by(|a, b| compare_version_numbers(&b.version, &a.version));
        Ok(versions)
    }

    /// All version containers across every project (cross-project search).
    pub fn all_versions(&self) -> rusqlite::Result<Vec<VersionItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, projectId, version, status, plannedAt, releaseAt, notes, downloadUrl, channelType, deviceType, createTime, updateTime
             FROM db_versions",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(VersionItem {
                id: row.get(0)?,
                project_id: row.get(1)?,
                version: row.get(2)?,
                status: row.get(3)?,
                planned_at: row.get(4)?,
                release_at: row.get(5)?,
                notes: row.get(6)?,
                download_url: row.get(7)?,
                channel_type: row.get(8)?,
                device_type: row.get(9)?,
                create_time: row.get(10)?,
                update_time: row.get(11)?,
            })
        })?;
        let mut versions: Vec<VersionItem> = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        versions.sort_by(|a, b| compare_version_numbers(&b.version, &a.version));
        Ok(versions)
    }

    pub fn inspirations(&self, project_id: &str) -> rusqlite::Result<Vec<InspirationItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, projectId, COALESCE(content, ''), source, status, tags, requirementId, createTime, updateTime
             FROM db_inspirations WHERE projectId = ?1 ORDER BY createTime DESC",
        )?;
        let rows = stmt.query_map([project_id], |row| {
            Ok(InspirationItem {
                id: row.get(0)?,
                project_id: row.get(1)?,
                content: row.get(2)?,
                source: row.get(3)?,
                status: row.get(4)?,
                tags: json_string_vec(row.get_ref(5)?.as_str().unwrap_or("")),
                requirement_id: row.get(6)?,
                create_time: row.get(7)?,
                update_time: row.get(8)?,
            })
        })?;
        rows.collect()
    }

    /// Create an inspiration in a project (or global pool when `project_id` is empty).
    pub fn create_inspiration(
        &self,
        project_id: &str,
        content: &str,
        source: Option<&str>,
        tags: &[String],
    ) -> rusqlite::Result<String> {
        let id = Uuid::new_v4().to_string();
        let now = Self::now_iso();
        let tags_json = if tags.is_empty() {
            None
        } else {
            Some(serde_json::to_string(tags).unwrap_or_default())
        };
        let source = source.map(str::trim).filter(|value| !value.is_empty());
        self.conn.execute(
            "INSERT INTO db_inspirations (id, projectId, content, source, status, tags, createTime, updateTime)
             VALUES (?1, ?2, ?3, ?4, 'storage', ?5, ?6, ?7)",
            rusqlite::params![id, project_id, content, source, tags_json, now, now],
        )?;
        Ok(id)
    }

    /// Edit an inspiration's project, content, source and tags.
    pub fn update_inspiration(
        &self,
        id: &str,
        project_id: &str,
        content: &str,
        source: Option<&str>,
        tags: &[String],
    ) -> rusqlite::Result<usize> {
        let tags_json = if tags.is_empty() {
            None
        } else {
            Some(serde_json::to_string(tags).unwrap_or_default())
        };
        let source = source.map(str::trim).filter(|value| !value.is_empty());
        self.conn.execute(
            "UPDATE db_inspirations SET projectId = ?1, content = ?2, source = ?3, tags = ?4, updateTime = ?5 WHERE id = ?6",
            rusqlite::params![project_id, content, source, tags_json, Self::now_iso(), id],
        )
    }

    /// Change an inspiration's status: storage / adopted / dropped.
    pub fn update_inspiration_status(&self, id: &str, status: &str) -> rusqlite::Result<usize> {
        if !matches!(status, "storage" | "adopted" | "dropped") {
            return Err(rusqlite::Error::InvalidParameterName(format!(
                "非法灵感状态：{status}"
            )));
        }
        self.conn.execute(
            "UPDATE db_inspirations SET status = ?1, updateTime = ?2 WHERE id = ?3",
            rusqlite::params![status, Self::now_iso(), id],
        )
    }

    /// All inspirations across every project (global inspiration pool).
    pub fn all_inspirations(&self) -> rusqlite::Result<Vec<InspirationItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, projectId, COALESCE(content, ''), source, status, tags, requirementId, createTime, updateTime
             FROM db_inspirations ORDER BY createTime DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(InspirationItem {
                id: row.get(0)?,
                project_id: row.get(1)?,
                content: row.get(2)?,
                source: row.get(3)?,
                status: row.get(4)?,
                tags: json_string_vec(row.get_ref(5)?.as_str().unwrap_or("")),
                requirement_id: row.get(6)?,
                create_time: row.get(7)?,
                update_time: row.get(8)?,
            })
        })?;
        rows.collect()
    }

    pub fn materials(&self, project_id: &str) -> rusqlite::Result<Vec<MaterialItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT m.id, m.projectId, m.relPath, m.name, m.kind, m.note, m.createTime, m.updateTime,
                    COALESCE(m.size, 0), m.tags, m.source, m.folderId, COALESCE(f.name, ''), m.rating, m.status
             FROM db_materials m LEFT JOIN db_material_folders f ON f.id = m.folderId
             WHERE m.projectId = ?1 ORDER BY m.updateTime DESC",
        )?;
        let rows = stmt.query_map([project_id], material_from_row)?;
        rows.collect()
    }

    /// All material-collection items (the old app stores them globally with an
    /// empty projectId). Joins the folder name for display.
    pub fn all_materials(&self) -> rusqlite::Result<Vec<MaterialItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT m.id, m.projectId, m.relPath, m.name, m.kind, m.note, m.createTime, m.updateTime,
                    COALESCE(m.size, 0), m.tags, m.source, m.folderId, COALESCE(f.name, ''), m.rating, m.status
             FROM db_materials m LEFT JOIN db_material_folders f ON f.id = m.folderId
             ORDER BY m.updateTime DESC",
        )?;
        let rows = stmt.query_map([], material_from_row)?;
        rows.collect()
    }

    /// Created/completed trends for the 7/14/30/90-day window plus seven-day
    /// sparkline bars. `now` is injected so tests stay deterministic.
    pub fn trend(
        &self,
        project_id: &str,
        window_days: u32,
        now: DateTime<Local>,
    ) -> rusqlite::Result<TrendData> {
        let req_created: Vec<String> = self
            .conn
            .prepare("SELECT createTime FROM db_requirements WHERE projectId = ?1")?
            .query_map([project_id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let bug_created: Vec<String> = self
            .conn
            .prepare("SELECT createTime FROM db_bugs WHERE projectId = ?1")?
            .query_map([project_id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let ins_created: Vec<String> = self
            .conn
            .prepare("SELECT createTime FROM db_inspirations WHERE projectId = ?1")?
            .query_map([project_id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let req_done: Vec<String> = self
            .conn
            .prepare(
                "SELECT updateTime FROM db_requirements WHERE projectId = ?1 AND status = 'done'",
            )?
            .query_map([project_id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let bug_verified: Vec<String> = self
            .conn
            .prepare("SELECT updateTime FROM db_bugs WHERE projectId = ?1 AND status = 'verified'")?
            .query_map([project_id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let input = BuildTrendInput {
            req_created: req_created.clone(),
            bug_created: bug_created.clone(),
            ins_created: ins_created.clone(),
            req_done,
            bug_verified,
            window_days,
        };

        Ok(TrendData {
            created: build_created(&input, now),
            completed: build_completed(&input, now),
            spark7_req: spark_last_7(&req_created, now),
            spark7_bug: spark_last_7(&bug_created, now),
            spark7_ins: spark_last_7(&ins_created, now),
        })
    }

    // ───────────────────────── write operations ─────────────────────────

    fn now_iso() -> String {
        Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
    }

    fn rank_of_task_level(level: &str) -> i64 {
        match level.trim().to_ascii_uppercase().as_str() {
            "P0" | "BLOCKER" | "致命" => 0,
            "P1" | "CRITICAL" | "严重" => 1,
            "P2" | "MAJOR" | "一般" => 2,
            "P3" | "MINOR" | "轻微" => 3,
            _ => 9,
        }
    }

    /// Insert a requirement or BUG with the minimum fields the new-task dialog
    /// collects. Status defaults match the Electron client (`inbox` / `open`).
    /// Returns the new row id.
    pub fn create_task(
        &self,
        project_id: &str,
        kind: TaskKind,
        title: &str,
        description: &str,
        level: &str,
        category: Option<&str>,
        tags: &[String],
    ) -> rusqlite::Result<String> {
        let id = Uuid::new_v4().to_string();
        let now = Self::now_iso();
        let tags_json = if tags.is_empty() {
            None
        } else {
            Some(serde_json::to_string(tags).unwrap_or_default())
        };
        let description_opt = if description.trim().is_empty() {
            None
        } else {
            Some(description)
        };
        let category_opt = category.filter(|value| !value.trim().is_empty());
        let rank = Self::rank_of_task_level(level);

        match kind {
            TaskKind::Requirement => {
                let priority = if matches!(level, "P0" | "P1" | "P2" | "P3") {
                    level
                } else {
                    "P2"
                };
                self.conn.execute(
                    "INSERT INTO db_requirements (id, projectId, title, description, priority, status, category, tags, createTime, updateTime, priorityRank)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'inbox', ?6, ?7, ?8, ?9, ?10)",
                    rusqlite::params![id, project_id, title, description_opt, priority, category_opt, tags_json, now, now, rank],
                )?;
            }
            TaskKind::Bug => {
                let severity = match level {
                    "blocker" | "critical" | "major" | "minor" => level,
                    _ => "major",
                };
                self.conn.execute(
                    "INSERT INTO db_bugs (id, projectId, title, description, severity, status, category, tags, createTime, updateTime, priorityRank)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'open', ?6, ?7, ?8, ?9, ?10)",
                    rusqlite::params![id, project_id, title, description_opt, severity, category_opt, tags_json, now, now, rank],
                )?;
            }
        }
        Ok(id)
    }

    /// Update only the status of a task (quick status change in the detail dialog).
    pub fn update_task_status(
        &self,
        kind: TaskKind,
        id: &str,
        status: &str,
    ) -> rusqlite::Result<usize> {
        let table = match kind {
            TaskKind::Requirement => "db_requirements",
            TaskKind::Bug => "db_bugs",
        };
        let sql = format!("UPDATE {table} SET status = ?1, updateTime = ?2 WHERE id = ?3");
        self.conn
            .execute(&sql, rusqlite::params![status, Self::now_iso(), id])
    }

    /// Delete a task. Deleting a requirement also clears the inspiration link
    /// that pointed at it, mirroring the Electron client's deleteRequirement.
    pub fn delete_task(&self, kind: TaskKind, id: &str) -> rusqlite::Result<()> {
        match kind {
            TaskKind::Requirement => {
                self.conn.execute(
                    "UPDATE db_inspirations SET requirementId = NULL, updateTime = ?1 WHERE requirementId = ?2",
                    rusqlite::params![Self::now_iso(), id],
                )?;
                self.conn
                    .execute("DELETE FROM db_requirements WHERE id = ?1", [id])?;
            }
            TaskKind::Bug => {
                self.conn
                    .execute("DELETE FROM db_bugs WHERE id = ?1", [id])?;
            }
        }
        Ok(())
    }

    /// Update the editable fields of a task used by the detail dialog.
    /// `priority` is the requirement priority (P0..P3) or bug severity
    /// (blocker/critical/major/minor); pass `None` to keep it untouched.
    #[allow(clippy::too_many_arguments)]
    pub fn update_task_fields(
        &self,
        kind: TaskKind,
        id: &str,
        title: &str,
        description: &str,
        level: Option<&str>,
        status: &str,
        category: Option<&str>,
        tags: &[String],
    ) -> rusqlite::Result<usize> {
        let table = match kind {
            TaskKind::Requirement => "db_requirements",
            TaskKind::Bug => "db_bugs",
        };
        let level_column = if kind == TaskKind::Requirement {
            "priority"
        } else {
            "severity"
        };
        let default_level = if kind == TaskKind::Requirement {
            "P2"
        } else {
            "major"
        };
        let level_value = level
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(default_level);
        let tags_json = if tags.is_empty() {
            None
        } else {
            Some(serde_json::to_string(tags).unwrap_or_default())
        };
        let description_opt = if description.trim().is_empty() {
            None
        } else {
            Some(description)
        };
        let sql = format!(
            "UPDATE {table} SET title = ?1, description = ?2, {level_column} = ?3, status = ?4, category = ?5, tags = ?6, updateTime = ?7, priorityRank = ?8 WHERE id = ?9"
        );
        self.conn.execute(
            &sql,
            rusqlite::params![
                title,
                description_opt,
                level_value,
                status,
                category.filter(|value| !value.trim().is_empty()),
                tags_json,
                Self::now_iso(),
                Self::rank_of_task_level(level_value),
                id
            ],
        )
    }

    /// Create a new project row. The directory is only stored — callers own
    /// any filesystem setup (the old app's .fishbone marker etc.).
    pub fn create_project(&self, draft: &NewProject) -> rusqlite::Result<String> {
        let id = Uuid::new_v4().to_string();
        let now = Self::now_iso();
        let types_json = if draft.types.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&draft.types).unwrap_or_default())
        };
        let languages_json = if draft.languages.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&draft.languages).unwrap_or_default())
        };
        let directory = draft
            .directory
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let vault_root = draft
            .vault_root
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        self.conn.execute(
            "INSERT INTO db_projects (id, name, description, icon, status, createTime, updateTime, directory, types, vaultRoot, category, languages, memory)
             VALUES (?1, ?2, ?3, NULL, 'active', ?4, ?5, ?6, ?7, ?8, ?9, ?10, '')",
            rusqlite::params![
                id,
                draft.name.trim(),
                draft.description,
                now,
                now,
                directory,
                types_json,
                vault_root,
                draft.category.trim(),
                languages_json
            ],
        )?;
        Ok(id)
    }

    /// Update the basic project identity shown in the project editor. Does not
    /// touch icon, meta or memory.
    pub fn update_project_basics(&self, id: &str, draft: &NewProject) -> rusqlite::Result<usize> {
        let now = Self::now_iso();
        let types_json = if draft.types.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&draft.types).unwrap_or_default())
        };
        let languages_json = if draft.languages.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&draft.languages).unwrap_or_default())
        };
        let directory = draft
            .directory
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let vault_root = draft
            .vault_root
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        self.conn.execute(
            "UPDATE db_projects SET name = ?1, description = ?2, category = ?3, directory = ?4, types = ?5, languages = ?6, vaultRoot = ?7, updateTime = ?8 WHERE id = ?9",
            rusqlite::params![
                draft.name.trim(),
                draft.description,
                draft.category.trim(),
                directory,
                types_json,
                languages_json,
                vault_root,
                now,
                id
            ],
        )
    }

    // ───────────────────────── version containers ─────────────────────────

    fn version_status_is_valid(status: &str) -> bool {
        matches!(
            status,
            "planning" | "developing" | "testing" | "released" | "deprecated"
        )
    }

    /// Insert a version container. Returns the new row id. `status` must be
    /// one of planning/developing/testing/released/deprecated.
    pub fn create_version(
        &self,
        project_id: &str,
        draft: &VersionDraft,
    ) -> rusqlite::Result<String> {
        let Some(version) = normalize_version_input(&draft.version) else {
            return Err(rusqlite::Error::InvalidParameterName(
                "版本号格式应为三段数字，例如 0.2.0（可带 v 前缀）".into(),
            ));
        };
        let status = if Self::version_status_is_valid(&draft.status) {
            draft.status.as_str()
        } else {
            "planning"
        };
        let now = Self::now_iso();
        let release_at = if status == "released" {
            Some(now.clone())
        } else {
            None
        };
        let planned_at = draft
            .planned_at
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let notes = draft
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let id = Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT INTO db_versions (id, projectId, version, status, plannedAt, releaseAt, notes, createTime, updateTime)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![id, project_id, version, status, planned_at, release_at, notes, now, now],
        )?;
        Ok(id)
    }

    /// Update the container's basic fields and keep the task text snapshots
    /// (`db_requirements.version`, `db_bugs.version`) in sync when renamed.
    pub fn update_version(&self, id: &str, draft: &VersionDraft) -> rusqlite::Result<usize> {
        let Some(version) = normalize_version_input(&draft.version) else {
            return Err(rusqlite::Error::InvalidParameterName(
                "版本号格式应为三段数字，例如 0.2.0（可带 v 前缀）".into(),
            ));
        };
        let current: Option<(String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT version, releaseAt FROM db_versions WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((current_version, current_release)) = current else {
            return Ok(0);
        };

        let status = if Self::version_status_is_valid(&draft.status) {
            draft.status.as_str()
        } else {
            "planning"
        };
        let now = Self::now_iso();
        let release_at = if status == "released" && current_release.is_none() {
            Some(now.clone())
        } else {
            current_release
        };
        let planned_at = draft
            .planned_at
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let notes = draft
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        self.conn.execute(
            "UPDATE db_versions SET version = ?1, status = ?2, plannedAt = ?3, releaseAt = ?4, notes = ?5, updateTime = ?6 WHERE id = ?7",
            rusqlite::params![version, status, planned_at, release_at, notes, now, id],
        )?;
        if version != current_version {
            self.conn.execute(
                "UPDATE db_requirements SET version = ?1 WHERE versionId = ?2",
                rusqlite::params![version, id],
            )?;
            self.conn.execute(
                "UPDATE db_bugs SET version = ?1 WHERE versionId = ?2",
                rusqlite::params![version, id],
            )?;
        }
        Ok(1)
    }

    /// Delete a version container and unlink its tasks/builds, mirroring the
    /// Electron app's removeVersionContainer.
    pub fn delete_version(&self, id: &str) -> rusqlite::Result<()> {
        for table in ["db_requirements", "db_bugs"] {
            let sql =
                format!("UPDATE {table} SET versionId = NULL, version = NULL WHERE versionId = ?1");
            self.conn.execute(&sql, [id])?;
            let sql = format!(
                "UPDATE {table} SET buildId = NULL WHERE buildId IN (SELECT id FROM db_version_builds WHERE versionId = ?1)"
            );
            self.conn.execute(&sql, [id])?;
        }
        self.conn
            .execute("DELETE FROM db_version_builds WHERE versionId = ?1", [id])?;
        self.conn
            .execute("DELETE FROM db_version_copy WHERE versionId = ?1", [id])?;
        self.conn
            .execute("DELETE FROM db_versions WHERE id = ?1", [id])?;
        Ok(())
    }

    // ───────────────────────── version builds ─────────────────────────

    /// All builds for a project, newest release first. UI groups them by
    /// `version_id`.
    pub fn version_builds(&self, project_id: &str) -> rusqlite::Result<Vec<VersionBuild>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, projectId, versionId, kind, buildNumber, downloadUrl, releasedAt, notes, channelType, deviceType, createTime, updateTime
             FROM db_version_builds WHERE projectId = ?1 ORDER BY releasedAt DESC, createTime DESC",
        )?;
        let rows = stmt.query_map([project_id], |row| {
            // SQLite stores mixed integers and strings in this INTEGER-affinity
            // column ("1", "v0.26.0"); the old client always read it as String.
            let build_number = match row.get_ref(4)? {
                rusqlite::types::ValueRef::Text(text) => String::from_utf8_lossy(text).to_string(),
                rusqlite::types::ValueRef::Integer(value) => value.to_string(),
                rusqlite::types::ValueRef::Real(value) => value.to_string(),
                _ => String::new(),
            };
            Ok(VersionBuild {
                id: row.get(0)?,
                project_id: row.get(1)?,
                version_id: row.get(2)?,
                kind: row.get(3)?,
                build_number,
                download_url: row.get(5)?,
                released_at: row.get(6)?,
                notes: row.get(7)?,
                channel_type: row.get(8)?,
                device_type: row.get(9)?,
                create_time: row.get(10)?,
                update_time: row.get(11)?,
            })
        })?;
        rows.collect()
    }

    /// Insert a build row. `kind` is internal / beta / production; defaults to
    /// internal when invalid. `released_at` defaults to now when empty.
    pub fn create_version_build(
        &self,
        project_id: &str,
        version_id: &str,
        kind: &str,
        build_number: &str,
        released_at: &str,
        notes: Option<&str>,
    ) -> rusqlite::Result<String> {
        let kind = match kind {
            "internal" | "beta" | "production" => kind,
            _ => "internal",
        };
        let released_at = if released_at.trim().is_empty() {
            Self::now_iso()
        } else {
            released_at.trim().to_string()
        };
        let notes = notes.map(str::trim).filter(|value| !value.is_empty());
        let id = Uuid::new_v4().to_string();
        let now = Self::now_iso();
        self.conn.execute(
            "INSERT INTO db_version_builds (id, projectId, versionId, kind, buildNumber, releasedAt, createTime, updateTime, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![id, project_id, version_id, kind, build_number.trim(), released_at, now, now, notes],
        )?;
        Ok(id)
    }

    /// Remove one build row.
    pub fn delete_version_build(&self, id: &str) -> rusqlite::Result<usize> {
        self.conn
            .execute("DELETE FROM db_version_builds WHERE id = ?1", [id])
    }

    /// Update a project's Markdown memory (the "项目记忆" tab / MCP context).
    pub fn update_project_memory(&self, id: &str, memory: &str) -> rusqlite::Result<usize> {
        self.conn.execute(
            "UPDATE db_projects SET memory = ?1, updateTime = ?2 WHERE id = ?3",
            rusqlite::params![memory, Self::now_iso(), id],
        )
    }

    /// Add (or ignore) a project category used by the settings page.
    pub fn add_project_category(&self, name: &str) -> rusqlite::Result<usize> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(0);
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO db_project_categories(name) VALUES (?1)",
            [name],
        )
    }

    /// Delete a project category. Projects keep their stored category text.
    pub fn delete_project_category(&self, name: &str) -> rusqlite::Result<usize> {
        self.conn
            .execute("DELETE FROM db_project_categories WHERE name = ?1", [name])
    }

    /// Local repositories / folders bound to a project (`db_project_repos`).
    pub fn project_repos(&self, project_id: &str) -> rusqlite::Result<Vec<ProjectRepo>> {
        let mut stmt = self.conn.prepare(
            "SELECT projectId, path, source, kind, updateTime FROM db_project_repos WHERE projectId = ?1 ORDER BY updateTime DESC",
        )?;
        let rows = stmt.query_map([project_id], |row| {
            Ok(ProjectRepo {
                project_id: row.get(0)?,
                path: row.get(1)?,
                source: row.get(2)?,
                kind: row.get(3)?,
                update_time: row.get(4)?,
            })
        })?;
        rows.collect()
    }

    /// Read the richest cached discovery feed from `db_discovery` (`cache`
    /// rows are JSON blobs with an `items` array).
    pub fn discovery_items(&self) -> rusqlite::Result<Vec<DiscoveryItem>> {
        let mut stmt = self
            .conn
            .prepare("SELECT data FROM db_discovery WHERE section = 'cache'")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut best: Vec<DiscoveryItem> = Vec::new();
        for data in rows.flatten() {
            let Ok(value) = serde_json::from_str::<Value>(&data) else {
                continue;
            };
            let Some(items) = value.get("items").and_then(|items| items.as_array()) else {
                continue;
            };
            let mut parsed = Vec::new();
            for item in items {
                let text = |key: &str| {
                    item.get(key)
                        .and_then(|value| value.as_str())
                        .unwrap_or("")
                        .to_string()
                };
                let forks = item
                    .get("extra")
                    .and_then(|extra| extra.as_array())
                    .and_then(|extra| {
                        extra.iter().find(|entry| {
                            entry.get("key").and_then(|key| key.as_str()) == Some("forks")
                        })
                    })
                    .and_then(|entry| entry.get("value"))
                    .map(|value| value.as_str().unwrap_or("").to_string());
                parsed.push(DiscoveryItem {
                    uid: text("uid"),
                    source: text("src"),
                    title: text("title"),
                    author: text("author"),
                    url: text("url"),
                    description: text("description"),
                    lang: text("lang"),
                    metric: text("metric"),
                    forks,
                });
            }
            if parsed.len() > best.len() {
                best = parsed;
            }
        }
        Ok(best)
    }

    /// Delete a project, mirroring the old desktop client:
    /// inspirations are global assets and get detached (`projectId = ''`),
    /// requirements / bugs / versions / builds / copies / vault permissions are removed.
    pub fn delete_project(&self, id: &str) -> rusqlite::Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE db_inspirations SET projectId = '' WHERE projectId = ?1",
            [id],
        )?;
        for table in [
            "db_requirements",
            "db_bugs",
            "db_version_builds",
            "db_version_copy",
            "db_versions",
            "db_vault_permissions",
        ] {
            tx.execute(&format!("DELETE FROM {table} WHERE projectId = ?1"), [id])?;
        }
        let removed = tx.execute("DELETE FROM db_projects WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(removed)
    }

    /// Explicit MCP vault access restrictions across all projects.
    pub fn all_vault_permissions(&self) -> rusqlite::Result<Vec<VaultPermission>> {
        let mut stmt = self.conn.prepare(
            "SELECT projectId, path, kind, denyRead, denyWrite, vaultRoot, updateTime
             FROM db_vault_permissions ORDER BY updateTime DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(VaultPermission {
                project_id: row.get(0)?,
                path: row.get(1)?,
                kind: row.get(2)?,
                deny_read: row.get::<_, i64>(3)? != 0,
                deny_write: row.get::<_, i64>(4)? != 0,
                vault_root: row.get(5)?,
                update_time: row.get(6)?,
            })
        })?;
        rows.collect()
    }

    /// Set or clear a project's data-URL icon.
    pub fn update_project_icon(&self, id: &str, icon: Option<&str>) -> rusqlite::Result<usize> {
        self.conn.execute(
            "UPDATE db_projects SET icon = ?1, updateTime = ?2 WHERE id = ?3",
            rusqlite::params![icon, Self::now_iso(), id],
        )
    }

    /// Read a task's `attachments` JSON column (empty when none / invalid).
    pub fn task_attachments(
        &self,
        kind: TaskKind,
        id: &str,
    ) -> rusqlite::Result<Vec<TaskAttachment>> {
        let table = match kind {
            TaskKind::Requirement => "db_requirements",
            TaskKind::Bug => "db_bugs",
        };
        let raw: Option<String> = self
            .conn
            .query_row(
                &format!("SELECT attachments FROM {table} WHERE id = ?1"),
                [id],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        let Some(raw) = raw.filter(|value| !value.trim().is_empty()) else {
            return Ok(Vec::new());
        };
        Ok(serde_json::from_str::<Vec<TaskAttachment>>(&raw).unwrap_or_default())
    }

    /// Look up one metadata value from the old app's `db_meta` table.
    pub fn meta(&self, key: &str) -> rusqlite::Result<Option<String>> {
        self.conn
            .query_row("SELECT value FROM db_meta WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
    }
}

/// The Electron app stores list columns as JSON strings (`'["iOS"]'`), and
/// some older rows are empty or `null`. Tolerate all of them.
pub fn json_string_vec(raw: &str) -> Vec<String> {
    if raw.trim().is_empty() {
        return Vec::new();
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Array(items)) => items
            .into_iter()
            .filter_map(|item| match item {
                Value::String(s) => Some(s),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .collect(),
        Ok(Value::String(s)) => vec![s],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_legacy_json_lists() {
        assert_eq!(json_string_vec("[\"iOS\",\"SDK\"]"), vec!["iOS", "SDK"]);
        assert!(json_string_vec("").is_empty());
        assert!(json_string_vec("null").is_empty());
        assert!(json_string_vec("not json").is_empty());
    }
}

fn material_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MaterialItem> {
    Ok(MaterialItem {
        id: row.get(0)?,
        project_id: row.get(1)?,
        rel_path: row.get(2)?,
        name: row.get(3)?,
        kind: row.get(4)?,
        note: row.get(5)?,
        create_time: row.get(6)?,
        update_time: row.get(7)?,
        size: row.get(8)?,
        tags: json_string_vec(row.get_ref(9)?.as_str().unwrap_or("")),
        source: row.get(10)?,
        folder_id: row.get(11)?,
        folder_name: row.get(12)?,
        rating: row.get(13)?,
        status: row.get(14)?,
    })
}
