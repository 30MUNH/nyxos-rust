use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};

pub(super) fn response(id: &Value, data: Value) -> Value {
    json!({"type":"control_response","response":{"subtype":"success","request_id":id,"response":data}})
}

fn args(job: &Job) -> Result<Vec<String>> {
    let mut args: Vec<_> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-prompt-tool",
        "stdio",
        "--permission-mode",
        "default",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    if let Some(id) = &job.thread {
        args.extend(["--resume".into(), id.clone()]);
    } else if let Some(id) = job.fork.as_ref().and_then(|f| f.thread.clone()) {
        args.extend(["--resume".into(), id, "--fork-session".into()]);
    } else if let Some(source) = &job.snapshot {
        args.extend([
            "--resume".into(),
            source.id.clone(),
            "--fork-session".into(),
        ]);
    }
    if !job.role.model.is_empty() {
        args.extend(["--model".into(), job.role.model.clone()])
    }
    if !job.role.effort.is_empty() {
        args.extend(["--effort".into(), job.role.effort.clone()])
    }
    if !job.role.read_only && job.role.name == "gitops-engineer" {
        args.extend(["--tools".into(), "Bash,Read,Edit,Write,Grep,Glob".into()]);
    }
    if !job.role.read_only && job.role.name == "release-scribe" {
        args.extend(["--tools".into(), "Bash,Read,Grep,Glob,Write".into()]);
    }
    if job.role.read_only {
        args.extend([
            "--tools".into(),
            if job.role.name == "web-researcher" {
                "Read,Glob,Grep,WebFetch,WebSearch,Skill".into()
            } else {
                "Read,Glob,Grep,Skill".into()
            },
            "--strict-mcp-config".into(),
        ]);
    }
    if !job.role.read_only && !job.reserved_servers.is_empty() {
        args.push("--disallowedTools".into());
        args.extend(
            job.reserved_servers
                .iter()
                .map(|name| format!("mcp__{name}")),
        );
    }
    if job.leader() {
        args.extend([
            "--mcp-config".into(),
            json!({"mcpServers":{"nyx":{"type":"sdk","name":"nyx"}}}).to_string(),
        ]);
    }
    let instructions = job.instructions();
    if !instructions.is_empty() {
        args.extend(["--append-system-prompt".into(), instructions]);
    }
    Ok(args)
}

fn message(text: &str, images: &[PathBuf]) -> Result<Value> {
    let mut blocks = vec![];
    for file in images {
        let data = std::fs::read(file)?;
        let mime = match image::guess_format(&data)? {
            image::ImageFormat::Png => "image/png",
            image::ImageFormat::Jpeg => "image/jpeg",
            image::ImageFormat::WebP => "image/webp",
            _ => bail!(t!(
                "This image format is not supported",
                "Định dạng ảnh chưa hỗ trợ"
            )),
        };
        blocks.push(json!({"type":"image","source":{"type":"base64","media_type":mime,"data":STANDARD.encode(data)}}));
    }
    if !text.is_empty() {
        blocks.push(json!({"type":"text","text":text}))
    }
    Ok(json!({"type":"user","message":{"role":"user","content":blocks},"parent_tool_use_id":null}))
}

#[derive(Default)]
struct ChildTools {
    agents: std::collections::HashSet<String>,
    tools: HashMap<String, (String, String)>,
}

fn result_text(value: &Value) -> String {
    if let Some(parts) = value.as_array() {
        parts
            .iter()
            .filter(|part| part["type"] == "text")
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        as_text(value)
    }
}

fn operation(item: &Value) -> String {
    let input = &item["input"];
    let path = input["file_path"].as_str().unwrap_or("");
    let text = match item["name"].as_str().unwrap_or("Tool") {
        "Bash" => format!("$ {}", as_text(&input["command"])),
        "Read" => format!(
            "Read {path}:{}",
            input["offset"].as_u64().unwrap_or(1).max(1)
        ),
        "Edit" => format!(
            "Edit {path}\n- {}\n+ {}",
            as_text(&input["old_string"]).replace('\n', "\n- "),
            as_text(&input["new_string"]).replace('\n', "\n+ ")
        ),
        "Write" | "MultiEdit" => format!("Edit {path}"),
        "Grep" | "Glob" => format!("Search {}", as_text(&input["pattern"])),
        name => name.into(),
    };
    truncate(&redact(&text), 4096)
}

impl ChildTools {
    fn observe(&mut self, rt: &Runtime, row: &Value, delegated: bool) -> bool {
        let parent = row["parent_tool_use_id"].as_str().unwrap_or_default();
        let nested = !parent.is_empty();
        if nested && !self.agents.contains(parent) {
            return true;
        }
        let items = row["message"]["content"].as_array().into_iter().flatten();
        for item in items {
            match item["type"].as_str() {
                Some("text") if nested => {
                    rt.agent_step(parent, "", "commentary", &as_text(&item["text"]));
                }
                Some("tool_use") => {
                    let id = as_text(&item["id"]);
                    let tool = as_text(&item["name"]);
                    let input = &item["input"];
                    if !id.is_empty() && matches!(tool.as_str(), "Agent" | "Task") {
                        self.agents.insert(id.clone());
                        let name = input["name"]
                            .as_str()
                            .or(input["subagent_type"].as_str())
                            .unwrap_or("Agent");
                        let task = input["description"]
                            .as_str()
                            .or(input["prompt"].as_str())
                            .unwrap_or_default();
                        rt.emit(Event::Agent(
                            id,
                            Activity::Start {
                                name: name.into(),
                                task: truncate(task, 1024),
                            },
                        ));
                    } else if nested || delegated {
                        let title = match tool.as_str() {
                            "Bash" => format!("$ {}", as_text(&input["command"])),
                            "Read" | "Write" | "Edit" => {
                                format!("{tool} {}", as_text(&input["file_path"]))
                            }
                            "Grep" | "Glob" => format!("{tool} {}", as_text(&input["pattern"])),
                            _ => tool,
                        };
                        rt.agent_step(parent, &id, "running", &title);
                        self.tools.insert(id, (parent.into(), title));
                    }
                }
                Some("tool_result") => {
                    let id = as_text(&item["tool_use_id"]);
                    let failed = item["is_error"] == true;
                    if self.agents.remove(&id) {
                        let status = if failed { Status::Failed } else { Status::Done };
                        let result = result_text(&item["content"]);
                        rt.emit(Event::Agent(
                            id,
                            Activity::End(status, truncate(&redact(&result), 8192)),
                        ));
                    } else if let Some((remote, title)) = self.tools.remove(&id) {
                        let text = format!("{title}\n{}", result_text(&item["content"]));
                        rt.agent_step(&remote, &id, if failed { "error" } else { "tool" }, &text);
                    }
                }
                _ => {}
            }
        }
        nested
    }
}

impl Runtime {
    fn claude_request(&self, job: &Job, child: &mut Process, row: &Value) -> Result<()> {
        let id = &row["request_id"];
        let request = &row["request"];
        if request["subtype"] == "can_use_tool" {
            let name = as_text(&request["tool_name"]);
            let input = &request["input"];
            if name.starts_with("mcp__nyx__") && job.leader() {
                // Actual dispatch still goes through the same user decision as Codex.
                return child.send(&response(
                    id,
                    json!({"behavior":"allow","updatedInput":input}),
                ));
            }
            if job.role.read_only
                && !matches!(
                    name.as_str(),
                    "Read" | "Glob" | "Grep" | "WebSearch" | "WebFetch" | "Skill"
                )
            {
                return child.send(&response(
                    id,
                    json!({"behavior":"deny","message":t!("Read-only", "Chỉ đọc")}),
                ));
            }
            self.emit(Event::Request(Request {
                id: id.clone(),
                method: "claude/permission".into(),
                params: json!({"claudeRequest":id,"input":input}),
                detail: request_detail(&name, input, None),
            }));
            return Ok(());
        }
        if request["subtype"] == "mcp_message" && request["server_name"] == "nyx" && job.leader() {
            let msg = &request["message"];
            let params = &msg["params"];
            let result = match msg["method"].as_str() {
                Some("initialize") => {
                    json!({"protocolVersion":params["protocolVersion"],"serverInfo":{"name":"nyx","version":"1"},"capabilities":{"tools":{}}})
                }
                Some("tools/list") => json!({"tools":dynamic_tools(&job.team)}),
                Some("tools/call")
                    if matches!(
                        params["name"].as_str(),
                        Some("nyx_delegate" | "nyx_propose")
                    ) =>
                {
                    self.emit(Event::Request(Request{
                        id:msg["id"].clone(),method:"item/tool/call".into(),
                        params:json!({"claudeRequest":id,"tool":params["name"],"arguments":params["arguments"]}),
                        detail:request_detail("NyxOS",params,None)
                    }));
                    return Ok(());
                }
                Some("ping" | "notifications/initialized") => json!({}),
                _ => {
                    json!({"isError":true,"content":[{"type":"text","text":t!("Not supported", "Không hỗ trợ")}]})
                }
            };
            return child.send(&response(
                id,
                json!({"mcp_response":{"jsonrpc":"2.0","id":msg["id"],"result":result}}),
            ));
        }
        child.send(&json!({"type":"control_response","response":{"subtype":"error","request_id":id,"error":t!("Not supported", "Không hỗ trợ")}}))
    }

    pub(super) fn claude(
        &mut self,
        job: &Job,
        counter: &mut Counter,
        text: &str,
        images: &[PathBuf],
    ) -> Result<Status> {
        let exe = crate::process::claude();
        let mut child = Process::new(&exe, &args(job)?, &job.cwd)?;
        self.emit(Event::Process(child.pid()));
        if self.cancelled(&mut child)? {
            return Ok(Status::Stopped);
        }
        child.send(&json!({"type":"control_request","request_id":"nyx-init","request":{"subtype":"initialize","hooks":{}}}))?;
        child.send(&message(text, images)?)?;
        let mut ready = false;
        let mut live = String::new();
        let mut answer = false;
        let mut tools = ChildTools::default();
        let mut commands = HashMap::new();
        let mut details = HashMap::new();
        let mut jobs = WorkTracker::default();
        let mut thinking_block = None;
        let mut last = Instant::now();
        loop {
            if self.cancelled(&mut child)? {
                return Ok(Status::Stopped);
            }
            ensure!(
                ready || self.start.elapsed().as_secs() < 90,
                t!(
                    "Claude did not confirm the session after 90 seconds. Check your connection and run claude auth status.",
                    "Claude chưa xác nhận phiên sau 90 giây. Kiểm tra kết nối và chạy claude auth status."
                )
            );
            let Some(row) = child.read(40)? else { continue };
            if row["type"] != "result" {
                crate::access::claude(&row)?;
            }
            if row["parent_tool_use_id"].is_null() {
                if (row["type"] == "rate_limit_event" || row.get("usage_report").is_some())
                    && let Some(snapshot) = crate::meter::Snapshot::claude(&row)
                {
                    self.emit(Event::Meter(snapshot));
                }
                if let Some(p) = row["context_usage"]["percentage"].as_f64() {
                    self.emit(Event::ContextPercent(p));
                }
                let event = &row["event"];
                if event["type"] == "content_block_start"
                    && event["content_block"]["type"] == "thinking"
                {
                    thinking_block = event["index"].as_u64();
                    if thinking_block.is_some()
                        && let Some(state) = jobs.update("thinking", Work::Thinking)
                    {
                        self.emit(Event::Work(state));
                    }
                } else if event["type"] == "content_block_stop"
                    && thinking_block.is_some()
                    && thinking_block == event["index"].as_u64()
                {
                    thinking_block = None;
                    if let Some(state) = jobs.update("thinking", Work::General) {
                        self.emit(Event::Work(state));
                    }
                }
                for item in row["message"]["content"].as_array().into_iter().flatten() {
                    if item["type"] == "tool_use" {
                        let work = match item["name"].as_str() {
                            Some("Bash") => {
                                command_work(item["input"]["command"].as_str().unwrap_or_default())
                            }
                            Some("Write" | "Edit" | "MultiEdit" | "NotebookEdit") => Work::Editing,
                            _ => Work::General,
                        };
                        if let Some(id) = item["id"].as_str()
                            && let Some(state) = jobs.update(id, work)
                        {
                            self.emit(Event::Work(state));
                        }
                    } else if item["type"] == "tool_result"
                        && let Some(id) = item["tool_use_id"].as_str()
                        && let Some(state) = jobs.update(id, Work::General)
                    {
                        self.emit(Event::Work(state));
                    }
                    if item["type"] == "tool_use"
                        && !matches!(item["name"].as_str(), Some("Agent" | "Task"))
                        && let Some(id) = item["id"].as_str()
                    {
                        let detail = operation(item);
                        self.emit(Event::Item(id.into(), "running".into(), detail.clone()));
                        details.insert(id.to_owned(), detail);
                    }
                    if item["type"] == "tool_use"
                        && item["name"] == "Bash"
                        && let (Some(id), Some(command)) =
                            (item["id"].as_str(), item["input"]["command"].as_str())
                    {
                        commands.insert(id.to_string(), redact(command));
                    } else if item["type"] == "tool_result"
                        && let Some(id) = item["tool_use_id"].as_str()
                        && let Some(detail) = details.remove(id)
                    {
                        let ok = item["is_error"] != true;
                        if let Some(command) = commands.remove(id) {
                            self.emit(Event::Check(command, item["is_error"] == false));
                        }
                        self.emit(Event::Item(
                            id.into(),
                            if ok { "tool" } else { "error" }.into(),
                            format!(
                                "{detail}\n{}",
                                truncate(&redact(&result_text(&item["content"])), 4096)
                            ),
                        ));
                    }
                }
                if row["type"] == "assistant" && !row["error"].is_null() {
                    self.limit(&row);
                }
            }
            if matches!(
                row["type"].as_str(),
                Some("assistant" | "user" | "stream_event")
            ) && tools.observe(self, &row, job.delegated)
            {
                continue;
            }
            match row["type"].as_str() {
                Some("control_request") => self.claude_request(job, &mut child, &row)?,
                Some("control_response") if row["response"]["subtype"] == "error" => {
                    bail!("{}", as_text(&row["response"]["error"]))
                }
                Some("system") if row["subtype"] == "init" => {
                    let thread = as_text(&row["session_id"]);
                    ensure!(
                        !thread.is_empty()
                            && job
                                .fork
                                .as_ref()
                                .and_then(|f| f.thread.as_ref())
                                .is_none_or(|id| *id != thread)
                            && job.snapshot.as_ref().is_none_or(|s| s.id != thread)
                            && job.thread.as_ref().is_none_or(|id| *id == thread),
                        t!("The Claude session ID is wrong", "Sai ID phiên Claude")
                    );
                    self.emit(Event::Ready {
                        thread,
                        model: as_text(&row["model"]),
                        mode: "claude".into(),
                    });
                    ready = true;
                }
                Some("stream_event") if row["event"]["delta"]["type"] == "text_delta" => {
                    let first = live.is_empty();
                    live.push_str(&as_text(&row["event"]["delta"]["text"]));
                    if first || last.elapsed().as_millis() > 45 {
                        self.emit(Event::Live("stream".into(), redact(&live)));
                        last = Instant::now();
                    }
                }
                Some("assistant") => {
                    if let Some(items) = row["message"]["content"].as_array() {
                        for item in items {
                            if item["type"] == "text" {
                                self.emit(Event::Item(
                                    String::new(),
                                    "assistant".into(),
                                    redact(&as_text(&item["text"])),
                                ));
                                live.clear();
                                answer = true;
                            }
                        }
                    }
                }
                Some("result") => {
                    if let Some(cost) = crate::metrics::Cost::parse(&row["total_cost_usd"], true) {
                        self.emit(Event::Cost(cost, true));
                    }
                    let usage = &row["usage"];
                    if let Some(mut tokens) = Usage::parse(usage) {
                        tokens.cached = usage["cache_read_input_tokens"]
                            .as_u64()
                            .unwrap_or_default();
                        let created = usage["cache_creation_input_tokens"]
                            .as_u64()
                            .unwrap_or_default();
                        if let Some(input) = tokens
                            .input
                            .checked_add(created)
                            .and_then(|n| n.checked_add(tokens.cached))
                        {
                            tokens.input = input;
                            counter.current = Some(tokens);
                        }
                    }
                    crate::access::claude(&row)?;
                    if row["is_error"] == true || row["subtype"] != "success" {
                        self.limit(&row["error"]);
                        self.limit(&row);
                    }
                    let result = as_text(&row["result"]);
                    ensure!(
                        row["is_error"] != true && row["subtype"] == "success",
                        "Claude: {} {}",
                        result,
                        row["errors"]
                    );
                    ensure!(
                        ready,
                        t!(
                            "Claude did not confirm the session",
                            "Claude thiếu xác nhận phiên"
                        )
                    );
                    if !answer && !result.is_empty() {
                        self.emit(Event::Item(
                            String::new(),
                            "assistant".into(),
                            redact(&result),
                        ))
                    }
                    self.completed_claude = Some(child);
                    return Ok(Status::Done);
                }
                _ => {}
            }
        }
    }
}
