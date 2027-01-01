use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};

// Agent Client Protocol v1: JSON-RPC over stdio, shared by many agent CLIs.
// NyxOS offers no file or terminal methods, so the agent uses its own tools.

/// Answer a permission request with one of the options that the agent offered.
pub(super) fn decision(params: &Value, ok: bool) -> Value {
    let kinds = if ok {
        ["allow_once", "allow_always"]
    } else {
        ["reject_once", "reject_always"]
    };
    match kinds.iter().find_map(|kind| option(params, kind)) {
        Some(choice) => {
            json!({"outcome":{"outcome":"selected","optionId":choice["optionId"]}})
        }
        None => json!({"outcome":{"outcome":"cancelled"}}),
    }
}
fn option<'a>(params: &'a Value, kind: &str) -> Option<&'a Value> {
    params["options"]
        .as_array()?
        .iter()
        .find(|o| o["kind"] == kind)
}

fn answer(m: &Value) -> Result<Value> {
    let error = &m["error"];
    if error.is_null() {
        return Ok(m["result"].clone());
    }
    crate::access::check(error)?;
    if error["code"] == -32000 {
        return Err(AccessIssue::Login.into());
    }
    bail!(
        "{}",
        truncate(
            &redact(
                error["message"]
                    .as_str()
                    .unwrap_or(t!("The agent reported an error", "Agent báo lỗi"))
            ),
            4096
        )
    )
}

/// The current value and the other values of a session setting.
fn values(setup: &Value, category: &str) -> Option<(String, String, Vec<String>)> {
    let option = setup["configOptions"]
        .as_array()?
        .iter()
        .find(|o| o["category"] == category || o["id"] == category)?;
    let list = option["options"]
        .as_array()?
        .iter()
        .flat_map(|o| match o["options"].as_array() {
            Some(group) => group.iter().collect(),
            None => vec![o],
        })
        .filter_map(|o| o["value"].as_str().map(String::from))
        .collect();
    Some((
        as_text(&option["id"]),
        as_text(&option["currentValue"]),
        list,
    ))
}
// Agents that have not moved to `configOptions` still send these two lists.
fn legacy(setup: &Value, category: &str) -> (String, Vec<String>) {
    let (current, list, key) = if category == "model" {
        let s = &setup["models"];
        (&s["currentModelId"], &s["availableModels"], "modelId")
    } else {
        let s = &setup["modes"];
        (&s["currentModeId"], &s["availableModes"], "id")
    };
    let list = list.as_array().into_iter().flatten();
    (
        as_text(current),
        list.filter_map(|o| o[key].as_str().map(String::from))
            .collect(),
    )
}

fn exit_code(tool: &Value) -> Option<i64> {
    let out = &tool["rawOutput"];
    [
        &out["exitCode"],
        &out["exit_code"],
        &out["exit"],
        &out["metadata"]["exit"],
        &tool["_meta"]["terminal_exit"]["exit_code"],
    ]
    .into_iter()
    .find_map(Value::as_i64)
}
fn command(tool: &Value) -> Option<String> {
    let input = &tool["rawInput"];
    match &input["command"] {
        Value::String(s) => Some(s.clone()),
        Value::Array(argv) => Some(shell_words::join(argv.iter().filter_map(Value::as_str))),
        _ => None,
    }
}
fn output(tool: &Value) -> String {
    let parts: Vec<_> = tool["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["content"]["text"].as_str())
        .collect();
    if !parts.is_empty() {
        return parts.join("\n");
    }
    let raw = &tool["rawOutput"];
    raw.as_str()
        .or(raw["output"].as_str())
        .or(raw["stdout"].as_str())
        .unwrap_or_default()
        .into()
}
fn show(tool: &Value) -> (&'static str, String) {
    let exit = exit_code(tool);
    let state = match tool["status"].as_str() {
        Some("failed") => "error",
        Some("completed") if exit.is_some_and(|n| n != 0) => "error",
        Some("completed") => "tool",
        _ => "running",
    };
    let path = tool["locations"][0]["path"].as_str();
    let mut text = match (tool["kind"].as_str(), command(tool), path) {
        (_, Some(command), _) => format!("$ {command}\n{}", output(tool)),
        (Some("read"), _, Some(path)) => format!("Read {path}"),
        (Some("edit"), _, _) => {
            let edits: Vec<_> = tool["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| c["type"] == "diff")
                .map(|c| {
                    format!(
                        "Edit {}\n- {}\n+ {}",
                        as_text(&c["path"]),
                        as_text(&c["oldText"]).replace('\n', "\n- "),
                        as_text(&c["newText"]).replace('\n', "\n+ ")
                    )
                })
                .collect();
            if edits.is_empty() {
                format!("Edit {}", path.unwrap_or_default())
            } else {
                edits.join("\n")
            }
        }
        _ => as_text(&tool["title"]),
    };
    if state == "error" && command(tool).is_none() {
        text = format!("{text}\n{}", output(tool));
    }
    if let Some(code) = exit {
        text = format!("{}\nexit {code}", text.trim_end());
    }
    (state, truncate(&redact(text.trim_end()), 16000))
}
/// A tool update carries only the fields that changed.
fn merge(tool: &mut Value, update: &Value) {
    if !tool.is_object() {
        *tool = json!({});
    }
    for (key, value) in update.as_object().into_iter().flatten() {
        if !value.is_null() {
            tool[key] = value.clone();
        }
    }
}

struct Agent {
    child: Process,
    id: u64,
}
impl Runtime {
    /// `None` means that the user stopped the turn. Updates that arrive before the
    /// result are the replayed history of a loaded session.
    fn ask(&mut self, agent: &mut Agent, method: &str, params: Value) -> Result<Option<Value>> {
        agent.id += 1;
        agent.child.send(&call(agent.id, method, params))?;
        let start = Instant::now();
        loop {
            if self.cancelled(&mut agent.child)? {
                return Ok(None);
            }
            ensure!(
                start.elapsed() < Duration::from_secs(90),
                t!(
                    "The agent took too long to start",
                    "Agent khởi động quá thời gian"
                )
            );
            let Some(m) = agent.child.read(30)? else {
                continue;
            };
            if m["method"].is_null() && m["id"] == agent.id {
                return answer(&m).map(Some);
            }
            unsupported(&mut agent.child, &m)?;
        }
    }
    /// Returns false when the agent does not offer the value.
    fn choose(
        &mut self,
        agent: &mut Agent,
        thread: &str,
        setup: &Value,
        category: &str,
        wanted: &[&str],
    ) -> Result<Option<bool>> {
        let pick = |list: &[String]| {
            wanted.iter().find_map(|w| {
                // Copilot names its modes with a URL that ends in `#plan`.
                list.iter()
                    .find(|v| v == w || v.rsplit_once('#').is_some_and(|(_, end)| end == *w))
                    .cloned()
            })
        };
        let (method, params) = if let Some((id, current, list)) = values(setup, category) {
            match pick(&list) {
                None => return Ok(Some(false)),
                Some(v) if v == current => return Ok(Some(true)),
                Some(v) => (
                    "session/set_config_option",
                    json!({"sessionId":thread,"configId":id,"value":v}),
                ),
            }
        } else {
            let (current, list) = legacy(setup, category);
            match pick(&list) {
                None => return Ok(Some(false)),
                Some(v) if v == current => return Ok(Some(true)),
                Some(v) if category == "model" => {
                    ("session/set_model", json!({"sessionId":thread,"modelId":v}))
                }
                Some(v) => ("session/set_mode", json!({"sessionId":thread,"modeId":v})),
            }
        };
        Ok(self.ask(agent, method, params)?.map(|_| true))
    }
    fn info(&self, text: String) {
        self.emit(Event::Item(String::new(), "info".into(), text));
    }

    pub(super) fn acp(
        &mut self,
        job: &Job,
        args: &[String],
        text: &str,
        images: &[PathBuf],
    ) -> Result<Status> {
        let c = job.connector.as_ref().context("connector")?;
        // Settings are applied when the process starts. A change needs a new one.
        let setup = format!(
            "{}|{args:?}|{}|{}|{}|{}",
            c.executable.display(),
            job.cwd.display(),
            job.role.model,
            job.role.effort,
            job.role.read_only
        );
        let mut fresh = false;
        let kept = self.app.take().and_then(|(mut child, thread, with)| {
            let model = with.strip_prefix(&setup)?.strip_prefix('\n')?.to_owned();
            (images.is_empty() && job.thread.as_ref() == Some(&thread) && !child.exited())
                .then_some((child, thread, model))
        });
        let (mut agent, thread, model) = match kept {
            Some((child, thread, model)) => (Agent { child, id: 100 }, thread, model),
            _ => {
                let child = Process::new(&c.executable, args, &job.cwd)?;
                let mut agent = Agent { child, id: 0 };
                let hello = json!({"protocolVersion":1,
                    "clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false},
                    "clientInfo":{"name":"nyxos","title":"NyxOS","version":env!("CARGO_PKG_VERSION")}});
                let Some(hello) = self.ask(&mut agent, "initialize", hello)? else {
                    return Ok(Status::Stopped);
                };
                ensure!(
                    hello["protocolVersion"] == 1,
                    t!(
                        "This agent uses another version of the Agent Client Protocol. Update the agent or NyxOS.",
                        "Agent dùng phiên bản Agent Client Protocol khác. Hãy cập nhật agent hoặc NyxOS."
                    )
                );
                let can = &hello["agentCapabilities"];
                ensure!(
                    images.is_empty() || can["promptCapabilities"]["image"] == true,
                    t!(
                        "This agent does not accept images",
                        "Agent này không nhận ảnh"
                    )
                );
                let mut params = json!({"cwd":job.cwd,"mcpServers":[]});
                let restore = if can["sessionCapabilities"]["resume"].is_object() {
                    Some("session/resume")
                } else if can["loadSession"] == true {
                    Some("session/load")
                } else {
                    None
                };
                let method = match (&job.thread, restore) {
                    (Some(id), Some(method)) => {
                        params["sessionId"] = json!(id);
                        method
                    }
                    (old, _) => {
                        if old.is_some() {
                            self.info(
                                t!("This agent cannot reopen an earlier conversation. It starts again without the previous messages.", "Agent này không mở lại được hội thoại cũ. Agent bắt đầu lại và không có các tin nhắn trước.").into(),
                            );
                        }
                        fresh = true;
                        "session/new"
                    }
                };
                let Some(session) = self.ask(&mut agent, method, params)? else {
                    return Ok(Status::Stopped);
                };
                let thread = match &job.thread {
                    Some(id) if !fresh => id.clone(),
                    _ => as_text(&session["sessionId"]),
                };
                ensure!(
                    !thread.is_empty() && thread.len() <= 256,
                    t!(
                        "The agent did not return a session",
                        "Agent không trả về phiên"
                    )
                );
                let (mut model, mut models) = values(&session, "model")
                    .map_or_else(|| legacy(&session, "model"), |(_, now, list)| (now, list));
                if !model.is_empty() {
                    // The agent's own default comes first, so new sessions start with it.
                    models.retain(|m| *m != model);
                    models.insert(0, model.clone());
                }
                if !models.is_empty() {
                    self.emit(Event::Models(models));
                }
                if !job.role.model.is_empty() {
                    match self.choose(&mut agent, &thread, &session, "model", &[&job.role.model])? {
                        None => return Ok(Status::Stopped),
                        Some(true) => model = job.role.model.clone(),
                        Some(false) => bail!(tf!(
                            "The agent does not offer the model {}. Choose another one or leave it empty.",
                            "Agent không có model {}. Hãy chọn model khác hoặc để trống.",
                            job.role.model
                        )),
                    }
                }
                if !job.role.effort.is_empty() {
                    match self.choose(
                        &mut agent,
                        &thread,
                        &session,
                        "thought_level",
                        &[&job.role.effort],
                    )? {
                        None => return Ok(Status::Stopped),
                        Some(true) => {}
                        Some(false) => self.info(tf!(
                            "The agent has no reasoning level {}. It uses its own setting.",
                            "Agent không có mức suy luận {}. Agent dùng thiết lập riêng.",
                            job.role.effort
                        )),
                    }
                }
                if job.role.read_only {
                    match self.choose(
                        &mut agent,
                        &thread,
                        &session,
                        "mode",
                        &["plan", "read-only", "readonly", "read_only", "ask"],
                    )? {
                        None => return Ok(Status::Stopped),
                        Some(true) => {}
                        Some(false) => self.info(
                            t!("This agent has no read-only mode. NyxOS rejects its requests to change files or run commands, but cannot block actions the agent does not ask about.", "Agent này không có chế độ chỉ đọc. NyxOS từ chối các yêu cầu sửa tệp hoặc chạy lệnh, nhưng không chặn được thao tác mà agent không hỏi.").into(),
                        ),
                    }
                }
                (agent, thread, model)
            }
        };
        self.emit(Event::Ready {
            thread: thread.clone(),
            model: model.clone(),
            mode: format!("acp/{}", c.id.as_str()),
        });
        self.emit(Event::Process(agent.child.pid()));

        let mut prompt = vec![];
        for file in images {
            let data = std::fs::read(file)?;
            let mime = image::guess_format(&data)?.to_mime_type();
            prompt.push(json!({"type":"image","mimeType":mime,"data":STANDARD.encode(data)}));
        }
        let instructions = job.instructions();
        prompt.push(
            json!({"type":"text","text":if fresh && !instructions.is_empty() {
                format!("{instructions}\n\n{text}")
            } else {
                text.into()
            }}),
        );
        agent.id += 1;
        agent.child.send(&call(
            agent.id,
            "session/prompt",
            json!({"sessionId":thread,"prompt":prompt}),
        ))?;

        let mut tools: HashMap<String, Value> = HashMap::new();
        let mut work = WorkTracker::default();
        let (mut said, mut said_id, mut last) = (String::new(), Value::Null, None);
        let (mut parts, mut size) = (0, 0);
        let mut streamed: Option<Instant> = None;
        loop {
            if self.cancelled(&mut agent.child)? {
                // Let the agent save the conversation before its process ends.
                let _ = agent.child.send(
                    &json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":thread}}),
                );
                let stop = Instant::now();
                while stop.elapsed() < Duration::from_millis(1500) {
                    match agent.child.read(50) {
                        Ok(Some(m)) if m["method"].is_null() && m["id"] == agent.id => break,
                        Err(_) => break,
                        _ => {}
                    }
                }
                return Ok(Status::Stopped);
            }
            let Some(m) = agent.child.read(40)? else {
                continue;
            };
            let p = &m["params"];
            let update = &p["update"];
            match m["method"].as_str() {
                None if m["id"] == agent.id => {
                    let reason = as_text(&answer(&m)?["stopReason"]);
                    if !said.trim().is_empty() {
                        last = Some(("stream".to_owned(), said));
                    }
                    // Without a closing message, the last thing it said is the answer.
                    if let Some((id, text)) = last {
                        self.emit(Event::Item(id, "assistant".into(), redact(&text)));
                    } else if reason == "end_turn" {
                        bail!(t!("The agent returned nothing", "Agent trả về rỗng"));
                    }
                    match reason.as_str() {
                        "end_turn" => {}
                        "cancelled" => return Ok(Status::Stopped),
                        _ => bail!(tf!(
                            "The agent stopped early: {}",
                            "Agent dừng sớm: {}",
                            redact(&reason)
                        )),
                    }
                    self.app = Some((agent.child, thread, format!("{setup}\n{model}")));
                    return Ok(Status::Done);
                }
                Some("session/request_permission") => {
                    let mut tool = tools
                        .get(&as_text(&p["toolCall"]["toolCallId"]))
                        .cloned()
                        .unwrap_or_default();
                    merge(&mut tool, &p["toolCall"]);
                    let mut request = Request {
                        id: m["id"].clone(),
                        method: "session/request_permission".into(),
                        params: p.clone(),
                        detail: String::new(),
                    };
                    let reads = matches!(tool["kind"].as_str(), Some("read" | "search" | "think"));
                    if job.role.read_only && !reads {
                        let no = request.response(false, "");
                        agent.child.send(&reply(request.id, no))?;
                        continue;
                    }
                    let mut facts = json!({});
                    for key in ["title", "rawInput", "locations", "content"] {
                        if !tool[key].is_null() {
                            facts[key] = tool[key].clone();
                        }
                    }
                    request.detail =
                        request_detail(tool["kind"].as_str().unwrap_or("other"), &facts, None);
                    if option(p, "allow_once").is_none()
                        && let Some(always) = option(p, "allow_always")
                    {
                        request.detail.push_str(&tf!(
                            "\n\nThis agent cannot allow it once. Allowing means: {}",
                            "\n\nAgent này không có lựa chọn cho phép một lần. Cho phép nghĩa là: {}",
                            redact(&as_text(&always["name"]))
                        ));
                    }
                    self.emit(Event::Request(request));
                }
                Some("session/update") if p["sessionId"] == thread => {
                    match update["sessionUpdate"].as_str() {
                        Some("agent_message_chunk") => {
                            let Some(chunk) = update["content"]["text"].as_str() else {
                                continue;
                            };
                            let id = &update["messageId"];
                            if *id != said_id && !said.trim().is_empty() {
                                self.said(&mut said, &mut parts, &mut last);
                            }
                            said_id = id.clone();
                            said.push_str(chunk);
                            size += chunk.len();
                            ensure!(
                                size <= 8 * 1024 * 1024,
                                t!("The agent returned over 8 MiB", "Agent trả quá 8 MiB")
                            );
                            if streamed.is_none_or(|t| t.elapsed() >= Duration::from_millis(70)) {
                                self.emit(Event::Live("stream".into(), redact(&said)));
                                streamed = Some(Instant::now());
                            }
                        }
                        Some("tool_call" | "tool_call_update") => {
                            self.said(&mut said, &mut parts, &mut last);
                            let id = as_text(&update["toolCallId"]);
                            let tool = tools.entry(id.clone()).or_default();
                            merge(tool, update);
                            let (state, text) = show(tool);
                            let now = match (state, tool["kind"].as_str(), command(tool)) {
                                ("running", _, Some(c)) => command_work(&c),
                                ("running", Some("edit" | "delete" | "move"), _) => Work::Editing,
                                ("running", Some("think"), _) => Work::Thinking,
                                _ => Work::General,
                            };
                            if let Some(now) = work.update(&id, now) {
                                self.emit(Event::Work(now));
                            }
                            // ACP has no standard exit code. "completed" alone does not
                            // prove that a test passed, so it is not recorded as a check.
                            if state != "running"
                                && let Some(command) = command(tool)
                                && let Some(code) =
                                    exit_code(tool).or((state == "error").then_some(1))
                            {
                                self.emit(Event::Check(redact(&command), code == 0));
                            }
                            self.emit(Event::Item(id, state.into(), text));
                        }
                        Some("usage_update") => {
                            if let (Some(used), Some(cap)) = (
                                update["used"].as_f64(),
                                update["size"].as_f64().filter(|n| *n > 0.),
                            ) {
                                self.emit(Event::ContextPercent(used / cap * 100.));
                            }
                            let cost = &update["cost"];
                            if cost["currency"] == "USD"
                                && let Some(cost) =
                                    crate::metrics::Cost::parse(&cost["amount"], false)
                            {
                                self.emit(Event::Cost(cost, true));
                            }
                        }
                        _ => {}
                    }
                }
                _ => unsupported(&mut agent.child, &m)?,
            }
        }
    }
    fn said(&self, text: &mut String, parts: &mut usize, last: &mut Option<(String, String)>) {
        if text.trim().is_empty() {
            return;
        }
        let id = format!("said-{parts}");
        *parts += 1;
        // The live text uses the ID "stream". Clear it before the next message.
        self.emit(Event::Live("stream".into(), String::new()));
        self.emit(Event::Item(id.clone(), "commentary".into(), redact(text)));
        *last = Some((id, std::mem::take(text)));
    }
}
fn unsupported(child: &mut Process, m: &Value) -> Result<()> {
    if m["method"].is_null() || m["id"].is_null() {
        return Ok(());
    }
    child.send(&json!({"jsonrpc":"2.0","id":m["id"],"error":{"code":-32601,"message":"Method not supported"}}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approving_once_never_picks_a_wider_option_first() {
        let p = json!({"options":[
            {"optionId":"a","kind":"allow_always"},{"optionId":"b","kind":"allow_once"},
            {"optionId":"c","kind":"reject_once"}]});
        assert_eq!(decision(&p, true)["outcome"]["optionId"], "b");
        assert_eq!(decision(&p, false)["outcome"]["optionId"], "c");
        assert_eq!(
            decision(&json!({}), true)["outcome"]["outcome"],
            "cancelled"
        );
    }
}
