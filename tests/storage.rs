use nyxos_rust::{
    context,
    metrics::{Counter, Usage},
    model::*,
    store::Store,
};
use serde_json::json;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[test]
fn private_atomic_data_and_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a");
    let s = Store::open(path.clone()).unwrap();
    assert!(Store::open(path.clone()).is_err());
    assert!(s.cwd(tmp.path()).is_err());
    let legacy = std::env::home_dir().unwrap().join("van-phong-AI");
    if legacy.is_dir() {
        assert!(s.cwd(&legacy).is_err());
    }
    let mut session = Session::new(1, s.scratch(1).unwrap(), roster()[0].clone());
    session
        .turns
        .push(Turn::new("x".into(), vec![], &session.role));
    s.save(&session).unwrap();
    #[cfg(unix)]
    assert_eq!(
        fs::metadata(path.join("sessions/1.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(s.load().unwrap().0[0].status(), Some(&Status::Stopped));
    assert!(s.load().unwrap().0[0].turns[0].interrupted);
    assert!(
        Store::open(tmp.path().join("b"))
            .unwrap()
            .load()
            .unwrap()
            .0
            .is_empty()
    );
}
#[test]
fn files_snapshot_and_tamper() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("data")).unwrap();
    let src = tmp.path().join("note.txt");
    fs::write(&src, "xin chào").unwrap();
    let f = context::attach(&store, &src).unwrap();
    fs::write(src, "overwritten").unwrap();
    let (body, _) = context::message(&store.dir, "check", std::slice::from_ref(&f)).unwrap();
    assert!(body.contains("xin chào"));
    fs::write(store.dir.join(format!("files/{}.txt", f.digest)), "corrupt").unwrap();
    assert!(context::message(&store.dir, "check", &[f]).is_err());
}

#[test]
fn suggestions_outside_git_skip_dependencies_and_hidden_folders() {
    let d = tempfile::tempdir().unwrap();
    for dir in ["app/node_modules/pkg", "app/src/.cache/deep", "app/src/ui"] {
        std::fs::create_dir_all(d.path().join(dir)).unwrap();
        std::fs::write(d.path().join(dir).join("file.js"), "").unwrap();
    }
    let mut found = nyxos_rust::context::mentions(d.path());
    found.sort();
    assert_eq!(
        found,
        ["app", "app/src", "app/src/ui", "app/src/ui/file.js"]
    );
}

#[test]
fn counters_are_conservative() {
    let mut c = Counter::new(None, true);
    c.update(&json!({"total":{"inputTokens":154,"cachedInputTokens":23,"outputTokens":5}}));
    assert_eq!(c.current, None);
    c.update(&json!({"total":{"inputTokens":159,"cachedInputTokens":24,"outputTokens":6},"last":{"inputTokens":5,"cachedInputTokens":1,"outputTokens":1}}));
    assert_eq!(c.current.unwrap().net(), 5);
    assert_eq!(
        Usage::parse(&json!({"input_tokens":3,"output_tokens":9,"cached_input_tokens":4})),
        None
    );
}
#[test]
fn timing_covers_queue_and_delivery_without_guessing_legacy_values() {
    let mut session = Session::new(1, "test".into(), roster()[0].clone());
    let mut turn = Turn::new("command".into(), vec![], &session.role);
    turn.status = Status::Done;
    turn.elapsed = 900;
    let mut legacy = serde_json::to_value(&turn).unwrap();
    for key in ["queue_ms", "delivery_ms"] {
        legacy.as_object_mut().unwrap().remove(key);
    }
    session.turns.push(serde_json::from_value(legacy).unwrap());
    turn.queue_ms = Some(130);
    turn.delivery_ms = Some(16);
    session.turns.push(turn);
    let rows = nyxos_rust::metrics::rows(&[session]);
    assert!(rows[0]["end_to_end_ms"].is_null());
    assert_eq!(rows[1]["end_to_end_ms"], 1046);
}
#[test]
fn memory_is_project_local_and_omits_text() {
    let cwd = std::path::Path::new("/a");
    let mut s = Session::new(1, cwd.to_owned(), roster()[0].clone());
    let mut t = Turn::new("hidden".into(), vec![], &s.role);
    t.status = Status::Failed;
    t.log("".into(), "error", "error quota internal-phrase".into(), 0);
    s.turns.push(t);
    let ss = [s];
    let msg = context::observation(&ss, cwd, DIRECT);
    assert!(msg.contains("limit") && !msg.contains("internal-phrase") && !msg.contains("hidden"));
    assert!(context::observation(&ss, std::path::Path::new("/b"), DIRECT).is_empty());
    assert!(context::observation(&ss, cwd, "lead").is_empty());
}
#[test]
fn redact_sensitive_values() {
    assert_eq!(context::redact("password=example-long-value"), "[redacted]");
    assert!(
        !context::redact("Authorization: Bearer example-long-value").contains("example-long-value")
    );
}

#[test]
fn role_import_reads_the_body_only() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("role.md");
    fs::write(
        &p,
        "---\r\nmodel: ignored\r\nsandbox: workspace-write\r\n---\r\nDo a review.",
    )
    .unwrap();
    assert_eq!(context::role_instructions(&p).unwrap(), "Do a review.");
    fs::write(&p, "---\nmodel: ignored").unwrap();
    assert!(context::role_instructions(&p).is_err());
}
#[test]
fn review_receipt_requires_exact_worktree() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .current_dir(cwd)
            .args(args)
            .output()
            .unwrap();
        assert!(status.status.success());
    };
    git(&["init", "-q"]);
    fs::write(cwd.join("file"), "original").unwrap();
    git(&["add", "file"]);
    git(&[
        "-c",
        "user.name=Local Test",
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "core.hooksPath=/dev/null",
        "commit",
        "-qm",
        "fixture",
    ]);
    let before = context::revision(cwd).unwrap();
    assert_eq!(context::revision(cwd).unwrap(), before);
    fs::write(cwd.join("file"), "modified").unwrap();
    let diff = context::revision(cwd).unwrap();
    assert_ne!(diff, before);
    git(&["add", "file"]);
    assert_ne!(context::revision(cwd).unwrap(), diff);
    fs::write(cwd.join("new"), "untracked").unwrap();
    assert!(context::revision(cwd).is_none());
    let staged = nyxos_rust::project::file_diff(cwd, "file".as_ref()).unwrap();
    assert!(staged.contains("+modified") && !staged.contains("untracked"));
    let new = nyxos_rust::project::file_diff(cwd, "new".as_ref()).unwrap();
    assert!(new.contains("+untracked") && !new.contains("modified"));
}

#[test]
fn isolated_patch_preserves_source_and_rejects_stale_review() {
    use nyxos_rust::project;
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("repo");
    fs::create_dir(&dir).unwrap();
    let store = Store::open(temp.path().join("data")).unwrap();
    let git = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .args(args)
                .current_dir(&dir)
                .output()
                .unwrap()
                .status
                .success()
        )
    };
    git(&["init", "-q"]);
    // Git for Windows enables autocrlf by default and would rewrite the fixture.
    git(&["config", "core.autocrlf", "false"]);
    fs::write(dir.join("file"), "a\n").unwrap();
    git(&["add", "file"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.org",
        "commit",
        "-m",
        "base",
    ]);
    fs::write(dir.join("other"), "local").unwrap();
    let (checkout, tree) = project::isolate(&dir, &store.dir).unwrap();
    assert!(!checkout.join("other").exists());
    fs::write(checkout.join("file"), "b\n").unwrap();
    let patch = project::diff(&checkout, &tree.base).unwrap();
    fs::write(checkout.join("file"), "c\n").unwrap();
    assert!(project::apply(&checkout, &tree, &patch, &patch, false).is_err());
    assert_eq!(fs::read_to_string(dir.join("file")).unwrap(), "a\n");
    fs::write(checkout.join("file"), "b\n").unwrap();
    project::apply(&checkout, &tree, &patch, &patch, false).unwrap();
    project::apply(&checkout, &tree, &patch, &patch, true).unwrap();
    assert_eq!(fs::read_to_string(dir.join("file")).unwrap(), "b\n");
    assert_eq!(fs::read_to_string(checkout.join("file")).unwrap(), "a\n");
    assert_eq!(fs::read_to_string(dir.join("other")).unwrap(), "local");
}

#[test]
fn memory_is_bounded_and_only_sent_when_enabled() {
    let mut cfg: Settings = serde_json::from_str("{}").unwrap();
    let project = std::path::Path::new("/repo");
    for _ in 0..20 {
        cfg.notes.push(Note {
            project: project.into(),
            category: "test".into(),
            source: 1,
            updated: 0,
            text: "đ".repeat(112),
            include: false,
        });
    }
    assert_eq!(cfg.project_context(project), "");
    for note in &mut cfg.notes {
        note.include = true;
    }
    assert_eq!(cfg.project_context(std::path::Path::new("/other")), "");
    let text = cfg.project_context(project);
    assert!(!text.is_empty() && text.len() <= 2048);
}
