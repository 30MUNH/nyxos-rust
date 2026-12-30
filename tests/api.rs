use anyhow::Result;
use nyxos_rust::{
    engine::Engine,
    model::{AccessIssue, ApiProvider, ConnectorId, Provider, Status},
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::Command,
    thread,
    time::{Duration, Instant},
};

fn api(url: &str) -> ApiProvider {
    ApiProvider {
        id: ConnectorId::try_from("test-server".to_string()).unwrap(),
        base_url: url.to_owned(),
        key_env: String::new(),
        models: vec!["team/chat:7b".into()],
        enabled: true,
    }
}

#[test]
fn only_loopback_http_or_https_and_key_references() {
    for url in [
        "http://example.org/v1",
        "https://key@example.org/v1",
        "https://example.org/v1?key=token",
        "https://example.org/v1#key",
        "file:///tmp/models",
    ] {
        assert!(api(url).validate().is_err());
    }
    assert!(api("http://[::1]:1234/v1").validate().is_ok());
    let mut config = api("https://example.org/api/v1");
    config.key_env = "sk-invalid".into();
    assert!(config.validate().is_err());
    config.key_env = "NYX_TEST_API_KEY".into();
    assert!(config.validate().is_ok());
}

fn request_from(server: &TcpListener) -> Result<(TcpStream, String, Value)> {
    let (mut socket, _) = server.accept()?;
    socket.set_read_timeout(Some(Duration::from_secs(4)))?;
    let mut reader = BufReader::new(&mut socket);
    let mut headers = String::new();
    while !headers.ends_with("\r\n\r\n") {
        assert!(reader.read_line(&mut headers)? > 0);
    }
    let body = if headers.starts_with("POST ") {
        let len = headers
            .lines()
            .find_map(|s| s.strip_prefix("Content-Length: "))
            .unwrap()
            .parse::<usize>()?;
        let mut body = vec![0; len];
        reader.read_exact(&mut body)?;
        serde_json::from_slice(&body)?
    } else {
        Value::Null
    };
    Ok((socket, headers, body))
}

fn idle(engine: &mut Engine) {
    let start = Instant::now();
    while !engine.timers.is_empty() {
        engine.tick();
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn chat_without_cli() -> Result<()> {
    // Set a synthetic key only for this test, without changing other test threads.
    if std::env::var("NYX_TEST_API_KEY").as_deref() != Ok("local-fixture") {
        let status = Command::new(std::env::current_exe()?)
            .args(["--exact", "chat_without_cli", "--nocapture"])
            .env("NYX_TEST_API_KEY", "local-fixture")
            .status()?;
        assert!(status.success());
        return Ok(());
    }
    let server = TcpListener::bind("127.0.0.1:0")?;
    let mut config = api(&format!("http://{}/api/v1/", server.local_addr()?));
    config.key_env = "NYX_TEST_API_KEY".into();
    let mock = thread::spawn(move || -> Result<()> {
        for request in 0..4 {
            let (mut socket, headers, req) = request_from(&server)?;
            assert!(headers.contains("Authorization: Bearer local-fixture\r\n"));
            let (status, data) = if request == 0 {
                assert!(headers.starts_with("GET /api/v1/models "));
                (
                    "200 OK",
                    json!({"data":[{"id":"team/chat:7b"},{"id":"--invalid"},{"id":"team/chat:7b"}]}),
                )
            } else {
                assert!(headers.starts_with("POST /api/v1/chat/completions "));
                assert_eq!(req["model"], "team/chat:7b");
                assert_eq!(req["stream"], false);
                let messages = req["messages"].as_array().unwrap();
                assert_eq!(messages[0], json!({"role":"system", "content":"Trợ lý"}));
                assert_eq!(messages.len(), 2 * request);
                assert_eq!(
                    messages[1],
                    json!({"role":"user","content":"Chào \"AI\"\n\\test"})
                );
                if request >= 2 {
                    assert_eq!(
                        messages[2],
                        json!({"role":"assistant","content":"Chào bạn"})
                    );
                    assert_eq!(messages[3]["content"], "tiếp");
                }
                if request == 3 {
                    (
                        "429 Too Many Requests",
                        json!({"error":{"message":"do not log"}}),
                    )
                } else {
                    (
                        "200 OK",
                        json!({
                            "choices":[{"message":{"content":"Chào bạn"},"finish_reason":"stop"}],
                            "usage":{"cost_usd":0.014,"prompt_tokens":15,"completion_tokens":4,"prompt_tokens_details":{"cached_tokens":7}}
                        }),
                    )
                }
            };
            let body = serde_json::to_string_pretty(&data)?;
            write!(
                socket,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )?;
        }
        Ok(())
    });
    assert_eq!(config.discover()?, ["team/chat:7b"]);
    let root = tempfile::tempdir()?;
    let dir = root.path().join("profile");
    let missing_cli = root.path().join("absent");
    let mut engine = Engine::open(dir.clone(), missing_cli.clone())?;
    let mut role = engine.settings.roles[0].clone();
    role.engine = Provider::Api(config.id);
    role.model.clone_from(&config.models[0]);
    role.read_only = true;
    role.instructions = "Trợ lý".into();
    role.effort.clear();
    engine.settings.apis.push(config);
    engine.settings.roles[0] = role.clone();
    engine.settings.setup_pending = false;
    engine.store.save_settings(&engine.settings)?;
    let stored = std::fs::read_to_string(dir.join("settings.json"))?;
    assert!(!stored.contains("local-fixture"));
    let id = engine.create(None, role, None)?;
    let file = nyxos_rust::context::attach(&engine.store, &dir.join("settings.json"))?;
    assert!(engine.enqueue(id, "file".into(), vec![file]).is_err());
    for (index, text) in ["Chào \"AI\"\n\\test", "tiếp", "limit"].iter().enumerate() {
        drop(engine);
        engine = Engine::open(dir.clone(), missing_cli.clone())?;
        engine.enqueue(id, text.to_string(), vec![])?;
        idle(&mut engine);
        let turn = &engine.sessions[0].turns[index];
        if index == 2 {
            assert_eq!(turn.status, Status::Blocked);
        } else {
            assert_eq!(turn.status, Status::Done, "{}", turn.answer());
            assert_eq!(turn.answer(), "Chào bạn");
            assert_eq!(turn.usage.unwrap().net(), 12);
            let cost = turn.cost.unwrap();
            assert_eq!(cost.usd, 0.014);
            assert!(!cost.estimated);
        }
    }
    mock.join().unwrap()?;
    engine.settings.apis[0].enabled = false;
    assert!(engine.enqueue(id, "disabled".into(), vec![]).is_err());
    Ok(())
}

#[test]
fn access_errors_hold_queue_across_restart_and_keep_diagnostics_private() -> Result<()> {
    let root = tempfile::tempdir()?;
    let open = || Engine::open(root.path().join("data"), root.path().join("absent"));
    let mut engine = open()?;
    let server = TcpListener::bind("127.0.0.1:0")?;
    let mut config = api(&format!("http://{}/v1", server.local_addr()?));
    config.key_env = "NYX_TEST_UNSET_9137_API_KEY".into();
    let error = config.discover().unwrap_err();
    assert!(error.to_string().contains(&config.key_env));
    let mut role = engine.settings.roles[0].clone();
    role.engine = Provider::Api(config.id);
    role.model.clone_from(&config.models[0]);
    role.read_only = true;
    role.effort.clear();
    engine.settings.apis.push(config.clone());
    engine.settings.roles[0] = role.clone();
    engine.settings.setup_pending = false;
    let id = engine.create(None, role, None)?;
    engine.enqueue(id, "first".into(), vec![])?;
    engine.enqueue(id, "next".into(), vec![])?;
    idle(&mut engine);
    let turn = &engine.sessions[0].turns[0];
    assert_eq!(turn.access_issue(), Some(AccessIssue::MissingKey));
    assert!(turn.answer().contains(&config.key_env));
    assert_eq!(engine.sessions[0].queued(), 1);

    let mock = thread::spawn(move || -> Result<()> {
        let denied = json!({"error":{"code":"insufficient_quota","message":"private-diagnostic"}});
        let success = json!({"choices":[{"message":{"content":"HTTP 401 Unauthorized"},"finish_reason":"stop"}]});
        for (status, data, text) in [
            ("401 Unauthorized", &denied, ""),
            ("401 Unauthorized", &denied, "first"),
            ("200 OK", &success, "first"),
            ("200 OK", &success, "next"),
            ("403 Forbidden", &denied, "forbidden"),
            (
                "200 OK",
                &json!({"error":{"code":"invalid_api_key","message":"private-diagnostic"}}),
                "invalid",
            ),
        ] {
            let (mut socket, headers, body) = request_from(&server)?;
            if text.is_empty() {
                assert!(headers.starts_with("GET /v1/models "));
            } else {
                let messages = body["messages"].as_array().unwrap();
                assert_eq!(messages.last().unwrap()["content"], text);
            }
            let response = data.to_string();
            write!(
                socket,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                response.len()
            )?;
        }
        Ok(())
    });
    engine.settings.apis[0].enabled = false;
    assert!(engine.resolve_limit(id, true).is_err());
    assert_eq!(engine.sessions[0].blocked(), Some(0));
    assert!(engine.timers.is_empty());
    let api = &mut engine.settings.apis[0];
    api.enabled = true;
    api.key_env.clear();
    let error = api.discover().unwrap_err().to_string();
    assert!(error.contains("401") && error.contains("test-server"));
    engine.store.save_settings(&engine.settings)?;
    engine.resolve_limit(id, true)?;
    idle(&mut engine);
    drop(engine);
    let mut engine = open()?;
    let session = &engine.sessions[0];
    assert_eq!(
        session.turns[1].access_issue(),
        Some(AccessIssue::Unauthorized)
    );
    assert!(session.status_label("").contains("401"));
    assert_eq!(session.queued(), 1);
    assert!(engine.timers.is_empty());
    engine.resolve_limit(id, true)?;
    idle(&mut engine);
    assert_eq!(engine.sessions[0].turns[2].retry_of, Some(1));
    assert_eq!(engine.sessions[0].turns[3].status, Status::Done);
    for (text, issue) in [
        ("forbidden", AccessIssue::Forbidden),
        ("invalid", AccessIssue::InvalidKey),
    ] {
        engine.enqueue(id, text.into(), vec![])?;
        idle(&mut engine);
        let session = &engine.sessions[0];
        let turn = session.turns.last().unwrap();
        assert_eq!(turn.access_issue(), Some(issue));
        assert!(turn.answer().contains(issue.label()));
        if issue == AccessIssue::Forbidden {
            assert!(turn.answer().contains("can use this model"));
        }
        assert!(!serde_json::to_string(session)?.contains("private-diagnostic"));
        engine.resolve_limit(id, false)?;
    }
    mock.join().unwrap()
}
