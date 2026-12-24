//! MCP stdio protocol-level tests against a fresh schema fixture (no user data).

use fishbone_core::{FishboneDb, TaskKind, mcp};
use rusqlite::Connection;
use serde_json::json;

fn seeded_db() -> (tempfile::TempDir, FishboneDb) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fishbone.sqlite");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(include_str!("fixtures/schema.sql"))
        .unwrap();
    conn.execute(
        "INSERT INTO db_projects (id, name, description, createTime, updateTime) VALUES ('p1', 'Test', 'desc', '2026-12-22T00:00:00.000Z', '2026-12-22T00:00:00.000Z')",
        [],
    )
    .unwrap();
    drop(conn);
    let db = FishboneDb::open(&path).unwrap();
    (dir, db)
}

#[test]
fn initializes_and_lists_tools() {
    let (_dir, db) = seeded_db();

    let init = mcp::handle_message(
        &db,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}),
    )
    .unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "fishbone-rust");
    assert_eq!(
        init["result"]["capabilities"]["tools"]["listChanged"],
        false
    );

    // Notifications have no id and must not produce a response.
    assert!(
        mcp::handle_message(
            &db,
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .is_none()
    );

    let listed =
        mcp::handle_message(&db, &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 11);
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"list_projects"));
    assert!(names.contains(&"get_project_context"));
    assert!(names.contains(&"read_document"));
    assert!(names.contains(&"create_requirement"));
    assert!(names.contains(&"update_task_status"));

    let missing =
        mcp::handle_message(&db, &json!({"jsonrpc":"2.0","id":3,"method":"nope"})).unwrap();
    assert_eq!(missing["error"]["code"], -32601);
}

#[test]
fn calls_read_only_tools() {
    let (_dir, db) = seeded_db();
    let req = db
        .create_task(
            "p1",
            TaskKind::Requirement,
            "MCP 测试需求",
            "详情",
            "P1",
            None,
            &[],
        )
        .unwrap();

    let listed = mcp::handle_message(
        &db,
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_projects","arguments":{}}}),
    )
    .unwrap();
    let text = listed["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("Test"));
    assert_eq!(listed["result"]["isError"], false);

    let requirements = mcp::handle_message(
        &db,
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_requirements","arguments":{"project":"Test","query":"MCP"}}}),
    )
    .unwrap();
    let text = requirements["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(text.contains("MCP 测试需求"));
    assert!(text.contains(&req));

    let context = mcp::handle_message(
        &db,
        &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_project_context","arguments":{"project":"p1"}}}),
    )
    .unwrap();
    let text = context["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("\"requirements_total\": 1"));

    let bad = mcp::handle_message(
        &db,
        &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"nope","arguments":{}}}),
    )
    .unwrap();
    assert_eq!(bad["result"]["isError"], true);
}

#[test]
fn calls_write_tools() {
    let (_dir, db) = seeded_db();

    let created = mcp::handle_message(
        &db,
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"create_requirement","arguments":{"project":"Test","title":"MCP 写入需求","priority":"P0","tags":["mcp","test"]}}}),
    )
    .unwrap();
    assert_eq!(created["result"]["isError"], false);
    let rows = db.requirements("p1").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, "MCP 写入需求");
    assert_eq!(rows[0].priority.as_deref(), Some("P0"));
    assert_eq!(rows[0].tags, vec!["mcp", "test"]);
    let id = rows[0].id.clone();

    let updated = mcp::handle_message(
        &db,
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"update_task_status","arguments":{"kind":"requirement","id":id,"status":"doing"}}}),
    )
    .unwrap();
    assert_eq!(updated["result"]["isError"], false);
    assert_eq!(db.requirements("p1").unwrap()[0].status, "doing");

    let bad_status = mcp::handle_message(
        &db,
        &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"update_task_status","arguments":{"kind":"requirement","id":id,"status":"bogus"}}}),
    )
    .unwrap();
    assert_eq!(bad_status["result"]["isError"], true);

    let bug = mcp::handle_message(
        &db,
        &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"create_bug","arguments":{"project":"Test","title":"MCP 写入 BUG","severity":"critical"}}}),
    )
    .unwrap();
    assert_eq!(bug["result"]["isError"], false);
    assert_eq!(
        db.bugs("p1").unwrap()[0].severity.as_deref(),
        Some("critical")
    );

    let version = mcp::handle_message(
        &db,
        &json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"create_version","arguments":{"project":"Test","version":"0.3.0","notes":"via mcp"}}}),
    )
    .unwrap();
    assert_eq!(version["result"]["isError"], false);
    assert_eq!(db.versions("p1").unwrap()[0].version, "0.3.0");
}
