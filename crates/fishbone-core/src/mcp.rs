//! Minimal MCP (Model Context Protocol) server: stdio + streamable HTTP.
//!
//! - stdio: `fishbone --mcp-stdio` (newline-delimited JSON-RPC 2.0)
//! - HTTP: `fishbone --mcp-http [port]` (POST /mcp, Bearer token from the old
//!   `mcp.json` keys or `FISHBONE_MCP_TOKEN`)
//!
//! Both transports expose 7 read-only tools plus 4 write tools
//! (create_requirement / create_bug / update_task_status / create_version).
//! The remaining Electron write tools and token management UI are not migrated.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

use serde_json::{Value, json};

use crate::FishboneDb;
use crate::model::{Project, TaskKind, VersionDraft};

pub const SERVER_NAME: &str = "fishbone-rust";
pub const SERVER_VERSION: &str = "0.1.0";
const DEFAULT_PROTOCOL: &str = "2025-03-26";

/// The read-only tools exposed over stdio.
pub fn tools() -> Vec<Value> {
    vec![
        json!({
            "name": "list_projects",
            "description": "List all FishBone projects with id, name, category and description.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        }),
        json!({
            "name": "get_project_context",
            "description": "Get a project's details, overview counts and project memory (Markdown).",
            "inputSchema": {
                "type": "object",
                "properties": {"project": {"type": "string", "description": "Project name or id"}},
                "required": ["project"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_requirements",
            "description": "List requirements, optionally filtered by project/status/query.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": {"type": "string", "description": "Project name or id (optional; default all projects)"},
                    "status": {"type": "string"},
                    "query": {"type": "string", "description": "Case-insensitive text in title/description/tags"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 200}
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_bugs",
            "description": "List BUGs, optionally filtered by project/status/query.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": {"type": "string"},
                    "status": {"type": "string"},
                    "query": {"type": "string"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 200}
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_versions",
            "description": "List version containers with status and dates.",
            "inputSchema": {
                "type": "object",
                "properties": {"project": {"type": "string", "description": "Project name or id (optional; default all projects)"}},
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_documents",
            "description": "List Markdown documents of a project's bound Obsidian vault.",
            "inputSchema": {
                "type": "object",
                "properties": {"project": {"type": "string"}},
                "required": ["project"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "read_document",
            "description": "Read one Markdown document from a project's vault (relative path from list_documents).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": {"type": "string"},
                    "path": {"type": "string", "description": "Relative path inside the vault"}
                },
                "required": ["project", "path"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "create_requirement",
            "description": "Create a requirement in a project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": {"type": "string"},
                    "title": {"type": "string"},
                    "description": {"type": "string"},
                    "priority": {"type": "string", "enum": ["P0", "P1", "P2", "P3"]},
                    "category": {"type": "string"},
                    "tags": {"type": "array", "items": {"type": "string"}}
                },
                "required": ["project", "title"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "create_bug",
            "description": "Create a BUG in a project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": {"type": "string"},
                    "title": {"type": "string"},
                    "description": {"type": "string"},
                    "severity": {"type": "string", "enum": ["blocker", "critical", "major", "minor"]},
                    "category": {"type": "string"},
                    "tags": {"type": "array", "items": {"type": "string"}}
                },
                "required": ["project", "title"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "update_task_status",
            "description": "Update a requirement or BUG status.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": {"type": "string", "enum": ["requirement", "bug"]},
                    "id": {"type": "string"},
                    "status": {"type": "string", "description": "Requirement: inbox/evaluating/planned/doing/verifying/done/dropped; BUG: open/in_progress/pending_verify/verified/cannot_repro/wontfix"}
                },
                "required": ["kind", "id", "status"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "create_version",
            "description": "Create a version container in a project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": {"type": "string"},
                    "version": {"type": "string", "description": "Three-part version, e.g. 0.2.0"},
                    "status": {"type": "string", "enum": ["planning", "developing", "testing", "released", "deprecated"]},
                    "plannedAt": {"type": "string", "description": "YYYY-MM-DD (optional)"},
                    "notes": {"type": "string"}
                },
                "required": ["project", "version"],
                "additionalProperties": false
            }
        }),
    ]
}

/// Handle one JSON-RPC message. Returns `None` for notifications.
pub fn handle_message(db: &FishboneDb, message: &Value) -> Option<Value> {
    let id = message.get("id").cloned();
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    if id.is_none() {
        // notifications/initialized, notifications/cancelled, ...
        return None;
    }
    let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
    let response = match method {
        "initialize" => {
            let protocol = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_PROTOCOL);
            json!({
                "protocolVersion": protocol,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": SERVER_NAME, "version": SERVER_VERSION},
                "instructions": "FishBone MCP tools (Rust stdio server). Read: list_projects, get_project_context, list_requirements, list_bugs, list_versions, list_documents, read_document. Write: create_requirement, create_bug, update_task_status, create_version."
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => call_tool(db, &params),
        other => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32601, "message": format!("Method not found: {other}")}
            }));
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": response}))
}

fn call_tool(db: &FishboneDb, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    match run_tool(db, name, &args) {
        Ok(text) => json!({"content": [{"type": "text", "text": text}], "isError": false}),
        Err(message) => json!({"content": [{"type": "text", "text": message}], "isError": true}),
    }
}

fn run_tool(db: &FishboneDb, name: &str, args: &Value) -> Result<String, String> {
    match name {
        "list_projects" => list_projects(db),
        "get_project_context" => get_project_context(db, args),
        "list_requirements" => list_tasks(db, args, TaskKind::Requirement),
        "list_bugs" => list_tasks(db, args, TaskKind::Bug),
        "list_versions" => list_versions(db, args),
        "list_documents" => list_documents(db, args),
        "read_document" => read_document(db, args),
        "create_requirement" => create_task_tool(db, args, TaskKind::Requirement),
        "create_bug" => create_task_tool(db, args, TaskKind::Bug),
        "update_task_status" => update_task_status_tool(db, args),
        "create_version" => create_version_tool(db, args),
        _ => Err(format!("Unknown tool: {name}")),
    }
}

fn project_arg(args: &Value) -> Option<String> {
    args.get("project")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn find_project(db: &FishboneDb, key: &str) -> Result<Project, String> {
    let projects = db
        .projects()
        .map_err(|error| format!("读取项目失败: {error}"))?;
    projects
        .into_iter()
        .find(|project| project.id == key || project.name == key)
        .ok_or_else(|| format!("找不到项目：{key}"))
}

fn list_projects(db: &FishboneDb) -> Result<String, String> {
    let projects = db
        .projects()
        .map_err(|error| format!("读取项目失败: {error}"))?;
    let mut out = format!("# FishBone 项目（{}）\n\n", projects.len());
    for project in &projects {
        out.push_str(&format!(
            "- {} — id: {} · 分类: {} · {}\n",
            project.name,
            project.id,
            if project.category.is_empty() {
                "未分类"
            } else {
                &project.category
            },
            project.description.lines().next().unwrap_or("（无简介）")
        ));
    }
    Ok(out)
}

fn get_project_context(db: &FishboneDb, args: &Value) -> Result<String, String> {
    let key = project_arg(args).ok_or_else(|| "缺少 project 参数".to_string())?;
    let project = find_project(db, &key)?;
    let overview = db
        .overview(&project.id)
        .map_err(|error| format!("读取项目概览失败: {error}"))?;
    let payload = json!({
        "project": {
            "id": project.id,
            "name": project.name,
            "description": project.description,
            "category": project.category,
            "types": project.types,
            "languages": project.languages,
            "directory": project.directory,
            "vaultRoot": project.vault_root,
            "memory": project.memory,
        },
        "overview": overview,
    });
    Ok(serde_json::to_string_pretty(&payload).unwrap_or_default())
}

fn list_tasks(db: &FishboneDb, args: &Value, kind: TaskKind) -> Result<String, String> {
    let projects = db
        .projects()
        .map_err(|error| format!("读取项目失败: {error}"))?;
    let names: std::collections::HashMap<String, String> = projects
        .iter()
        .map(|project| (project.id.clone(), project.name.clone()))
        .collect();
    let mut items = if let Some(key) = project_arg(args) {
        let project = find_project(db, &key)?;
        match kind {
            TaskKind::Requirement => db.requirements(&project.id),
            TaskKind::Bug => db.bugs(&project.id),
        }
        .map_err(|error| format!("读取任务失败: {error}"))?
    } else {
        match kind {
            TaskKind::Requirement => db.all_requirements(),
            TaskKind::Bug => db.all_bugs(),
        }
        .map_err(|error| format!("读取任务失败: {error}"))?
    };
    if let Some(status) = args
        .get("status")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
    {
        items.retain(|item| item.status == status);
    }
    if let Some(query) = args
        .get("query")
        .and_then(Value::as_str)
        .map(str::to_lowercase)
        .filter(|value| !value.is_empty())
    {
        items.retain(|item| {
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
        });
    }
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(50)
        .clamp(1, 200) as usize;
    let total = items.len();
    let mut out = format!(
        "# {} · 共 {} 条（显示 {}）\n\n",
        if kind == TaskKind::Requirement {
            "需求"
        } else {
            "BUG"
        },
        total,
        total.min(limit)
    );
    for item in items.iter().take(limit) {
        let level = if kind == TaskKind::Requirement {
            item.priority.clone().unwrap_or_default()
        } else {
            item.severity.clone().unwrap_or_default()
        };
        out.push_str(&format!(
            "- [{}][{}] {} (id: {}, 项目: {}, 版本: {}, 标签: {})\n",
            level,
            item.status,
            item.title,
            item.id,
            names
                .get(&item.project_id)
                .map(String::as_str)
                .unwrap_or("未知项目"),
            item.version.as_deref().unwrap_or("—"),
            if item.tags.is_empty() {
                "—".to_string()
            } else {
                item.tags.join(" ")
            }
        ));
        if let Some(description) = item
            .description
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            let excerpt: String = description
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(160)
                .collect();
            out.push_str(&format!("  {excerpt}\n"));
        }
    }
    Ok(out)
}

fn list_versions(db: &FishboneDb, args: &Value) -> Result<String, String> {
    let projects: Vec<Project> = if let Some(key) = project_arg(args) {
        vec![find_project(db, &key)?]
    } else {
        db.projects()
            .map_err(|error| format!("读取项目失败: {error}"))?
    };
    let mut out = String::from("# 版本迭代\n\n");
    for project in projects {
        let versions = db
            .versions(&project.id)
            .map_err(|error| format!("读取版本失败: {error}"))?;
        if versions.is_empty() {
            continue;
        }
        out.push_str(&format!("## {}（{}）\n", project.name, versions.len()));
        for version in versions {
            out.push_str(&format!(
                "- v{} · {} · 计划 {} · 发布 {}\n",
                version.version,
                version.status,
                version.planned_at.as_deref().unwrap_or("—"),
                version.release_at.as_deref().unwrap_or("—")
            ));
        }
        out.push('\n');
    }
    Ok(out)
}

fn list_documents(db: &FishboneDb, args: &Value) -> Result<String, String> {
    let key = project_arg(args).ok_or_else(|| "缺少 project 参数".to_string())?;
    let project = find_project(db, &key)?;
    let root = project
        .vault_root
        .clone()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("项目 {} 未绑定知识库", project.name))?;
    let docs = crate::vault::scan_docs(std::path::Path::new(&root));
    let mut out = format!("# {} · 知识库文档（{}）\n\n", project.name, docs.len());
    for doc in docs.iter().take(500) {
        out.push_str(&format!(
            "- {} — {} ({} bytes)\n",
            doc.title, doc.rel_path, doc.size
        ));
    }
    Ok(out)
}

fn read_document(db: &FishboneDb, args: &Value) -> Result<String, String> {
    let key = project_arg(args).ok_or_else(|| "缺少 project 参数".to_string())?;
    let path = args
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "缺少 path 参数".to_string())?;
    let project = find_project(db, &key)?;
    let root = project
        .vault_root
        .clone()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("项目 {} 未绑定知识库", project.name))?;
    let root_path = std::path::Path::new(&root);
    let relative = std::path::Path::new(path);
    if relative.is_absolute()
        || relative
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err("path 必须是知识库内的相对路径".into());
    }
    let full = root_path.join(relative);
    let content =
        std::fs::read_to_string(&full).map_err(|error| format!("读取文档失败: {error}"))?;
    let content: String = content.chars().take(30_000).collect();
    Ok(format!("# {path}\n\n{content}"))
}

fn text_arg(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn tags_arg(args: &Value) -> Vec<String> {
    match args.get("tags") {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str())
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(str::to_string)
            .collect(),
        Some(Value::String(raw)) => raw
            .split(',')
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn create_task_tool(db: &FishboneDb, args: &Value, kind: TaskKind) -> Result<String, String> {
    let key = project_arg(args).ok_or_else(|| "缺少 project 参数".to_string())?;
    let project = find_project(db, &key)?;
    let title = text_arg(args, "title").ok_or_else(|| "缺少 title 参数".to_string())?;
    let description = args
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("");
    let category = text_arg(args, "category");
    let tags = tags_arg(args);
    let level = match kind {
        TaskKind::Requirement => {
            let priority = text_arg(args, "priority").unwrap_or_else(|| "P2".into());
            if !matches!(priority.as_str(), "P0" | "P1" | "P2" | "P3") {
                return Err("priority 必须是 P0/P1/P2/P3".into());
            }
            priority
        }
        TaskKind::Bug => {
            let severity = text_arg(args, "severity").unwrap_or_else(|| "major".into());
            if !matches!(
                severity.as_str(),
                "blocker" | "critical" | "major" | "minor"
            ) {
                return Err("severity 必须是 blocker/critical/major/minor".into());
            }
            severity
        }
    };
    let id = db
        .create_task(
            &project.id,
            kind,
            &title,
            description,
            &level,
            category.as_deref(),
            &tags,
        )
        .map_err(|error| format!("创建任务失败: {error}"))?;
    Ok(format!(
        "已创建{}：{}（id: {}，项目: {}，等级: {}）",
        if kind == TaskKind::Requirement {
            "需求"
        } else {
            "BUG"
        },
        title,
        id,
        project.name,
        level
    ))
}

fn update_task_status_tool(db: &FishboneDb, args: &Value) -> Result<String, String> {
    let kind = match text_arg(args, "kind").as_deref() {
        Some("requirement") | Some("requirements") | Some("需求") => TaskKind::Requirement,
        Some("bug") | Some("bugs") | Some("BUG") => TaskKind::Bug,
        _ => return Err("kind 必须是 requirement 或 bug".into()),
    };
    let id = text_arg(args, "id").ok_or_else(|| "缺少 id 参数".to_string())?;
    let status = text_arg(args, "status").ok_or_else(|| "缺少 status 参数".to_string())?;
    let valid = match kind {
        TaskKind::Requirement => matches!(
            status.as_str(),
            "inbox" | "evaluating" | "planned" | "doing" | "verifying" | "done" | "dropped"
        ),
        TaskKind::Bug => matches!(
            status.as_str(),
            "open" | "in_progress" | "pending_verify" | "verified" | "cannot_repro" | "wontfix"
        ),
    };
    if !valid {
        return Err(format!("非法状态：{status}"));
    }
    let changed = db
        .update_task_status(kind, &id, &status)
        .map_err(|error| format!("更新状态失败: {error}"))?;
    if changed == 0 {
        return Err(format!("任务不存在：{id}"));
    }
    Ok(format!("已把 {} 的状态更新为 {}", id, status))
}

fn create_version_tool(db: &FishboneDb, args: &Value) -> Result<String, String> {
    let key = project_arg(args).ok_or_else(|| "缺少 project 参数".to_string())?;
    let project = find_project(db, &key)?;
    let version = text_arg(args, "version").ok_or_else(|| "缺少 version 参数".to_string())?;
    let status = text_arg(args, "status").unwrap_or_else(|| "planning".into());
    if !matches!(
        status.as_str(),
        "planning" | "developing" | "testing" | "released" | "deprecated"
    ) {
        return Err("status 必须是 planning/developing/testing/released/deprecated".into());
    }
    let planned_at = text_arg(args, "plannedAt");
    let notes = args
        .get("notes")
        .and_then(Value::as_str)
        .map(str::to_string);
    let draft = VersionDraft {
        version,
        status,
        planned_at,
        notes,
    };
    let id = db
        .create_version(&project.id, &draft)
        .map_err(|error| format!("创建版本失败: {error}"))?;
    Ok(format!(
        "已创建版本 v{}（id: {}，项目: {}）",
        draft.version, id, project.name
    ))
}

/// Run the stdio JSON-RPC loop until stdin closes. Returns a process exit code.
pub fn run_stdio() -> i32 {
    let Some(path) = FishboneDb::default_database_path() else {
        eprintln!("找不到 FishBone 数据库位置");
        return 1;
    };
    let db = match FishboneDb::open(&path) {
        Ok(db) => db,
        Err(error) => {
            eprintln!("打开 {} 失败：{error}", path.display());
            return 1;
        }
    };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let message: Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(error) => {
                let _ = writeln!(
                    stdout,
                    "{}",
                    json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":format!("Parse error: {error}")}})
                );
                let _ = stdout.flush();
                continue;
            }
        };
        if let Some(response) = handle_message(&db, &message) {
            let _ = writeln!(stdout, "{response}");
            let _ = stdout.flush();
        }
    }
    0
}

// ─────────────────────────── HTTP transport ───────────────────────────

fn load_http_tokens() -> Vec<String> {
    if let Ok(token) = std::env::var("FISHBONE_MCP_TOKEN") {
        let token = token.trim().to_string();
        if !token.is_empty() {
            return vec![token];
        }
    }
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(path) = std::env::var("FISHBONE_MCP_CONFIG") {
        candidates.push(std::path::PathBuf::from(path));
    }
    if let Some(dir) = dirs::data_dir() {
        candidates.push(dir.join("FishBone").join("mcp.json"));
    }
    if let Some(dir) = dirs::config_dir() {
        candidates.push(dir.join("FishBone").join("mcp.json"));
    }
    for path in candidates {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(keys) = value.pointer("/http/keys").and_then(Value::as_array) else {
            continue;
        };
        let tokens: Vec<String> = keys
            .iter()
            .filter_map(|key| key.get("token").and_then(Value::as_str))
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .map(str::to_string)
            .collect();
        if !tokens.is_empty() {
            return tokens;
        }
    }
    Vec::new()
}

fn http_write(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn http_json(stream: &mut TcpStream, status: &str, value: &Value) {
    let body = serde_json::to_vec(value).unwrap_or_default();
    http_write(stream, status, "application/json", &body);
}

fn handle_http_connection(mut stream: TcpStream, db: &FishboneDb, tokens: &[String]) {
    let Ok(clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(clone);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    let mut headers: HashMap<String, String> = HashMap::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0)
        .min(16 * 1024 * 1024);
    let mut body = vec![0u8; content_length];
    if content_length > 0 && reader.read_exact(&mut body).is_err() {
        return;
    }

    if path != "/mcp" {
        http_json(
            &mut stream,
            "404 Not Found",
            &json!({"error": "not found; use POST /mcp"}),
        );
        return;
    }
    if method != "POST" {
        http_json(
            &mut stream,
            "405 Method Not Allowed",
            &json!({"error": "use POST /mcp"}),
        );
        return;
    }

    let authorized = headers
        .get("authorization")
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .is_some_and(|token| tokens.iter().any(|candidate| candidate == token));
    if !authorized {
        http_json(
            &mut stream,
            "401 Unauthorized",
            &json!({"error": "missing or invalid Bearer token"}),
        );
        return;
    }

    let message: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(error) => {
            http_json(
                &mut stream,
                "200 OK",
                &json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":format!("Parse error: {error}")}}),
            );
            return;
        }
    };
    match handle_message(db, &message) {
        Some(response) => http_json(&mut stream, "200 OK", &response),
        None => http_write(&mut stream, "202 Accepted", "application/json", b""),
    }
}

/// Run the streamable-HTTP MCP transport on 127.0.0.1:`port` until killed.
pub fn run_http(port: u16) -> i32 {
    let Some(path) = FishboneDb::default_database_path() else {
        eprintln!("找不到 FishBone 数据库位置");
        return 1;
    };
    let db = match FishboneDb::open(&path) {
        Ok(db) => db,
        Err(error) => {
            eprintln!("打开 {} 失败：{error}", path.display());
            return 1;
        }
    };
    let tokens = load_http_tokens();
    if tokens.is_empty() {
        eprintln!("警告：未找到 mcp.json 凭证或 FISHBONE_MCP_TOKEN；所有请求都会返回 401");
    }
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("绑定 127.0.0.1:{port} 失败：{error}");
            return 1;
        }
    };
    eprintln!(
        "FishBone MCP HTTP listening on http://127.0.0.1:{port}/mcp (Bearer auth, {} token(s))",
        tokens.len()
    );
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => handle_http_connection(stream, &db, &tokens),
            Err(error) => eprintln!("accept 失败：{error}"),
        }
    }
    0
}
