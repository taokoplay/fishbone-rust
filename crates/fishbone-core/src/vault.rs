//! Filesystem-backed knowledge base listing (Obsidian vault).
//!
//! The Electron client reads Markdown from the bound vault directory directly.
//! This first slice offers the same directory scan: relative Markdown paths,
//! newest first. Editing and link indexing come later.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DocEntry {
    pub title: String,
    pub rel_path: String,
    pub modified_secs: u64,
    pub size: u64,
}

const SKIP_DIRS: &[&str] = &[
    ".git",
    ".obsidian",
    ".trash",
    "node_modules",
    "target",
    ".fishbone",
];
const MAX_DOCS: usize = 5000;

/// Recursively list Markdown documents in `root`, newest modified first.
/// Missing directories return an empty list rather than an error.
pub fn scan_docs(root: &Path) -> Vec<DocEntry> {
    let mut docs = Vec::new();
    walk(root, root, &mut docs, 0);
    docs.sort_by(|a, b| {
        b.modified_secs
            .cmp(&a.modified_secs)
            .then(a.rel_path.cmp(&b.rel_path))
    });
    docs.truncate(MAX_DOCS);
    docs
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<DocEntry>, depth: usize) {
    if depth > 32 || out.len() >= MAX_DOCS {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) || name.starts_with('.') {
                continue;
            }
            walk(root, &path, out, depth + 1);
        } else if file_type.is_file() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext != "md" && ext != "markdown" {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let modified_secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let rel_path = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .to_string();
            let title = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or(name);
            out.push(DocEntry {
                title,
                rel_path,
                modified_secs,
                size: meta.len(),
            });
            if out.len() >= MAX_DOCS {
                return;
            }
        }
    }
}

/// Count Markdown files per top-level vault folder; used by the overview KPI
/// (`N 个文件夹`). Root-level docs count under the empty key.
pub fn top_level_folder_count(root: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(root) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str())
        })
        .count()
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0)
    }
}

#[allow(dead_code)]
pub fn display_path(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

#[allow(dead_code)]
pub fn absolute(path: PathBuf) -> String {
    path.to_string_lossy().to_string()
}
