//! Read-only access to the Electron client's `activity.sqlite` call-record
//! aggregates. The table schema is owned by `desktop-client/src/main/activity-feed.ts`;
//! we only read the pre-aggregated daily/hourly stats, matching the old
//! `activity.stats()` query semantics.

use std::path::{Path, PathBuf};

use chrono::Local;
use rusqlite::{Connection, OpenFlags, params_from_iter, types::Value};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CallTotals {
    pub total: i64,
    pub ok: i64,
    pub failed: i64,
    pub partial: i64,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Default)]
pub struct CallBucket {
    pub key: String,
    pub domain: String,
    pub action: String,
    pub totals: CallTotals,
}

#[derive(Debug, Clone, Default)]
pub struct CallStatsQuery {
    /// Local-time lower bound in milliseconds (same semantics as old `since`).
    pub since_ms: Option<i64>,
    /// Empty / None = all credentials.
    pub client: Option<String>,
    /// `today` reads the hourly table; other ranges read daily.
    pub hourly: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CallStats {
    pub totals: CallTotals,
    /// Distinct non-empty client names in the selected range (includes 桌面端).
    pub clients: usize,
    pub by_day_domain: Vec<CallBucket>,
    pub by_day_action: Vec<CallBucket>,
    pub by_project_domain: Vec<CallBucket>,
    pub by_project_action: Vec<CallBucket>,
    pub by_project: Vec<CallBucket>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallRecord {
    pub id: String,
    pub source: String,
    pub project_id: Option<String>,
    pub resource_id: Option<String>,
    pub client: Option<String>,
    pub domain: String,
    pub subject: String,
    pub action: String,
    pub phase: String,
    pub updated_at: i64,
    pub knowledge_operation: Option<String>,
    pub document_path: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CallRecordQuery {
    pub since_ms: Option<i64>,
    pub client: Option<String>,
    /// `Some(None)` selects unlinked records; `Some(Some(id))` selects a project.
    pub project_id: Option<Option<String>>,
    pub action: Option<String>,
    pub limit: usize,
    pub offset: usize,
}

#[derive(Debug, Clone, Default)]
pub struct CallRecordPage {
    pub items: Vec<CallRecord>,
    pub total: usize,
}

/// Default activity DB: explicit env override, then the sibling of the
/// configured fishbone DB (so `/tmp/fb-live-preview.sqlite` uses
/// `/tmp/activity.sqlite`), then the normal user-data directory.
pub fn default_activity_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("FISHBONE_ACTIVITY_DB") {
        return Some(PathBuf::from(path));
    }
    if let Some(db) = crate::FishboneDb::default_database_path() {
        let sibling = db.parent().map(|dir| dir.join("activity.sqlite"));
        if let Some(sibling) = sibling.as_ref() {
            if sibling.exists() {
                return Some(sibling.clone());
            }
        }
    }
    dirs::data_dir().map(|dir| dir.join("FishBone").join("activity.sqlite"))
}

fn day_key(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn hour_key(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d %H").to_string())
        .unwrap_or_default()
}

/// Query the pre-aggregated call stats. Read-only: never modifies activity.sqlite.
pub fn call_stats_at(path: &Path, query: &CallStatsQuery) -> rusqlite::Result<CallStats> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    call_stats_with_conn(&conn, query)
}

pub fn call_stats_with_conn(
    conn: &Connection,
    query: &CallStatsQuery,
) -> rusqlite::Result<CallStats> {
    let table = if query.hourly {
        "activity_hourly_stats"
    } else {
        "activity_daily_stats"
    };
    let bucket = if query.hourly { "hour" } else { "day" };

    let mut where_parts: Vec<String> = Vec::new();
    let mut params: Vec<String> = Vec::new();
    if let Some(since) = query.since_ms {
        where_parts.push(format!("{bucket} >= ?"));
        params.push(if query.hourly {
            hour_key(since)
        } else {
            day_key(since)
        });
    }
    if let Some(client) = query.client.as_deref().filter(|c| !c.is_empty()) {
        where_parts.push("COALESCE(client,'') = ?".into());
        params.push(client.to_string());
    }
    let filter = if where_parts.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", where_parts.join(" AND "))
    };
    let agg = "SUM(total) AS total, SUM(ok) AS ok, SUM(failed) AS failed, \
               SUM(partial) AS partial, SUM(durationMs) AS durationMs";

    let total: CallTotals = conn.query_row(
        &format!(
            "SELECT COALESCE(SUM(total),0), COALESCE(SUM(ok),0), COALESCE(SUM(failed),0), \
             COALESCE(SUM(partial),0), COALESCE(SUM(durationMs),0) FROM {table} {filter}"
        ),
        params_from_iter(params.iter()),
        |row| {
            Ok(CallTotals {
                total: row.get(0)?,
                ok: row.get(1)?,
                failed: row.get(2)?,
                partial: row.get(3)?,
                duration_ms: row.get(4)?,
            })
        },
    )?;

    let client_filter = if filter.is_empty() {
        "WHERE COALESCE(client,'') <> ''".to_string()
    } else {
        format!("{filter} AND COALESCE(client,'') <> ''")
    };
    let clients: usize = conn.query_row(
        &format!("SELECT COUNT(DISTINCT client) FROM {table} {client_filter}"),
        params_from_iter(params.iter()),
        |row| row.get::<_, i64>(0),
    )? as usize;

    let bucket_rows = |dim: &str| -> rusqlite::Result<Vec<CallBucket>> {
        let sql = format!(
            "SELECT {bucket} AS key, {dim} AS dim, {agg} FROM {table} {filter} \
             GROUP BY {bucket}, {dim} ORDER BY {bucket}"
        );
        let mut stmt = conn.prepare(&sql)?;
        let mapped = stmt.query_map(params_from_iter(params.iter()), |row| {
            Ok(CallBucket {
                key: row.get(0)?,
                domain: if dim == "domain" {
                    row.get(1)?
                } else {
                    String::new()
                },
                action: if dim == "action" {
                    row.get(1)?
                } else {
                    String::new()
                },
                totals: CallTotals {
                    total: row.get(2)?,
                    ok: row.get(3)?,
                    failed: row.get(4)?,
                    partial: row.get(5)?,
                    duration_ms: row.get(6)?,
                },
            })
        })?;
        mapped.collect()
    };
    let by_day_domain = bucket_rows("domain")?;
    let by_day_action = bucket_rows("action")?;

    let project_rows = |dim: Option<&str>| -> rusqlite::Result<Vec<CallBucket>> {
        let sql = match dim {
            Some(dim) => format!(
                "SELECT COALESCE(projectId,'') AS key, {dim} AS dim, {agg} FROM {table} {filter} \
                 GROUP BY COALESCE(projectId,''), {dim}"
            ),
            None => format!(
                "SELECT COALESCE(projectId,'') AS key, {agg} FROM {table} {filter} \
                 GROUP BY COALESCE(projectId,'') ORDER BY total DESC"
            ),
        };
        let mut stmt = conn.prepare(&sql)?;
        let mapped = stmt.query_map(params_from_iter(params.iter()), |row| {
            let offset = if dim.is_some() { 2 } else { 1 };
            let dim_value: String = if dim.is_some() {
                row.get(1)?
            } else {
                String::new()
            };
            Ok(CallBucket {
                key: row.get(0)?,
                domain: if dim == Some("domain") {
                    dim_value.clone()
                } else {
                    String::new()
                },
                action: if dim == Some("action") {
                    dim_value
                } else {
                    String::new()
                },
                totals: CallTotals {
                    total: row.get(offset)?,
                    ok: row.get(offset + 1)?,
                    failed: row.get(offset + 2)?,
                    partial: row.get(offset + 3)?,
                    duration_ms: row.get(offset + 4)?,
                },
            })
        })?;
        mapped.collect()
    };
    let by_project_domain = project_rows(Some("domain"))?;
    let by_project_action = project_rows(Some("action"))?;
    let by_project = project_rows(None)?;

    Ok(CallStats {
        totals: total,
        clients,
        by_day_domain,
        by_day_action,
        by_project_domain,
        by_project_action,
        by_project,
    })
}

/// Read the finished operation log used by the calls details tab.
/// This deliberately reads `operations`, not the aggregate tables, because
/// clearing details must remove these rows while preserving statistics.
pub fn call_records_at(path: &Path, query: &CallRecordQuery) -> rusqlite::Result<CallRecordPage> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    call_records_with_conn(&conn, query)
}

pub fn call_records_with_conn(
    conn: &Connection,
    query: &CallRecordQuery,
) -> rusqlite::Result<CallRecordPage> {
    let mut where_parts = vec!["phase <> 'started'".to_string()];
    let mut params: Vec<Value> = Vec::new();
    if let Some(since) = query.since_ms {
        where_parts.push("updatedAt >= ?".into());
        params.push(Value::Integer(since));
    }
    if let Some(client) = query.client.as_deref().filter(|client| !client.is_empty()) {
        where_parts.push("client = ?".into());
        params.push(Value::Text(client.to_owned()));
    }
    match query.project_id.as_ref() {
        Some(None) => where_parts.push("COALESCE(projectId,'') = ''".into()),
        Some(Some(project_id)) => {
            where_parts.push("COALESCE(projectId,'') = ?".into());
            params.push(Value::Text(project_id.clone()));
        }
        None => {}
    }
    if let Some(action) = query.action.as_deref().filter(|action| !action.is_empty()) {
        where_parts.push("action = ?".into());
        params.push(Value::Text(action.to_owned()));
    }
    let filter = format!("WHERE {}", where_parts.join(" AND "));
    let total = conn.query_row(
        &format!("SELECT COUNT(*) FROM operations {filter}"),
        params_from_iter(params.iter()),
        |row| row.get::<_, i64>(0),
    )? as usize;

    let limit = query.limit.clamp(1, 500);
    let offset = query.offset.min(100_000);
    let mut page_params = params;
    page_params.push(Value::Integer(limit as i64));
    page_params.push(Value::Integer(offset as i64));
    let mut stmt = conn.prepare(&format!(
        "SELECT operations.id, source, projectId, resourceId, client, domain, subject, action, phase, updatedAt, \
                knowledgeOperation, documentPath \
         FROM operations LEFT JOIN call_record_details USING (id) \
         {filter} ORDER BY updatedAt DESC, seq DESC LIMIT ? OFFSET ?"
    ))?;
    let items = stmt
        .query_map(params_from_iter(page_params.iter()), |row| {
            Ok(CallRecord {
                id: row.get(0)?,
                source: row.get(1)?,
                project_id: row.get(2)?,
                resource_id: row.get(3)?,
                client: row.get(4)?,
                domain: row.get(5)?,
                subject: row.get(6)?,
                action: row.get(7)?,
                phase: row.get(8)?,
                updated_at: row.get(9)?,
                knowledge_operation: row.get(10)?,
                document_path: row.get(11)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(CallRecordPage { items, total })
}

/// Credential names that appear in the daily stats table, most recently used first.
pub fn stats_clients_at(path: &Path) -> rusqlite::Result<Vec<String>> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let mut stmt = conn.prepare(
        "SELECT client FROM activity_daily_stats WHERE COALESCE(client,'') <> '' \
         GROUP BY client ORDER BY MAX(day) DESC",
    )?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    rows.collect()
}

/// Clear call-record details (`operations`); pre-aggregated stats remain, matching
/// the old app's `activity.clear()` semantics.
pub fn clear_operations_at(path: &Path) -> rusqlite::Result<usize> {
    let conn = Connection::open(path)?;
    conn.execute("DELETE FROM operations", [])
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("activity.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE activity_daily_stats(
                day TEXT NOT NULL, source TEXT NOT NULL, client TEXT, projectId TEXT,
                domain TEXT NOT NULL, action TEXT NOT NULL, total INTEGER NOT NULL DEFAULT 0,
                ok INTEGER NOT NULL DEFAULT 0, failed INTEGER NOT NULL DEFAULT 0,
                partial INTEGER NOT NULL DEFAULT 0, durationMs INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY(day, source, client, projectId, domain, action));
             CREATE TABLE activity_hourly_stats(
                hour TEXT NOT NULL, source TEXT NOT NULL, client TEXT, projectId TEXT,
                domain TEXT NOT NULL, action TEXT NOT NULL, total INTEGER NOT NULL DEFAULT 0,
                ok INTEGER NOT NULL DEFAULT 0, failed INTEGER NOT NULL DEFAULT 0,
                partial INTEGER NOT NULL DEFAULT 0, durationMs INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY(hour, source, client, projectId, domain, action));",
        )
        .unwrap();
        conn.execute_batch(
            "INSERT INTO activity_daily_stats(day,source,client,projectId,domain,action,total,ok,failed,partial,durationMs) VALUES
                ('2026-12-22','mcp','PI-Desktop','p1','task','read',10,8,2,0,100),
                ('2026-12-22','mcp','PI-Desktop','p1','task','update',4,4,0,0,80),
                ('2026-12-23','mcp','桌面端','p2','knowledge','read',6,6,0,0,60),
                ('2026-12-23','mcp','Codex','','other','create',2,1,0,1,20);
             INSERT INTO activity_hourly_stats(hour,source,client,projectId,domain,action,total,ok,failed,partial,durationMs) VALUES
                ('2026-12-23 09','mcp','PI-Desktop','p1','task','read',3,3,0,0,30),
                ('2026-12-23 10','mcp','桌面端','p2','knowledge','read',2,2,0,0,20);",
        )
        .unwrap();
        dir
    }

    #[test]
    fn totals_clients_and_project_grouping_match_old_stats() {
        let dir = fixture();
        let path = dir.path().join("activity.sqlite");
        let stats = call_stats_at(&path, &CallStatsQuery::default()).unwrap();
        assert_eq!(stats.totals.total, 22);
        assert_eq!(stats.totals.ok, 19);
        assert_eq!(stats.totals.failed, 2);
        assert_eq!(stats.totals.partial, 1);
        assert_eq!(stats.totals.duration_ms, 260);
        assert_eq!(
            stats.clients, 3,
            "distinct non-empty clients including 桌面端"
        );
        assert_eq!(stats.by_project.len(), 3);
        let empty = stats
            .by_project
            .iter()
            .find(|row| row.key.is_empty())
            .unwrap();
        assert_eq!(empty.totals.total, 2);
    }

    #[test]
    fn client_and_day_filters_apply() {
        let dir = fixture();
        let path = dir.path().join("activity.sqlite");
        let stats = call_stats_at(
            &path,
            &CallStatsQuery {
                client: Some("PI-Desktop".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(stats.totals.total, 14);
        assert_eq!(stats.clients, 1);
        // `since` uses local day keys against the old day table.
        let since = chrono::Local
            .with_ymd_and_hms(2026, 12, 23, 0, 0, 0)
            .single()
            .unwrap()
            .timestamp_millis();
        let today = call_stats_at(
            &path,
            &CallStatsQuery {
                since_ms: Some(since),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(today.totals.total, 8);
        let hourly = call_stats_at(
            &path,
            &CallStatsQuery {
                since_ms: Some(since),
                hourly: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(hourly.totals.total, 5);
        assert_eq!(hourly.by_day_action[0].key, "2026-12-23 09");
    }

    #[test]
    fn clear_removes_only_operations() {
        let dir = fixture();
        let path = dir.path().join("activity.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE operations(id TEXT PRIMARY KEY, updatedAt INTEGER); \
             INSERT INTO operations VALUES ('a', 1);",
        )
        .unwrap();
        drop(conn);
        assert_eq!(clear_operations_at(&path).unwrap(), 1);
        let stats = call_stats_at(&path, &CallStatsQuery::default()).unwrap();
        assert_eq!(
            stats.totals.total, 22,
            "pre-aggregated stats survive clearing"
        );
    }

    #[test]
    fn call_records_page_filters_and_orders_finished_operations() {
        let dir = fixture();
        let path = dir.path().join("activity.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE call_record_details(
                id TEXT PRIMARY KEY, knowledgeOperation TEXT NOT NULL, documentPath TEXT);
             CREATE TABLE operations(
                id TEXT PRIMARY KEY, seq INTEGER NOT NULL, source TEXT NOT NULL,
                sessionId TEXT NOT NULL, projectId TEXT, resourceKey TEXT, resourceId TEXT,
                domain TEXT NOT NULL, subject TEXT NOT NULL, action TEXT NOT NULL,
                phase TEXT NOT NULL, startedAt INTEGER NOT NULL, updatedAt INTEGER NOT NULL,
                leaseUntil INTEGER NOT NULL, client TEXT);
             INSERT INTO operations VALUES
                ('old', 1, 'mcp', 's', 'p1', NULL, 'task-id', 'task', 'task', 'read', 'succeeded', 10, 100, 0, 'A'),
                ('new', 2, 'gui', 's', NULL, NULL, NULL, 'project', 'project', 'update', 'failed', 20, 200, 0, NULL),
                ('open', 3, 'mcp', 's', 'p1', NULL, NULL, 'task', 'task', 'read', 'started', 30, 300, 0, 'A');",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO call_record_details VALUES ('old','read_document','docs/guide.md')",
            [],
        )
        .unwrap();
        drop(conn);
        let page = call_records_at(
            &path,
            &CallRecordQuery {
                client: Some("A".into()),
                project_id: Some(Some("p1".into())),
                limit: 10,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].id, "old");
        assert_eq!(page.items[0].phase, "succeeded");
        assert_eq!(
            page.items[0].document_path.as_deref(),
            Some("docs/guide.md")
        );
    }
}
