#![cfg(unix)] // Fixtures are executable shell scripts.
use anyhow::Result;
use nyxos_rust::{
    concurrency::Concurrency,
    engine::Engine,
    flows::{Flow, Rule, Run, Step},
    mobile::Mobile,
    model::*,
    quota,
    terminal::Terminal,
};
use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    os::unix::fs::PermissionsExt,
    process::Command,
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir};

const FULL: &str = "Key gói 1B đã mở đủ 8/8 phiên đang hoạt động (tự nhả sau 60 phút không chat). Phiên mới tạm chưa chạy được.";
#[test]
fn refusal_requires_service_context() {
    let mut t = Turn::new("Explain".into(), vec![], &roster()[0]);
    for text in [
        format!("Lỗi sau có nghĩa là {FULL}"),
        format!("{FULL} Đây là ví dụ."),
        "OK".into(),
    ] {
        t.log("a".into(), "assistant", text, 0);
        assert!(quota::refusal(&t, &Status::Done, "").is_none());
    }
    t.log("a".into(), "assistant", FULL.replace("8/8", "12/12"), 0);
    assert!(matches!(
        quota::refusal(&t, &Status::Done, ""),
        Some(Limit::Slots { capacity: 12, .. })
    ));
    t.log("tool".into(), "tool", "test".into(), 0);
    assert!(quota::refusal(&t, &Status::Done, "").is_none());
    assert!(matches!(
        quota::structured(&serde_json::json!({"code":429,"codexErrorInfo":"usageLimitExceeded"})),
        Some(Limit::Usage)
    ));
}
fn setup() -> Result<(TempDir, Engine, u64)> {
    let root = tempdir()?;
    let project = root.path().join("project");
    fs::create_dir(&project)?;
    let path = root.path().join("adapter");
    fs::write(
        &path,
        r#"#!/bin/sh
read -r request
echo '{"type":"ready","thread":"stable","model":"local/test"}'
case "$request" in
*bad-key*) echo '{"type":"error","code":"invalid_api_key","message":"private-diagnostic"}'; exit 0;;
*force-rate*) echo '{"type":"error","code":429,"message":"wait"}'; exit 0;;
*quota*) if [ ! -e allowed ]; then
echo '{"type":"done","text":"Key gói 1B đã mở đủ 8/8 phiên đang hoạt động (tự nhả sau 60 phút không chat). Phiên mới tạm chưa chạy được."}'
exit 0
fi;;
*write-*) echo change > file;;
esac
echo '{"type":"check","command":"test -f file","exit":0}'
echo '{"type":"delta","text":"ok"}'
echo '{"type":"done","cost_usd":0.123,"usage":{"input_tokens":10,"cached_input_tokens":3,"output_tokens":2}}'
"#,
    )?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
    let mut e = Engine::open(root.path().join("data"), "/bin/false".into())?;
    assert!(e.settings.connectors.is_empty());
    for name in ["local", "second"] {
        let id = ConnectorId::try_from(name.to_string()).unwrap();
        e.settings.connectors.push(Connector {
            id,
            executable: path.clone(),
            models: vec!["local/test".into()],
            enabled: true,
            writes: true,
            acp: None,
        });
        let mut r = roster().remove(1);
        r.engine = Provider::Plugin(id);
        r.name = name.into();
        r.model = "local/test".into();
        e.add_role(r)?;
    }
    e.settings.concurrency = Concurrency::Custom(Some(2));
    let id = e.create(
        Some(&project),
        e.settings.roles.last().unwrap().clone(),
        None,
    )?;
    e.select(id);
    Ok((root, e, id))
}
fn idle(e: &mut Engine) {
    let now = Instant::now();
    while !e.timers.is_empty() {
        e.tick();
        assert!(now.elapsed() < Duration::from_secs(6));
        thread::sleep(Duration::from_millis(3))
    }
}
#[test]
fn adapter_access_error_pauses_queue_until_explicit_action() -> Result<()> {
    let (_root, mut e, id) = setup()?;
    e.enqueue(id, "bad-key".into(), vec![])?;
    e.enqueue(id, "next".into(), vec![])?;
    idle(&mut e);
    let turn = &e.sessions[0].turns[0];
    assert_eq!(turn.access_issue(), Some(AccessIssue::InvalidKey));
    assert!(turn.answer().contains("adapter"));
    assert!(!turn.answer().contains("private-diagnostic"));
    e.resolve_limit(id, false)?;
    assert!(e.sessions[0].paused && e.timers.is_empty());
    e.pause_queue(id, false)?;
    idle(&mut e);
    assert_eq!(e.sessions[0].turns[1].answer(), "ok");
    Ok(())
}

#[test]
fn queue_survives_restart_retry_and_attachment() -> Result<()> {
    let (root, mut e, id) = setup()?;
    let p = root.path().join("note.txt");
    fs::write(&p, "fixture")?;
    let file = nyxos_rust::context::attach(&e.store, &p)?;
    e.enqueue(id, "quota".into(), vec![file])?;
    e.enqueue(id, "next".into(), vec![])?;
    idle(&mut e);
    assert_eq!(e.sessions[0].status(), Some(&Status::Blocked));
    assert_eq!(e.sessions[0].queued(), 1);
    drop(e);
    let mut e = Engine::open(root.path().join("data"), "/bin/false".into())?;
    assert_eq!(e.sessions[0].queued(), 1);
    assert!(e.timers.is_empty());
    fs::write(root.path().join("project/allowed"), "")?;
    e.resolve_limit(id, true)?;
    idle(&mut e);
    let s = &e.sessions[0];
    assert_eq!(s.turns[1].files[0].name, "note.txt");
    assert_eq!(s.turns[1].retry_of, Some(0));
    assert_eq!(s.turns[2].answer(), "ok");
    assert_eq!(s.turns[2].usage.unwrap().net(), 9);
    assert_eq!(s.turns[2].cost.unwrap().usd, 0.123);
    assert!(!s.turns[2].cost.unwrap().estimated);
    e.pause_queue(id, true)?;
    e.enqueue(id, "force-rate".into(), vec![])?;
    assert!(e.timers.is_empty());
    e.pause_queue(id, false)?;
    idle(&mut e);
    assert_eq!(e.sessions[0].blocked(), Some(3));
    Ok(())
}
fn flow(actions: &[&str], write: bool) -> Flow {
    Flow {
        name: "test".into(),
        steps: actions
            .iter()
            .enumerate()
            .map(|(i, a)| Step {
                role: if i == 0 { "local" } else { "second" }.into(),
                parallel: i == 1,
                write,
                action: a.to_string(),
            })
            .collect(),
    }
}
#[test]
fn independent_branch_runs_while_other_blocked_and_restore_is_manual() -> Result<()> {
    let (root, mut e, _) = setup()?;
    let rules = ["-", "-", "2", "1,3"].map(|d| Rule {
        after: d.into(),
        ..Rule::default()
    });
    let mut run = Run::prepare(
        &e,
        flow(&["quota", "ok", "third", "last"], false),
        "task".into(),
        rules.to_vec(),
    )?;
    run.advance(&mut e)?;
    idle(&mut e);
    run.advance(&mut e)?;
    idle(&mut e);
    assert_eq!(run.ids.len(), 3);
    assert!(run.advance(&mut e).is_err());
    let stamp = run.stamp;
    drop(e);
    let mut e = Engine::open(root.path().join("data"), "/bin/false".into())?;
    let mut run = Run::restore(&e, stamp)?;
    assert!(run.stopped);
    fs::write(root.path().join("project/allowed"), "")?;
    run.retry(&mut e, 0)?;
    idle(&mut e);
    run.advance(&mut e)?;
    idle(&mut e);
    run.advance(&mut e)?;
    assert!(run.finished);
    assert_eq!(run.nodes[0].slot, 1);
    assert_eq!(run.nodes[1].slot, 0);
    assert!(run.turn(&e, 3).unwrap().text.contains("local: ok"));
    Ok(())
}
#[test]
fn isolated_writes_require_git_and_evidence() -> Result<()> {
    let (root, mut e, _) = setup()?;
    let dir = root.path().join("project");
    let template = flow(&["write-a", "write-b"], true);
    assert!(Run::new(&e, template.clone(), "run".into()).is_err());
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .current_dir(&dir)
                .args([
                    "-c",
                    "user.name=fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                    "-c",
                    "commit.gpgSign=false",
                    "-c",
                    "core.hooksPath=/dev/null"
                ])
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        )
    };
    git(&["init", "-q"]);
    fs::write(dir.join("file"), "original")?;
    git(&["add", "file"]);
    git(&["commit", "-qm", "temporary fixture"]);
    let rules = ["test -f file", "test missing"].map(|test| Rule {
        test: test.into(),
        ..Rule::default()
    });
    let mut run = Run::prepare(&e, template, "run".into(), rules.to_vec())?;
    run.advance(&mut e)?;
    idle(&mut e);
    assert_eq!(run.ids.len(), 2);
    assert_ne!(e.sessions[1].cwd, e.sessions[2].cwd);
    assert_eq!(fs::read_to_string(dir.join("file"))?, "original");
    for s in &e.sessions[1..] {
        assert_eq!(fs::read_to_string(s.cwd.join("file"))?, "change\n");
    }
    assert!(run.verified(&e, 0));
    assert!(!run.verified(&e, 1));
    assert!(run.advance(&mut e).is_err());
    Ok(())
}
#[test]
fn terminal_and_mobile_are_local_and_explicit() -> Result<()> {
    let (root, mut e, id) = setup()?;
    let ctx = eframe::egui::Context::default();
    assert!(Terminal::start(root.path(), "-bad option", &ctx).is_err());
    let mut shell = Terminal::start(root.path(), "", &ctx)?;
    shell.send(b"echo $((111+222)) > marker\ncat marker\nexit\n".to_vec())?;
    let now = Instant::now();
    while !shell.drain() {
        assert!(now.elapsed() < Duration::from_secs(4));
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(fs::read_to_string(root.path().join("marker"))?, "333\n");
    e.enqueue(id, "secret message".into(), vec![])?;
    idle(&mut e);
    let mobile = Mobile::start()?;
    mobile.update(&e.sessions);
    let fetch = |path: &str| -> Result<String> {
        let mut stream = TcpStream::connect(("127.0.0.1", mobile.port))?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        write!(stream, "GET /{path} HTTP/1.1\r\nHost: localhost\r\n\r\n")?;
        let mut body = String::new();
        stream.read_to_string(&mut body)?;
        Ok(body)
    };
    assert!(fetch("wrong")?.contains("404"));
    let page = fetch(mobile.url.rsplit('/').next().unwrap())?;
    assert!(page.contains("Done") && !page.contains("secret message") && !page.contains("project"));
    Ok(())
}
