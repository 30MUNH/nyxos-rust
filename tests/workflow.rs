//! Re-exec this test process as a deterministic CLI. No network or AI account.
use nyxos_rust::{
    context,
    engine::Engine,
    model::{AccessIssue, Provider, Status, roster},
    protocol,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufRead},
    thread,
    time::{Duration, Instant},
};

fn server() {
    let mut tid = String::from("fixture");
    let mut resumed = false;
    let mut lines = io::stdin().lock().lines();
    let mut turn = 0;
    while let Some(Ok(line)) = lines.next() {
        let m: Value = serde_json::from_str(&line).unwrap();
        let id = &m["id"];
        let p = &m["params"];
        match m["method"].as_str().unwrap() {
            "initialize" => {
                if std::path::Path::new("logged-out").exists() {
                    println!(
                        "{}",
                        json!({"id":id,"error":{"code":-32000,"message":"private-diagnostic","data":{"codexErrorInfo":"unauthorized"}}})
                    );
                    return;
                }
                if std::path::Path::new("stderr-only").exists() {
                    eprintln!("Not logged in. Please run codex login. private-diagnostic");
                    // Stay alive as if waiting for interactive login.
                    let _ = lines.next();
                    return;
                }
                if std::path::Path::new("no-server").exists() {
                    return;
                }
                println!("{}", json!({"id":id,"result":{}}));
            }
            "initialized" => {}
            "account/rateLimits/read" => println!(
                "{}",
                json!({"id":id,"result":{"rateLimits":{"primary":{"usedPercent":23,"windowDurationMins":300},"secondary":{"usedPercent":71,"windowDurationMins":10080},"credits":{"balance":"8.4"}}}})
            ),
            "model/list" => println!(
                "{}",
                json!({"id":id,"result":{"data":[{"model":"x"},{"model":"hide","hidden":true}]}})
            ),
            "thread/start" | "thread/resume" | "thread/fork" => {
                if m["method"] == "thread/fork" {
                    if p["threadId"] == "fixture" {
                        assert_eq!(p["lastTurnId"], "turn-1");
                    } else {
                        assert_eq!(p["threadId"], "old-codex");
                    }
                    assert!(p.get("path").is_none());
                    assert_eq!(p["deferGoalContinuation"], true);
                    tid = "independent".into();
                }
                assert_ne!(p["sandbox"], "danger-full-access");
                assert_eq!(p["config"]["sandbox_workspace_write.network_access"], false);
                resumed = m["method"] == "thread/resume";
                if resumed {
                    tid = p["threadId"].as_str().unwrap().into();
                }
                if p["developerInstructions"]
                    .as_str()
                    .is_some_and(|s| s.contains("nyx_delegate"))
                {
                    assert_eq!(p["dynamicTools"][0]["name"], "nyx_delegate");
                }
                println!(
                    "{}",
                    json!({"id":id,"result":{"thread":{"id":tid},"model":"test-model"}})
                );
            }
            "turn/start" => {
                turn += 1;
                let key = format!("turn-{turn}");
                let input = p["input"].as_array().unwrap().last().unwrap()["text"]
                    .as_str()
                    .unwrap();
                assert_eq!(p["threadId"], tid);
                println!("{}", json!({"id":id,"result":{"turn":{"id":key}}}));
                if input == "expired" && std::path::Path::new("expired").exists() {
                    println!(
                        "{}",
                        json!({"method":"error","params":{"threadId":tid,"turnId":key,"willRetry":false,
                        "error":{"codexErrorInfo":{"httpConnectionFailed":{"httpStatusCode":401}},"message":"private-diagnostic"}}})
                    );
                    continue;
                }
                if input == "redirect" {
                    let req: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
                    assert_eq!(req["method"], "turn/steer");
                    assert_eq!(req["params"]["expectedTurnId"], key);
                    assert_eq!(req["params"]["input"][0]["text"], "updated task");
                    println!("{}", json!({"id":req["id"],"result":{"turnId":key}}));
                    println!(
                        "{}",
                        json!({"method":"turn/diff/updated","params":{"threadId":tid,"turnId":key,"diff":"diff --git a/a b/a\n+password=private_fixture"}})
                    );
                }
                if input == "hang" {
                    continue;
                }
                if input == "disconnect" {
                    return;
                }
                if input == "hidden input text" {
                    let item =
                        json!({"type":"commandExecution","id":"top","command":"cat src/demo.rs"});
                    println!(
                        "{}",
                        json!({"method":"item/started","params":{"threadId":tid,"turnId":key,"item":item}})
                    );
                    println!(
                        "{}",
                        json!({"method":"item/commandExecution/outputDelta","params":{"threadId":tid,"turnId":key,"itemId":"top","delta":"output from stream"}})
                    );
                    println!(
                        "{}",
                        json!({"method":"item/completed","params":{"threadId":tid,"turnId":key,"item":item}})
                    );
                    println!(
                        "{}",
                        json!({"method":"item/completed","params":{"threadId":tid,"turnId":key,"item":{
                            "type":"fileChange","id":"edit","changes":[{"kind":{"type":"update"},"path":"src/demo.rs","diff":"@@ -1 +1 @@\n-old\n+new"}]
                        }}})
                    );
                }
                if input == "review" {
                    println!(
                        "{}",
                        json!({"method":"turn/plan/updated","params":{
                            "threadId":tid,"turnId":key,"plan":[{"step":"Review","status":"inProgress"}]
                        }})
                    );
                    println!(
                        "{}",
                        json!({"method":"item/completed","params":{
                            "threadId":tid,"turnId":key,"item":{"type":"commandExecution","id":"cmd","command":"pwd","aggregatedOutput":"review output","exitCode":0}
                        }})
                    );
                }
                if input == "children" {
                    for child in ["a", "b"] {
                        println!(
                            "{}",
                            json!({"method":"item/completed","params":{
                                "threadId":tid,"turnId":key,
                                "item":{"type":"subAgentActivity","kind":"started","id":child,"agentPath":"/tester","agentThreadId":child}
                            }})
                        );
                        println!(
                            "{}",
                            json!({"method":"item/started","params":{"threadId":child,"turnId":"nested",
                                "item":{"type":"commandExecution","id":"cmd","command":"test"}
                            }})
                        );
                        println!(
                            "{}",
                            json!({"method":"item/commandExecution/outputDelta","params":{
                                "threadId":child,"turnId":"nested","itemId":"cmd","delta":format!("worker {child} token=private_fixture")
                            }})
                        );
                    }
                    println!(
                        "{}",
                        json!({"method":"item/completed","params":{"threadId":"unrelated",
                            "item":{"type":"agentMessage","id":"ignore","text":"wrong thread"}
                        }})
                    );
                    println!(
                        "{}",
                        json!({"method":"item/tool/requestUserInput","id":"pause","params":{"threadId":tid,"turnId":key}})
                    );
                    let reply: Value =
                        serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
                    assert_eq!(reply["id"], "pause");
                    for child in ["a", "b"] {
                        println!(
                            "{}",
                            json!({"method":"item/completed","params":{"threadId":child,"turnId":"nested",
                                "item":{"type":"commandExecution","id":"cmd","command":"test","aggregatedOutput":child,"exitCode":if child=="a"{0}else{1}}
                            }})
                        );
                        println!(
                            "{}",
                            json!({"method":"turn/completed","params":{"threadId":child,"turn":{
                                "id":"nested","status":if child=="a"{"completed"}else{"failed"}
                            }}})
                        );
                    }
                }
                let mut answer = format!("{}-{turn}", if resumed { "resumed" } else { "ok" });
                if input == "approve" || input == "delegate" || input == "propose" {
                    let request = match input {
                        "approve" => {
                            json!({"method":"item/commandExecution/requestApproval","params":{"command":"pwd","threadId":tid,"turnId":key},"id":"approval"})
                        }
                        "propose" => {
                            json!({"method":"item/tool/call","params":{"tool":"nyx_propose","arguments":{"name":"analyst","instructions":"metrics"}},"id":"approval"})
                        }
                        _ => {
                            json!({"method":"item/tool/call","params":{"tool":"nyx_delegate","arguments":{"role":"cross-reviewer","task":"review"}},"id":"approval"})
                        }
                    };
                    println!("{request}");
                    let reply: Value =
                        serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
                    assert_eq!(reply["id"], "approval");
                    answer = reply["result"].to_string();
                }
                println!(
                    "{}",
                    json!({"method":"item/agentMessage/delta","params":{"threadId":tid,"turnId":key,"itemId":"A","delta":"test"}})
                );
                println!(
                    "{}",
                    json!({"method":"item/completed","params":{"threadId":tid,"turnId":key,"item":{"type":"agentMessage","id":"A","text":answer}}})
                );
                println!(
                    "{}",
                    json!({"method":"account/rateLimits/updated","params":{"rateLimits":{"primary":{"usedPercent":76,"windowDurationMins":300}}}})
                );
                println!(
                    "{}",
                    json!({"method":"thread/tokenUsage/updated","params":{"threadId":tid,"turnId":key,"tokenUsage":{"modelContextWindow":8000,"last":{"totalTokens":2000},"total":{"inputTokens":300*turn,"cachedInputTokens":100*turn,"outputTokens":20*turn}}}})
                );
                for target in ["wrong", &key] {
                    println!(
                        "{}",
                        json!({"method":"turn/completed","params":{"threadId":tid,"turn":{"id":target,"status":"completed"}}})
                    );
                }
            }
            "turn/interrupt" => return,
            _ => panic!(),
        }
    }
}
fn until(e: &mut Engine, done: impl Fn(&Engine) -> bool) {
    let start = Instant::now();
    loop {
        e.tick();
        if done(e) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(6),
            "timeout {:?} {:?}",
            e.errors,
            e.sessions
        );
        thread::sleep(Duration::from_millis(2));
    }
    assert!(e.errors.is_empty());
}
// Simulate a CLI that reports success before committing the transcript on EOF.
fn delayed_transcript(args: &[String]) {
    let mut lines = io::stdin().lock().lines();
    lines.next().unwrap().unwrap();
    let user = serde_json::from_str::<Value>(&lines.next().unwrap().unwrap()).unwrap();
    let task = user["message"]["content"][0]["text"].as_str().unwrap();
    let fork = args.iter().any(|arg| arg == "--fork-session");
    if args.iter().any(|arg| arg == "--resume") {
        assert_eq!(fs::read_to_string("transcript").unwrap(), "ready");
    }
    let id = if fork { "branch" } else { "original" };
    println!(
        "{}",
        json!({"type":"system","subtype":"init","session_id":id})
    );
    println!(
        "{}",
        json!({"type":"result","subtype":"success","result":task})
    );
    if task == "first" {
        assert!(lines.next().is_none());
        let start = Instant::now();
        while !std::path::Path::new("commit").exists() {
            assert!(start.elapsed() < Duration::from_secs(2));
            thread::sleep(Duration::from_millis(5));
        }
        fs::write("transcript", "ready").unwrap();
    }
}

fn claude_shutdown() {
    for action in ["queue", "resume", "fork"] {
        let root = tempfile::tempdir().unwrap();
        let mut engine =
            Engine::open(root.path().join("data"), std::env::current_exe().unwrap()).unwrap();
        let mut role = roster().remove(0);
        role.engine = Provider::Claude;
        role.model = "test-drain".into();
        let project = root.path().join("project");
        fs::create_dir(&project).unwrap();
        let id = engine.create(Some(&project), role, None).unwrap();
        engine.enqueue(id, "first".into(), vec![]).unwrap();
        if action == "queue" {
            engine.enqueue(id, "second".into(), vec![]).unwrap();
        }
        until(&mut engine, |e| {
            e.sessions[0].turns[0].status == Status::Done
        });
        assert!(!project.join("transcript").exists());
        let next = if action == "fork" {
            engine.branch(0, 1, false).unwrap()
        } else {
            id
        };
        if action != "queue" {
            engine.enqueue(next, "second".into(), vec![]).unwrap();
        }
        // Let a prematurely launched reader see the missing transcript.
        thread::sleep(Duration::from_millis(60));
        fs::write(project.join("commit"), "").unwrap();
        until(&mut engine, |e| e.timers.is_empty());
        let session = &engine.sessions[engine.index(next).unwrap()];
        assert_eq!(session.status(), Some(&Status::Done), "{action}");
        assert_eq!(session.turns.last().unwrap().answer(), "second");
    }
    println!("ok · Claude result before exit, transcript barrier on queue, resume and fork");
}

fn claude_cli() {
    let args = std::env::args().collect::<Vec<_>>();
    let flag = |name: &str| args[args.iter().position(|s| s == name).unwrap() + 1].as_str();
    if args.get(2).is_some_and(|arg| arg == "/usage") {
        assert_eq!(flag("--tools"), "");
        assert!(args.iter().any(|a| a == "--no-session-persistence"));
        println!(
            "{}",
            json!({"type":"assistant","usage_report":{"rate_limits":{"limits":[{"kind":"five_hour","percent":47},{"kind":"seven_day","percent":64}],"extra_usage":{"is_enabled":true,"used_credits":350,"monthly_limit":1000,"currency":"USD"}}}})
        );
        return;
    }
    if flag("--model") == "test-auth" {
        let mut input = io::stdin().lock().lines();
        assert!(input.next().is_some() && input.next().is_some());
        println!(
            "{}",
            json!({"type":"assistant","error":"authentication_failed","message":{"content":[{"type":"text","text":"private-diagnostic"}]}})
        );
        return;
    }
    if flag("--model") == "test-drain" {
        return delayed_transcript(&args);
    }
    let first = args.iter().any(|s| s == "--fork-session");
    assert_eq!(
        flag("--resume"),
        if first { "old-claude" } else { "local-claude" }
    );
    assert_eq!(flag("--model"), "claude-opus-5-5");
    assert_eq!(flag("--effort"), "high");
    assert_eq!(flag("--permission-prompt-tool"), "stdio");
    let mut input = io::stdin().lock().lines();
    let mut next = || serde_json::from_str::<Value>(&input.next().unwrap().unwrap()).unwrap();
    assert_eq!(next()["request"]["subtype"], "initialize");
    assert_eq!(next()["type"], "user");
    println!(
        "{}",
        json!({"type":"system","subtype":"init","session_id":"local-claude","model":"claude-opus-5-5"})
    );
    let request = if first {
        json!({"subtype":"can_use_tool","tool_name":"Read","input":{"file_path":"demo.txt"}})
    } else {
        json!({"subtype":"mcp_message","server_name":"nyx","message":{"id":9,"method":"tools/call","params":{"name":"nyx_delegate","arguments":{"role":"cross-reviewer","task":"check"}}}})
    };
    println!(
        "{}",
        json!({"type":"control_request","request_id":"ask","request":request})
    );
    let reply = next();
    assert_eq!(reply["response"]["request_id"], "ask");
    let res = &reply["response"]["response"];
    println!(
        "{}",
        json!({"type":"rate_limit_event","rate_limit_info":{"rateLimitType":"five_hour","utilization":0.85}})
    );
    println!(
        "{}",
        json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","id":"read-1","input":{"file_path":"demo.txt","offset":3}}]}})
    );
    println!(
        "{}",
        json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"read-1","content":"sample text"}]}})
    );
    let total = if first { 0.125 } else { 0.375 };
    if first {
        assert_eq!(res["behavior"], "allow");
        assert_eq!(res["updatedInput"]["file_path"], "demo.txt");
        println!(
            "{}",
            json!({"type":"assistant","message":{"content":[
                {"type":"tool_use","name":"Agent","id":"agent-1","input":{"description":"inspect","subagent_type":"reviewer"}}
            ]}})
        );
        println!(
            "{}",
            json!({"type":"assistant","parent_tool_use_id":"agent-1","message":{"content":[
                {"type":"text","text":"private child progress"},
                {"type":"tool_use","name":"Bash","id":"tool-1","input":{"command":"pwd"}}
            ]}})
        );
        println!(
            "{}",
            json!({"type":"user","parent_tool_use_id":"agent-1","message":{"content":[
                {"type":"tool_result","tool_use_id":"tool-1","content":"mock result"}
            ]}})
        );
        println!(
            "{}",
            json!({"type":"user","message":{"content":[
                {"type":"tool_result","tool_use_id":"agent-1","content":"child finished"}
            ]}})
        );
    } else {
        assert_eq!(res["mcp_response"]["result"]["isError"], false)
    }
    println!(
        "{}",
        json!({"type":"stream_event","event":{"delta":{"type":"text_delta","text":"done"}}})
    );
    println!(
        "{}",
        json!({"type":"assistant","message":{"content":[{"type":"text","text":"done"}]}})
    );
    println!(
        "{}",
        json!({"type":"result","subtype":"success","total_cost_usd":total,"usage":{"input_tokens":7,"cache_read_input_tokens":40,"output_tokens":3}})
    );
}

/// A deterministic Agent Client Protocol agent. Its files are in the session folder.
fn acp_agent() {
    let say = |v: Value| println!("{v}");
    let log = |line: &str| {
        use io::Write;
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("acp.log")
            .unwrap();
        writeln!(f, "{line}").unwrap();
    };
    let update =
        |u: Value| say(json!({"method":"session/update","params":{"sessionId":"s1","update":u}}));
    let text =
        |t: &str| json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":t}});
    let mut lines = io::stdin().lock().lines();
    let mut next =
        || -> Option<Value> { Some(serde_json::from_str(&lines.next()?.ok()?).unwrap()) };
    while let Some(m) = next() {
        let id = &m["id"];
        let p = &m["params"];
        let method = m["method"].as_str().unwrap();
        log(method);
        match method {
            "initialize" => {
                assert_eq!(p["clientCapabilities"]["terminal"], false);
                say(
                    json!({"id":id,"result":{"protocolVersion":1,"agentCapabilities":{"loadSession":true}}}),
                );
            }
            "session/new" if std::path::Path::new("logged-out").exists() => {
                say(json!({"id":id,"error":{"code":-32000,"message":"private-diagnostic"}}))
            }
            "session/new" | "session/load" => {
                if method == "session/load" {
                    assert_eq!(p["sessionId"], "s1");
                    update(text("old history"));
                }
                say(json!({"id":id,"result":{"sessionId":"s1","configOptions":[
                    {"id":"m","category":"model","type":"select","currentValue":"big/one","options":[
                        {"group":"g","options":[{"value":"small","name":"S"},{"value":"big/one","name":"B"},{"value":"not valid!","name":"X"}]}]},
                    {"id":"mode","category":"mode","type":"select","currentValue":"code","options":[
                        {"value":"code","name":"Code"},{"value":"plan","name":"Plan"}]}]}}));
            }
            "session/set_config_option" => {
                log(&format!("{}={}", p["configId"], p["value"]));
                say(json!({"id":id,"result":{"configOptions":[]}}));
            }
            "session/prompt" => {
                let prompt = p["prompt"][0]["text"].as_str().unwrap();
                if prompt.contains("wait") {
                    let cancel = next().unwrap();
                    assert_eq!(cancel["method"], "session/cancel");
                    log("cancelled");
                    say(json!({"id":id,"result":{"stopReason":"cancelled"}}));
                    continue;
                }
                // A method that NyxOS does not offer must get an error, not silence.
                say(json!({"id":"fs","method":"fs/read_text_file","params":{}}));
                assert_eq!(next().unwrap()["error"]["code"], -32601);
                update(text("Let me "));
                update(text("check."));
                update(
                    json!({"sessionUpdate":"tool_call","toolCallId":"t1","title":"Run","kind":"execute","status":"pending","rawInput":{"command":"cargo test"}}),
                );
                say(
                    json!({"id":9,"method":"session/request_permission","params":{"sessionId":"s1",
                    "toolCall":{"toolCallId":"t1"},"options":[
                        {"optionId":"always","name":"Always","kind":"allow_always"},
                        {"optionId":"once","name":"Once","kind":"allow_once"},
                        {"optionId":"no","name":"No","kind":"reject_once"}]}}),
                );
                let choice = next().unwrap();
                assert_eq!(choice["id"], 9);
                let choice = choice["result"]["outcome"]["optionId"]
                    .as_str()
                    .unwrap()
                    .to_owned();
                log(&choice);
                let done = if choice != "once" {
                    json!({"sessionUpdate":"tool_call_update","toolCallId":"t1","status":"failed"})
                } else if prompt.contains("no-code") {
                    json!({"sessionUpdate":"tool_call_update","toolCallId":"t1","status":"completed"})
                } else {
                    json!({"sessionUpdate":"tool_call_update","toolCallId":"t1","status":"completed","rawOutput":{"exitCode":0,"output":"2 passed"}})
                };
                update(done);
                update(
                    json!({"sessionUpdate":"usage_update","used":50,"size":200,"cost":{"amount":0.5,"currency":"USD"}}),
                );
                update(text("All "));
                update(text("done"));
                say(json!({"id":id,"result":{"stopReason":"end_turn"}}));
            }
            other => panic!("{other}"),
        }
    }
}

fn acp() {
    use nyxos_rust::model::{Connector, ConnectorId};
    let root = tempfile::tempdir().unwrap();
    let project = root.path().join("project");
    fs::create_dir(&project).unwrap();
    let exe = std::env::current_exe().unwrap();
    let open = || Engine::open(root.path().join("data"), exe.clone()).unwrap();
    let log = || fs::read_to_string(project.join("acp.log")).unwrap_or_default();
    let idle = |e: &Engine| e.timers.is_empty();
    let name = ConnectorId::try_from("fake".to_owned()).unwrap();
    let mut role = roster().remove(0);
    role.engine = Provider::Plugin(name);
    role.model.clear();
    role.effort.clear();
    role.read_only = false;
    // Most agents come from npm, which installs a `.cmd` file on Windows.
    let agent = if cfg!(windows) {
        let path = root.path().join("agent.cmd");
        fs::write(&path, format!("@\"{}\" %*\r\n", exe.display())).unwrap();
        path
    } else {
        exe.clone()
    };
    let mut e = open();
    e.settings.connectors.push(Connector {
        id: name,
        executable: agent,
        models: vec![],
        enabled: true,
        writes: true,
        acp: Some(vec!["acp".into()]),
    });
    e.save_config();
    let id = e.create(Some(&project), role.clone(), None).unwrap();
    let send = |e: &mut Engine, prompt: &str| {
        e.enqueue(id, prompt.into(), vec![]).unwrap();
        e.sessions[0].turns.last_mut().unwrap().required_test = "cargo test".into();
    };

    // Approve once. The exit code proves the required test.
    send(&mut e, "one");
    until(&mut e, |e| !e.pending.is_empty());
    assert!(e.pending[0].request.detail.contains("cargo test"));
    e.decide(0, true).unwrap();
    until(&mut e, idle);
    let turn = &e.sessions[0].turns[0];
    assert_eq!((&turn.status, turn.answer()), (&Status::Done, "All done"));
    assert_eq!(turn.checks.get("cargo test"), Some(&true));
    assert_eq!(turn.cost.unwrap().usd, 0.5);
    assert!(
        turn.entries
            .iter()
            .any(|e| e.kind == "commentary" && e.text == "Let me check.")
    );
    assert!(
        turn.entries
            .iter()
            .any(|e| e.kind == "tool" && e.text.contains("2 passed"))
    );
    assert_eq!(e.settings.connectors[0].models, ["big/one", "small"]);

    // The next turn keeps the same process. Completion without a code proves nothing.
    send(&mut e, "no-code");
    until(&mut e, |e| !e.pending.is_empty());
    e.decide(0, true).unwrap();
    until(&mut e, idle);
    assert!(e.sessions[0].turns[1].checks.is_empty());
    assert_eq!(log().matches("initialize").count(), 1);

    // After a restart the conversation is loaded, and its replay is not shown again.
    drop(e);
    let mut e = open();
    send(&mut e, "three");
    until(&mut e, |e| !e.pending.is_empty());
    e.decide(0, false).unwrap();
    until(&mut e, idle);
    let turn = &e.sessions[0].turns[2];
    assert_eq!(turn.answer(), "All done");
    assert!(!turn.entries.iter().any(|e| e.text.contains("old history")));
    assert_eq!(turn.checks.get("cargo test"), Some(&false));
    assert!(log().contains("session/load") && log().lines().any(|l| l == "no"));

    // Stopping tells the agent before its process ends.
    send(&mut e, "wait");
    until(&mut e, |_| log().matches("session/prompt").count() == 4);
    e.stop(id, false);
    until(&mut e, idle);
    assert_eq!(e.sessions[0].turns[3].status, Status::Stopped);
    assert!(log().contains("cancelled"));

    // A read-only role uses plan mode. Its command is rejected without asking.
    role.read_only = true;
    role.model = "small".into();
    let reader = e.create(Some(&project), role.clone(), None).unwrap();
    e.enqueue(reader, "read".into(), vec![]).unwrap();
    until(&mut e, idle);
    assert!(e.pending.is_empty());
    assert!(log().contains("\"mode\"=\"plan\"") && log().contains("\"m\"=\"small\""));
    assert_eq!(log().lines().filter(|l| *l == "no").count(), 2);

    fs::write(project.join("logged-out"), "").unwrap();
    let out = e.create(Some(&project), role, None).unwrap();
    e.enqueue(out, "hello".into(), vec![]).unwrap();
    until(&mut e, idle);
    let turn = &e.sessions.iter().find(|s| s.id == out).unwrap().turns[0];
    assert_eq!(turn.access_issue(), Some(AccessIssue::Login));
    assert!(!turn.answer().contains("private-diagnostic"));
    println!("ok · ACP approval, checks, restore, stop, read-only and sign-in");
}

fn access_errors() {
    for (marker, provider, issue, command) in [
        (
            "logged-out",
            Provider::Codex,
            AccessIssue::Unauthorized,
            "codex login",
        ),
        (
            "stderr-only",
            Provider::Codex,
            AccessIssue::Login,
            "codex login",
        ),
        (
            "expired",
            Provider::Codex,
            AccessIssue::Unauthorized,
            "codex login",
        ),
        (
            "claude",
            Provider::Claude,
            AccessIssue::Login,
            "claude auth login",
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let exe = std::env::current_exe().unwrap();
        let mut engine = Engine::open(root.path().join("data"), exe.clone()).unwrap();
        let mut role = roster().remove(0);
        role.engine = provider;
        role.model = "test-auth".into();
        role.effort.clear();
        role.read_only = true;
        let id = engine.create(None, role, None).unwrap();
        let dir = &engine.sessions[0].cwd;
        let file = dir.join(marker);
        fs::write(&file, "").unwrap();
        if marker == "logged-out" {
            let error = protocol::models(&exe, dir).unwrap_err().to_string();
            assert!(error.contains(command) && !error.contains("private-diagnostic"));
        }
        engine.enqueue(id, marker.into(), vec![]).unwrap();
        engine.enqueue(id, "next".into(), vec![]).unwrap();
        until(&mut engine, |e| e.timers.is_empty());
        let session = &engine.sessions[0];
        let turn = &session.turns[0];
        assert_eq!(
            turn.access_issue(),
            Some(issue),
            "{marker}: {}",
            turn.answer()
        );
        assert_eq!(session.queued(), 1);
        assert!(turn.answer().contains(command));
        assert!(
            !serde_json::to_string(session)
                .unwrap()
                .contains("private-diagnostic")
        );
        if provider == Provider::Codex {
            fs::remove_file(file).unwrap();
            engine.resolve_limit(id, true).unwrap();
            until(&mut engine, |e| e.timers.is_empty());
            assert_eq!(engine.sessions[0].turns[1].retry_of, Some(0));
            assert_eq!(
                engine.sessions[0].turns[2].status,
                Status::Done,
                "{marker}: {:?}",
                engine.sessions[0].turns
            );
        }
    }
    println!("ok · Codex and Claude authentication, queue hold and retry");
}

fn imported() {
    access_errors();
    claude_shutdown();
    let meter =
        nyxos_rust::meter::query(Provider::Claude, &std::env::current_exe().unwrap()).unwrap();
    assert_eq!(meter.windows.len(), 3);
    assert_eq!(meter.peak(meter.at).unwrap().used, 64.);
    assert!(meter.credits[0].contains("$3.50 / $10.00"));
    use sha2::{Digest, Sha256};
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let exe = std::env::current_exe().unwrap();
    let open = || Engine::open(data.clone(), exe.clone()).unwrap();
    {
        let mut e = open();
        e.settings.imported_roster = true;
        e.settings.roles[1].engine = Provider::Claude;
        e.settings.roles[1].model = "claude-opus-5-5".into();
        e.settings.roles[1].effort = "high".into();
    }
    let mut index = vec![];
    let root = data.join("imported");
    for provider in ["codex", "claude", "missing"] {
        let file = format!("{provider}/sample.jsonl");
        fs::create_dir_all(root.join(provider)).unwrap();
        let history=if provider=="codex"{
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"hello"}]}})
        }else{json!({"type":"user","message":{"content":"hello"}})}.to_string();
        fs::write(root.join(&file), &history).unwrap();
        let cwd = data.join("scratch");
        index.push(json!({"id":format!("old-{provider}"),"cwd":cwd,"originalCwd":cwd,
            "missing":provider=="missing","title":"test","pinned":true,"scratch":true,
            "engine":if provider=="claude"{"claude"}else{"codex"},"lastAgent":"lead",
            "path":file,"digest":format!("{:x}",Sha256::digest(history.as_bytes())),"updatedAt":12.3}));
    }
    fs::write(root.join("index.json"), serde_json::to_vec(&index).unwrap()).unwrap();
    let mut e = open();
    assert_eq!(e.sessions.len(), 2);
    for s in &e.sessions {
        let b = s.snapshot.as_ref().unwrap();
        let items = nyxos_rust::history::load(&b.file(&data).unwrap(), b.engine).unwrap();
        assert!(s.pinned && s.turns.is_empty() && s.thread.is_none());
        assert_eq!(items[0].text, "hello");
    }
    let codex = e
        .sessions
        .iter()
        .find(|s| s.role.engine == Provider::Codex)
        .unwrap()
        .id;
    let claude = e
        .sessions
        .iter()
        .find(|s| s.role.engine == Provider::Claude)
        .unwrap()
        .id;
    e.enqueue(codex, "check".into(), vec![]).unwrap();
    until(&mut e, |e| e.timers.is_empty());
    assert_eq!(
        e.sessions[e.index(codex).unwrap()].thread.as_deref(),
        Some("independent")
    );
    for n in 0..2 {
        drop(e);
        e = open();
        assert_eq!(e.sessions.len(), 2);
        e.enqueue(claude, "test".into(), vec![]).unwrap();
        until(&mut e, |e| !e.pending.is_empty());
        if n == 0 {
            assert!(e.handle_directly(0).is_err());
            assert_eq!(e.pending.len(), 1);
        }
        e.decide(0, true).unwrap();
        until(&mut e, |e| e.timers.is_empty());
        let s = &e.sessions[e.index(claude).unwrap()];
        assert_eq!(s.thread.as_deref(), Some("local-claude"));
        assert_eq!(s.turns[n].answer(), "done");
        if n == 0 {
            let log = &e.agents.logs[0];
            assert_eq!(log.status, Status::Done);
            assert_eq!(log.entries[1].text, "$ pwd\nmock result");
            assert!(!s.turns[n].entries.iter().any(|x| x.text.contains("child")));
        }
        assert_eq!(s.turns[n].usage.unwrap().net(), 10);
        assert_eq!(e.meters["Claude"].windows[0].used, 85.);
        let read = s.turns[n]
            .entries
            .iter()
            .find(|x| x.id == "read-1")
            .unwrap();
        assert_eq!(read.kind, "tool");
        assert_eq!(read.text, "Read demo.txt:3\nsample text");
        if n == 1 {
            let cost = s.turns[n].cost.unwrap();
            assert!(cost.estimated);
            assert_eq!(cost.usd, 0.25);
        }
    }
    assert_eq!(e.sessions.len(), 3);
    println!(
        "ok · import, skip missing folders, independent Codex fork, Claude fork/resume, approvals, delegation"
    );
}
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("app-server") => return server(),
        Some("-p") => return claude_cli(),
        Some("acp") => return acp_agent(),
        Some("imported") => return imported(),
        Some("exec") => {
            let args = std::env::args().collect::<Vec<_>>();
            assert!(args.iter().any(|v| v == "read-only"));
            println!(
                "{}",
                json!({"type":"thread.started","thread_id":"fallback"})
            );
            println!(
                "{}",
                json!({"type":"item.completed","item":{"id":"x","type":"agent_message","text":"fallback"}})
            );
            println!(
                "{}",
                json!({"type":"turn.completed","usage":{"input_tokens":55,"output_tokens":3}})
            );
            return;
        }
        _ => {}
    }
    acp();
    let mock = std::env::current_exe().unwrap();
    assert!(
        std::process::Command::new(&mock)
            .env("NYX_CLAUDE_BIN", &mock)
            .arg("imported")
            .status()
            .unwrap()
            .success()
    );
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let exe = std::env::current_exe().unwrap();
    let meter = nyxos_rust::meter::query(Provider::Codex, &exe).unwrap();
    assert_eq!(meter.windows.len(), 2);
    assert_eq!(meter.peak(meter.at).unwrap().name, "7 days");
    assert_eq!(meter.credits[0], "8.4 credit left");
    assert_eq!(protocol::models(&exe, root.path()).unwrap(), vec!["x"]);
    let open = || Engine::open(data.clone(), exe.clone()).unwrap();
    let mut e = open();
    let id = e.create(None, roster()[0].clone(), None).unwrap();
    let send = |e: &mut Engine, prompt: &str| e.enqueue(id, prompt.into(), vec![]).unwrap();
    let idle = |e: &Engine| e.timers.is_empty();
    let pending = |e: &Engine| !e.pending.is_empty();
    send(&mut e, "hidden input text");
    send(&mut e, "second");
    until(&mut e, idle);
    let turns = &e.sessions[0].turns;
    assert_eq!(turns.len(), 2);
    let top = turns[0]
        .entries
        .iter()
        .filter(|e| e.id == "top")
        .collect::<Vec<_>>();
    assert_eq!(top.len(), 1);
    assert!(top[0].text.contains("output from stream") && top[0].kind == "tool");
    assert!(
        turns[0]
            .entries
            .iter()
            .any(|e| e.id == "edit" && e.text.contains("\n-old\n+new"))
    );
    for (n, t) in turns.iter().enumerate() {
        assert_eq!(t.status, Status::Done, "{t:?}");
        assert!(t.first.is_some());
        assert_eq!(t.answer(), format!("ok-{}", n + 1));
        assert_eq!(t.usage.unwrap().net(), 220);
        assert_eq!(t.context_percent, Some(25.));
        assert_eq!(e.meters["Codex"].windows.len(), 1);
        assert_eq!(e.meters["Codex"].windows[0].used, 76.);
    }
    assert!(
        !fs::read_to_string(e.export().unwrap())
            .unwrap()
            .contains("hidden input text")
    );
    println!("ok · queue, streaming, usage delta, warm session, metrics");
    for ok in [false, true] {
        send(&mut e, "approve");
        until(&mut e, pending);
        e.decide(0, ok).unwrap();
        until(&mut e, idle);
        assert!(
            e.sessions[0]
                .turns
                .last()
                .unwrap()
                .answer()
                .contains(if ok { "accept" } else { "decline" })
        );
    }
    println!("ok · approve and decline");
    send(&mut e, "hang");
    send(&mut e, "queued");
    until(&mut e, |e| e.sessions[0].turns[4].ready.is_some());
    e.stop(id, true);
    until(&mut e, idle);
    assert!(
        e.sessions[0].turns[4..]
            .iter()
            .all(|t| t.status == Status::Stopped)
    );
    drop(e);
    let mut e = open();
    send(&mut e, "resume");
    until(&mut e, idle);
    assert_eq!(e.sessions[0].turns.last().unwrap().answer(), "resumed-1");
    send(&mut e, "disconnect");
    until(&mut e, idle);
    assert_eq!(e.sessions[0].status(), Some(&Status::Failed));
    println!("ok · cancellation, resume after restart, disconnect");
    let parent = e.create(None, roster()[1].clone(), None).unwrap();
    for task in ["delegate", "propose"] {
        e.enqueue(parent, task.into(), vec![]).unwrap();
        until(&mut e, pending);
        assert!(!e.settings.roles.iter().any(|r| r.name == "analyst"));
        e.decide(0, true).unwrap();
        until(&mut e, idle);
    }
    assert_eq!(e.sessions.len(), 3);
    assert_eq!(e.sessions[2].parent, Some(parent));
    assert!(e.sessions[2].role.read_only);
    assert!(e.sessions[1].turns[0].answer().contains("ok-1"));
    let proposed = e.settings.roles.last().unwrap();
    assert_eq!(proposed.name, "analyst");
    assert!(proposed.read_only);
    assert_eq!((proposed.room, proposed.seat), (7, 1));
    assert_eq!(e.store.settings().unwrap().roles.last(), Some(proposed));
    let log = &e.agents.logs[0];
    assert_eq!(log.session, e.sessions[2].id);
    assert_eq!(log.status, Status::Done);
    assert_eq!(log.entries[0].text, "[>] Review");
    assert!(log.entries[1].text.contains("review output"));
    assert!(!e.sessions[1].turns[0].answer().contains("review output"));
    println!("ok · delegated reviewer result, proposed agent");
    e.enqueue(parent, "delegate".into(), vec![]).unwrap();
    until(&mut e, pending);
    e.pending[0].isolate = true;
    assert!(e.handle_directly(0).is_err());
    e.pending[0].isolate = false;
    e.handle_directly(0).unwrap();
    until(&mut e, idle);
    assert_eq!(e.sessions.len(), 3);
    assert_eq!(e.agents.logs.len(), 1);
    let answer = e.sessions[1].turns.last().unwrap().answer();
    assert!(answer.contains("handled in the main session"));
    assert_eq!(
        serde_json::from_str::<Value>(answer).unwrap()["success"],
        false
    );
    let direct = e.create(None, roster()[0].clone(), None).unwrap();
    e.enqueue(direct, "children".into(), vec![]).unwrap();
    until(&mut e, pending);
    assert_eq!(e.agents.logs.len(), 3);
    for log in &e.agents.logs[1..] {
        assert_eq!(log.status, Status::Running);
        assert_eq!(log.entries.len(), 1);
        assert_eq!(
            log.entries[0].text,
            format!("$ test\nworker {} [redacted]", log.remote)
        );
    }
    e.decide(0, true).unwrap();
    until(&mut e, idle);
    assert_eq!(e.agents.logs[1].status, Status::Done);
    assert_eq!(e.agents.logs[2].status, Status::Failed);
    assert_eq!(e.agents.logs[2].entries.len(), 1);
    assert_eq!(e.agents.logs[2].entries[0].text, "$ test\nb\nexit 1");
    let parent_turn = e.sessions[e.index(direct).unwrap()].turns.last().unwrap();
    assert_eq!(parent_turn.status, Status::Done);
    assert!(
        !parent_turn
            .entries
            .iter()
            .any(|x| x.text.contains("wrong thread") || x.text.contains("$ test"))
    );
    println!("ok · independent child logs, live output, redaction, completion and failure");
    let child = e.create(None, roster()[14].clone(), Some(parent)).unwrap();
    e.enqueue(child, "approve".into(), vec![]).unwrap();
    until(&mut e, pending);
    assert_eq!(e.agents.logs.last().unwrap().status, Status::Waiting);
    e.decide(0, true).unwrap();
    assert_eq!(e.agents.logs.last().unwrap().status, Status::Running);
    until(&mut e, idle);
    e.enqueue(child, "hang".into(), vec![]).unwrap();
    e.stop(child, true);
    until(&mut e, idle);
    assert_eq!(e.agents.logs.last().unwrap().status, Status::Stopped);
    assert_eq!(e.agents.logs.last().unwrap().turn, 1);
    let path = e.sessions[0].cwd.join("no-server");
    fs::write(&path, "test").unwrap();
    let file = context::attach(&e.store, &path).unwrap();
    e.enqueue(id, "fallback".into(), vec![file]).unwrap();
    until(&mut e, idle);
    assert_eq!(e.sessions[0].turns.last().unwrap().answer(), "fallback");
    println!("ok · exec fallback before turn start");
    let test = e.create(None, roster()[0].clone(), None).unwrap();
    e.select(test);
    let i = e.index(test).unwrap();
    e.enqueue(test, "redirect".into(), vec![]).unwrap();
    until(&mut e, |e| e.sessions[i].turns[0].turn_id.is_some());
    e.steer(test, "updated task".into()).unwrap();
    assert!(e.steer(test, "duplicate".into()).is_err());
    until(&mut e, idle);
    assert_eq!(e.accepted, vec![(test, "updated task".to_string())]);
    let diff = &e.sessions[i].turns[0].diff;
    assert!(diff.contains("diff --git") && !diff.contains("private_fixture"));
    e.enqueue(test, "later".into(), vec![]).unwrap();
    until(&mut e, idle);
    let branch = e.branch(i, 1, false).unwrap();
    assert!(e.sessions[e.index(branch).unwrap()].turns.is_empty());
    e.enqueue(branch, "test".into(), vec![]).unwrap();
    until(&mut e, idle);
    assert_eq!(e.sessions[i].thread.as_deref(), Some("fixture"));
    assert_eq!(
        e.sessions[e.index(branch).unwrap()].thread.as_deref(),
        Some("independent")
    );
    use nyxos_rust::concurrency::Concurrency;
    use nyxos_rust::flows::{Flow, Run};
    assert_eq!(e.settings.concurrency, Concurrency::Auto);
    e.settings.concurrency = Concurrency::Custom(Some(2));
    let mut template = Flow::default();
    template.steps[1].write = true;
    assert!(template.validate(&e.settings.roles).is_err());
    let mut run = Run::new(&e, Flow::default(), "test".into()).unwrap();
    run.advance(&mut e).unwrap();
    assert_eq!(run.ids.len(), 2);
    until(&mut e, idle);
    run.advance(&mut e).unwrap();
    assert_eq!(run.ids.len(), 3);
    until(&mut e, idle);
    run.advance(&mut e).unwrap();
    assert!(run.finished);
    let last = &e.sessions[e.index(run.ids[2]).unwrap()];
    assert!(last.role.read_only && last.turns[0].text.contains("cross-reviewer: ok-1"));
    let mut run = Run::new(&e, Flow::default(), "stop".into()).unwrap();
    run.advance(&mut e).unwrap();
    run.cancel(&mut e);
    until(&mut e, idle);
    run.advance(&mut e).unwrap();
    assert_eq!(run.ids.len(), 2);
    let mut wide = Flow::default();
    let second = wide.steps[1].clone();
    wide.steps.insert(1, second.clone());
    wide.steps.insert(1, second);
    let mut run = Run::new(&e, wide.clone(), "batch".into()).unwrap();
    for expected in [2, 4, 5] {
        run.advance(&mut e).unwrap();
        assert_eq!(run.ids.len(), expected);
        assert!(e.timers.len() <= 2);
        until(&mut e, idle);
    }
    run.advance(&mut e).unwrap();
    assert!(run.finished);
    let final_turn = &e.sessions[e.index(run.ids[4]).unwrap()].turns[0];
    assert_eq!(final_turn.workflow.as_ref().unwrap().0, run.stamp);
    assert_eq!(final_turn.text.matches("playtest-qa: ok-1").count(), 3);
    assert!(final_turn.queue_ms.is_some() && final_turn.delivery_ms.is_some());
    // Lift the cap while two steps are still active, then lower it again.
    // The pending fifth step waits and the next group needs all five results.
    let mut dynamic = wide.clone();
    dynamic.steps.insert(1, dynamic.steps[1].clone());
    let mut run = Run::new(&e, dynamic, "dynamic".into()).unwrap();
    run.advance(&mut e).unwrap();
    assert_eq!(e.timers.len(), 2);
    e.settings.concurrency = Concurrency::Custom(Some(4));
    run.advance(&mut e).unwrap();
    assert_eq!(e.timers.len(), 4);
    e.settings.concurrency = Concurrency::Custom(Some(2));
    run.advance(&mut e).unwrap();
    assert_eq!(run.ids.len(), 4);
    assert_eq!(e.timers.len(), 4);
    until(&mut e, idle);
    run.advance(&mut e).unwrap();
    assert_eq!(run.ids.len(), 5);
    until(&mut e, idle);
    run.advance(&mut e).unwrap();
    assert_eq!(run.ids.len(), 6);
    until(&mut e, idle);
    run.advance(&mut e).unwrap();
    assert!(run.finished);
    let mut large = wide;
    large
        .steps
        .splice(1..1, std::iter::repeat_n(large.steps[1].clone(), 13));
    large.validate(&e.settings.roles).unwrap();
    e.settings.concurrency = Concurrency::Custom(Some(16));
    let mut run = Run::new(&e, large, "large group".into()).unwrap();
    run.advance(&mut e).unwrap();
    assert_eq!(e.timers.len(), 16);
    e.settings.concurrency = Concurrency::Custom(None);
    run.advance(&mut e).unwrap();
    assert_eq!(e.timers.len(), 17);
    until(&mut e, idle);
    run.advance(&mut e).unwrap();
    assert_eq!(run.ids.len(), 18);
    until(&mut e, idle);
    run.advance(&mut e).unwrap();
    assert!(run.finished);
    e.save_config();
    assert_eq!(
        e.store.settings().unwrap().concurrency,
        e.settings.concurrency
    );
    println!(
        "ok · live concurrency changes, group barriers, settings persistence, large templates"
    );
    // Child steps leave the last successful parent warm. Returning to an
    // older parent must resume that thread on a fresh connection.
    e.enqueue(branch, "still warm".into(), vec![]).unwrap();
    until(&mut e, idle);
    assert_eq!(
        e.sessions[e.index(branch).unwrap()].turns[1].answer(),
        "ok-2"
    );
    e.enqueue(test, "back to original".into(), vec![]).unwrap();
    until(&mut e, idle);
    assert_eq!(e.sessions[i].turns[2].answer(), "resumed-1");
    println!(
        "ok · steer, redacted diff, independent fork by turn, bounded parallel workflow, stop"
    );
}
