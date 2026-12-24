//! Write-layer regression tests against the real FishBone schema (no user data).

use fishbone_core::{FishboneDb, TaskKind};
use rusqlite::Connection;

fn seeded_db() -> (tempfile::TempDir, FishboneDb) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fishbone.sqlite");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(include_str!("fixtures/schema.sql"))
        .unwrap();
    conn.execute(
        "INSERT INTO db_projects (id, name, description, createTime, updateTime) VALUES ('p1', 'Test', '', '2026-12-22T00:00:00.000Z', '2026-12-22T00:00:00.000Z')",
        [],
    ).unwrap();
    drop(conn);
    let db = FishboneDb::open(&path).unwrap();
    (dir, db)
}

#[test]
fn creates_updates_and_deletes_a_requirement() {
    let (_dir, db) = seeded_db();

    let id = db
        .create_task(
            "p1",
            TaskKind::Requirement,
            "新需求",
            "详细描述",
            "P1",
            None,
            &[],
        )
        .unwrap();
    let rows = db.requirements("p1").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, id);
    assert_eq!(rows[0].title, "新需求");
    assert_eq!(rows[0].description.as_deref(), Some("详细描述"));
    assert_eq!(rows[0].priority.as_deref(), Some("P1"));
    assert_eq!(rows[0].status, "inbox");

    assert_eq!(
        db.update_task_status(TaskKind::Requirement, &id, "doing")
            .unwrap(),
        1
    );
    assert_eq!(db.requirements("p1").unwrap()[0].status, "doing");

    db.update_task_fields(
        TaskKind::Requirement,
        &id,
        "改过的标题",
        "",
        Some("P0"),
        "done",
        Some("技术基建"),
        &["标签".to_string()],
    )
    .unwrap();
    let after = &db.requirements("p1").unwrap()[0];
    assert_eq!(after.title, "改过的标题");
    assert!(after.description.is_none());
    assert_eq!(after.priority.as_deref(), Some("P0"));
    assert_eq!(after.status, "done");
    assert_eq!(after.category.as_deref(), Some("技术基建"));
    assert_eq!(after.tags, vec!["标签"]);

    // priorityRank mirrors the old task_rank() values (P0 = 0).
    let rank: i64 = db
        .conn()
        .query_row(
            "SELECT priorityRank FROM db_requirements WHERE id = ?1",
            [&id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(rank, 0);

    db.delete_task(TaskKind::Requirement, &id).unwrap();
    assert!(db.requirements("p1").unwrap().is_empty());
}

#[test]
fn creates_a_bug_with_old_defaults_and_deletes_it() {
    let (_dir, db) = seeded_db();

    let id = db
        .create_task("p1", TaskKind::Bug, "崩溃", "", "critical", None, &[])
        .unwrap();
    let bugs = db.bugs("p1").unwrap();
    assert_eq!(bugs.len(), 1);
    assert_eq!(bugs[0].severity.as_deref(), Some("critical"));
    assert_eq!(bugs[0].status, "open");

    db.update_task_status(TaskKind::Bug, &id, "verified")
        .unwrap();
    assert_eq!(db.bugs("p1").unwrap()[0].status, "verified");

    db.delete_task(TaskKind::Bug, &id).unwrap();
    assert!(db.bugs("p1").unwrap().is_empty());
}

#[test]
fn deleting_a_requirement_clears_the_inspiration_link() {
    let (_dir, db) = seeded_db();
    let id = db
        .create_task("p1", TaskKind::Requirement, "来源任务", "", "P2", None, &[])
        .unwrap();
    db.conn()
        .execute(
            "INSERT INTO db_inspirations (id, projectId, content, status, requirementId, createTime, updateTime)
             VALUES ('i1', 'p1', '灵感', 'adopted', ?1, '2026-12-22T00:00:00.000Z', '2026-12-22T00:00:00.000Z')",
            [&id],
        )
        .unwrap();

    db.delete_task(TaskKind::Requirement, &id).unwrap();
    let linked: Option<String> = db
        .conn()
        .query_row(
            "SELECT requirementId FROM db_inspirations WHERE id = 'i1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(linked.is_none());
}

#[test]
fn creates_and_updates_a_project() {
    use fishbone_core::NewProject;
    let (_dir, db) = seeded_db();
    let id = db
        .create_project(&NewProject {
            name: "新项目".into(),
            description: "简介".into(),
            category: "TaokoPlay".into(),
            directory: Some("/tmp/new-project".into()),
            types: vec!["iOS".into(), "SDK".into()],
            languages: vec!["zh-Hans".into()],
            vault_root: Some("/tmp/vault".into()),
        })
        .unwrap();
    let project = db.project(&id).unwrap().unwrap();
    assert_eq!(project.name, "新项目");
    assert_eq!(project.category, "TaokoPlay");
    assert_eq!(project.types, vec!["iOS", "SDK"]);
    assert_eq!(project.directory.as_deref(), Some("/tmp/new-project"));
    assert_eq!(project.vault_root.as_deref(), Some("/tmp/vault"));

    let n = db
        .update_project_basics(
            &id,
            &NewProject {
                name: "改名后".into(),
                description: "新简介".into(),
                category: "实验室".into(),
                directory: None,
                types: vec!["Web".into()],
                languages: vec![],
                vault_root: None,
            },
        )
        .unwrap();
    assert_eq!(n, 1);
    let project = db.project(&id).unwrap().unwrap();
    assert_eq!(project.name, "改名后");
    assert_eq!(project.category, "实验室");
    assert_eq!(project.types, vec!["Web"]);
    assert_eq!(project.directory, None);
    assert_eq!(project.vault_root, None);
}

#[test]
fn creates_updates_and_deletes_a_version_container() {
    use fishbone_core::VersionDraft;
    let (_dir, db) = seeded_db();
    let id = db
        .create_version(
            "p1",
            &VersionDraft {
                version: "v0.2.0".into(),
                status: "planning".into(),
                planned_at: Some("2026-12-31".into()),
                notes: Some("首个迭代".into()),
            },
        )
        .unwrap();
    let versions = db.versions("p1").unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].version, "0.2.0");
    assert_eq!(versions[0].status, "planning");
    assert_eq!(versions[0].notes.as_deref(), Some("首个迭代"));

    // attach a requirement so renaming the version updates its snapshot.
    let rid = db
        .create_task("p1", TaskKind::Requirement, "任务", "", "P2", None, &[])
        .unwrap();
    db.conn()
        .execute(
            "UPDATE db_requirements SET versionId = ?1, version = '0.2.0' WHERE id = ?2",
            rusqlite::params![id, rid],
        )
        .unwrap();

    db.update_version(
        &id,
        &VersionDraft {
            version: "0.3.0".into(),
            status: "released".into(),
            planned_at: None,
            notes: Some("改版".into()),
        },
    )
    .unwrap();
    let v = &db.versions("p1").unwrap()[0];
    assert_eq!(v.version, "0.3.0");
    assert_eq!(v.status, "released");
    assert!(v.release_at.is_some());
    let snapshot: String = db
        .conn()
        .query_row(
            "SELECT version FROM db_requirements WHERE id = ?1",
            [&rid],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(snapshot, "0.3.0");

    db.delete_version(&id).unwrap();
    assert!(db.versions("p1").unwrap().is_empty());
    let (version_id, version_text): (Option<String>, Option<String>) = db
        .conn()
        .query_row(
            "SELECT versionId, version FROM db_requirements WHERE id = ?1",
            [&rid],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert!(version_id.is_none());
    assert!(version_text.is_none());
}

#[test]
fn rejects_invalid_version_format() {
    use fishbone_core::VersionDraft;
    let (_dir, db) = seeded_db();
    let result = db.create_version(
        "p1",
        &VersionDraft {
            version: "1.2".into(),
            ..Default::default()
        },
    );
    assert!(result.is_err());
}

#[test]
fn creates_and_lists_version_builds() {
    use fishbone_core::VersionDraft;
    let (_dir, db) = seeded_db();
    let vid = db
        .create_version(
            "p1",
            &VersionDraft {
                version: "1.0.0".into(),
                status: "testing".into(),
                planned_at: None,
                notes: None,
            },
        )
        .unwrap();
    let bid = db
        .create_version_build(
            "p1",
            &vid,
            "beta",
            "1.0.0-1",
            "2026-12-22T00:00:00.000Z",
            Some("首个测试包"),
        )
        .unwrap();
    let builds = db.version_builds("p1").unwrap();
    assert_eq!(builds.len(), 1);
    assert_eq!(builds[0].id, bid);
    assert_eq!(builds[0].version_id, vid);
    assert_eq!(builds[0].kind, "beta");
    assert_eq!(builds[0].build_number, "1.0.0-1");
    assert_eq!(builds[0].notes.as_deref(), Some("首个测试包"));
    db.delete_version_build(&bid).unwrap();
    assert!(db.version_builds("p1").unwrap().is_empty());
}

#[test]
fn updates_project_memory() {
    let (_dir, db) = seeded_db();
    let id = db
        .create_project(&fishbone_core::NewProject {
            name: "Mem".into(),
            ..Default::default()
        })
        .unwrap();
    db.update_project_memory(&id, "# 约定\n\n- 用中文沟通")
        .unwrap();
    assert_eq!(
        db.project(&id).unwrap().unwrap().memory,
        "# 约定\n\n- 用中文沟通"
    );
}

#[test]
fn adds_and_deletes_project_categories() {
    let (_dir, db) = seeded_db();
    assert_eq!(db.add_project_category(" 新分类 ").unwrap(), 1);
    assert_eq!(db.add_project_category("新分类").unwrap(), 0);
    assert_eq!(db.categories().unwrap(), vec!["新分类"]);
    assert_eq!(db.delete_project_category("新分类").unwrap(), 1);
    assert!(db.categories().unwrap().is_empty());
}

#[test]
fn deletes_a_project_and_its_tasks_versions() {
    let (_dir, db) = seeded_db();
    let req = db
        .create_task("p1", TaskKind::Requirement, "待删需求", "", "P1", None, &[])
        .unwrap();
    let bug = db
        .create_task("p1", TaskKind::Bug, "待删 BUG", "", "major", None, &[])
        .unwrap();
    let vid = db
        .create_version(
            "p1",
            &fishbone_core::VersionDraft {
                version: "1.0.0".into(),
                status: "planning".into(),
                planned_at: None,
                notes: None,
            },
        )
        .unwrap();
    db.create_version_build("p1", &vid, "internal", "1", "", None)
        .unwrap();
    assert_eq!(db.delete_project("p1").unwrap(), 1);
    assert!(db.project("p1").unwrap().is_none());
    assert!(db.requirements("p1").unwrap().is_empty());
    assert!(db.bugs("p1").unwrap().is_empty());
    assert!(db.versions("p1").unwrap().is_empty());
    assert!(db.version_builds("p1").unwrap().is_empty());
    assert_eq!(db.delete_project("p1").unwrap(), 0);
    let _ = (req, bug);
}

#[test]
fn updates_and_clears_project_icon() {
    let (_dir, db) = seeded_db();
    let icon = "data:image/png;base64,iVBORw0KGgo=";
    assert_eq!(db.update_project_icon("p1", Some(icon)).unwrap(), 1);
    assert_eq!(
        db.project("p1").unwrap().unwrap().icon.as_deref(),
        Some(icon)
    );
    assert_eq!(db.update_project_icon("p1", None).unwrap(), 1);
    assert!(db.project("p1").unwrap().unwrap().icon.is_none());
}

#[test]
fn creates_inspiration_and_updates_status() {
    let (_dir, db) = seeded_db();
    let id = db
        .create_inspiration("p1", "新想法内容", Some("用户反馈"), &["想法".to_string()])
        .unwrap();
    let rows = db.inspirations("p1").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, id);
    assert_eq!(rows[0].status, "storage");
    assert_eq!(rows[0].source.as_deref(), Some("用户反馈"));
    assert_eq!(rows[0].tags, vec!["想法"]);
    assert_eq!(db.update_inspiration_status(&id, "adopted").unwrap(), 1);
    assert_eq!(db.inspirations("p1").unwrap()[0].status, "adopted");
    assert!(db.update_inspiration_status(&id, "bogus").is_err());

    db.update_inspiration(&id, "p1", "改过的想法", Some("新来源"), &["改".to_string()])
        .unwrap();
    let edited = &db.inspirations("p1").unwrap()[0];
    assert_eq!(edited.content, "改过的想法");
    assert_eq!(edited.source.as_deref(), Some("新来源"));
    assert_eq!(edited.tags, vec!["改"]);

    let global = db.create_inspiration("", "全局想法", None, &[]).unwrap();
    let all = db.all_inspirations().unwrap();
    assert!(
        all.iter()
            .any(|item| item.id == global && item.project_id.is_empty())
    );
}
