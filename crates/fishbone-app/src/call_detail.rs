//! Data loaded for the old Electron `CallRecordDetailDrawer`.
//!
//! The calls list intentionally keeps only record metadata. The drawer opens
//! the referenced project resource by id and reads the document from the
//! bound vault, mirroring the old API calls.

use std::path::Path;

use chrono::{DateTime, Local};
use fishbone_core::activity::CallRecord;
use fishbone_core::{FishboneDb, InspirationItem, Project, TaskItem, TaskKind, VersionItem};

#[derive(Clone)]
pub enum CallDetail {
    Task {
        kind: TaskKind,
        item: TaskItem,
    },
    Inspiration(InspirationItem),
    Version {
        item: VersionItem,
        builds: usize,
    },
    Document {
        title: String,
        path: String,
        updated_at: String,
        size: u64,
        content: String,
    },
    Project(Project),
}

#[derive(Clone)]
pub enum CallDetailState {
    Loading,
    Ready(CallDetail),
    Error(String),
}

#[derive(Clone)]
pub struct CallDetailView {
    pub record: CallRecord,
    pub state: CallDetailState,
}

impl CallDetailView {
    pub fn loading(record: CallRecord) -> Self {
        Self {
            record,
            state: CallDetailState::Loading,
        }
    }

    pub fn kind_label(&self) -> &'static str {
        match &self.state {
            CallDetailState::Ready(detail) => detail.kind_label(),
            _ => "调用记录",
        }
    }

    pub fn title(&self) -> String {
        match &self.state {
            CallDetailState::Ready(detail) => detail.title(),
            _ => "调用记录详情".into(),
        }
    }
}

impl CallDetail {
    pub fn kind_label(&self) -> &'static str {
        match self {
            Self::Task {
                kind: TaskKind::Requirement,
                ..
            } => "需求",
            Self::Task {
                kind: TaskKind::Bug,
                ..
            } => "BUG",
            Self::Inspiration(_) => "灵感",
            Self::Version { .. } => "版本",
            Self::Document { .. } => "文档",
            Self::Project(_) => "项目",
        }
    }

    pub fn title(&self) -> String {
        match self {
            Self::Task { item, .. } => item.title.clone(),
            Self::Inspiration(item) => {
                let first = item
                    .content
                    .lines()
                    .map(str::trim)
                    .find(|line| !line.is_empty())
                    .unwrap_or("灵感");
                if first.chars().count() > 48 {
                    format!("{}…", first.chars().take(48).collect::<String>())
                } else {
                    first.to_string()
                }
            }
            Self::Version { item, .. } => item.version.clone(),
            Self::Document { title, path, .. } => {
                if title.trim().is_empty() {
                    path.clone()
                } else {
                    title.clone()
                }
            }
            Self::Project(project) => project.name.clone(),
        }
    }
}

fn required<'a>(value: Option<&'a str>, message: &str) -> Result<&'a str, String> {
    value
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| message.to_string())
}

pub fn load_call_detail(db_path: Option<&Path>, record: &CallRecord) -> Result<CallDetail, String> {
    let db_path = db_path.ok_or_else(|| "桌面端 API 不可用".to_string())?;
    let db =
        FishboneDb::open_read_only(db_path).map_err(|error| format!("读取详情失败：{error}"))?;

    match record.subject.as_str() {
        "task" => {
            let project_id = required(record.project_id.as_deref(), "这条记录没有保存任务 ID")?;
            let resource_id = required(record.resource_id.as_deref(), "这条记录没有保存任务 ID")?;
            let requirements = db.requirements(project_id).unwrap_or_default();
            if let Some(item) = requirements.into_iter().find(|item| item.id == resource_id) {
                return Ok(CallDetail::Task {
                    kind: TaskKind::Requirement,
                    item,
                });
            }
            let bugs = db.bugs(project_id).unwrap_or_default();
            if let Some(item) = bugs.into_iter().find(|item| item.id == resource_id) {
                return Ok(CallDetail::Task {
                    kind: TaskKind::Bug,
                    item,
                });
            }
            Err("找不到这条需求 / BUG，可能已被删除".into())
        }
        "inspiration" => {
            let resource_id = required(record.resource_id.as_deref(), "这条记录没有保存灵感 ID")?;
            let items = db
                .all_inspirations()
                .map_err(|error| format!("读取灵感失败：{error}"))?;
            items
                .into_iter()
                .find(|item| item.id == resource_id)
                .map(CallDetail::Inspiration)
                .ok_or_else(|| "找不到这条灵感，可能已被删除".into())
        }
        "version" => {
            let project_id = required(record.project_id.as_deref(), "这条记录没有保存版本 ID")?;
            let resource_id = required(record.resource_id.as_deref(), "这条记录没有保存版本 ID")?;
            let versions = db
                .versions(project_id)
                .map_err(|error| format!("读取版本失败：{error}"))?;
            let item = versions
                .into_iter()
                .find(|item| item.id == resource_id)
                .ok_or_else(|| "找不到这个版本，可能已被删除".to_string())?;
            let builds = db
                .version_builds(project_id)
                .unwrap_or_default()
                .into_iter()
                .filter(|build| build.version_id == item.id)
                .count();
            Ok(CallDetail::Version { item, builds })
        }
        "document" => {
            let project_id = required(record.project_id.as_deref(), "这条记录没有保存文档路径")?;
            let path = record
                .document_path
                .as_deref()
                .or(record.resource_id.as_deref());
            let path = required(path, "这条记录没有保存文档路径")?;
            let projects = db
                .projects()
                .map_err(|error| format!("读取项目失败：{error}"))?;
            let project = projects
                .into_iter()
                .find(|project| project.id == project_id)
                .ok_or_else(|| "找不到这个项目".to_string())?;
            let root = required(project.vault_root.as_deref(), "找不到这个项目的知识库")?;
            let (relative, content, size, updated_at) = read_vault_document(root, path)?;
            let title = Path::new(&relative)
                .file_stem()
                .and_then(|value| value.to_str())
                .filter(|value| !value.trim().is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| relative.clone());
            Ok(CallDetail::Document {
                title,
                path: relative,
                updated_at,
                size,
                content,
            })
        }
        "project" => {
            let project_id = record.project_id.as_deref().filter(|id| !id.is_empty());
            let projects = db
                .projects()
                .map_err(|error| format!("读取项目失败：{error}"))?;
            projects
                .into_iter()
                .find(|project| Some(project.id.as_str()) == project_id)
                .map(CallDetail::Project)
                .ok_or_else(|| "找不到这个项目".into())
        }
        _ => Err("这条记录没有可打开的对象".into()),
    }
}

fn read_vault_document(
    root: &str,
    relative_path: &str,
) -> Result<(String, String, u64, String), String> {
    let root_path =
        std::fs::canonicalize(root).map_err(|error| format!("读取文档失败：{error}"))?;
    let candidate = root_path.join(relative_path);
    let canonical =
        std::fs::canonicalize(&candidate).map_err(|error| format!("读取文档失败：{error}"))?;
    if !canonical.starts_with(&root_path) {
        return Err("文档路径超出知识库范围".into());
    }
    let content =
        std::fs::read_to_string(&canonical).map_err(|error| format!("读取文档失败：{error}"))?;
    let metadata =
        std::fs::metadata(&canonical).map_err(|error| format!("读取文档失败：{error}"))?;
    let relative = canonical
        .strip_prefix(&root_path)
        .unwrap_or(&canonical)
        .to_string_lossy()
        .replace('\\', "/");
    let updated_at = metadata
        .modified()
        .ok()
        .map(|time| {
            let date: DateTime<Local> = time.into();
            date.format("%Y/%m/%d %H:%M:%S").to_string()
        })
        .unwrap_or_else(|| "—".into());
    Ok((relative, content, metadata.len(), updated_at))
}

#[cfg(test)]
mod tests {
    use super::read_vault_document;

    #[test]
    fn reads_markdown_inside_vault_and_rejects_paths_outside_it() {
        let root = std::env::temp_dir().join(format!(
            "fishbone-call-detail-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let docs = root.join("vault").join("docs");
        std::fs::create_dir_all(&docs).unwrap();
        let content = "# 指南\n\n正文";
        std::fs::write(docs.join("guide.md"), content).unwrap();
        std::fs::write(root.join("outside.md"), "secret").unwrap();

        let vault = root.join("vault");
        let (path, text, size, updated_at) =
            read_vault_document(vault.to_str().unwrap(), "docs/guide.md").unwrap();
        assert_eq!(path, "docs/guide.md");
        assert_eq!(text, content);
        assert_eq!(size, content.len() as u64);
        assert!(!updated_at.is_empty());
        assert!(read_vault_document(vault.to_str().unwrap(), "../outside.md").is_err());

        let _ = std::fs::remove_dir_all(&root);
    }
}
