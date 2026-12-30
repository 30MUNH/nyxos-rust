use super::*;

impl Runtime {
    pub(super) fn agent_step(&self, remote: &str, id: &str, kind: &str, text: &str) {
        self.emit(Event::Agent(
            remote.into(),
            Activity::Step {
                id: id.into(),
                kind: kind.into(),
                text: truncate(&redact(text), 16000),
            },
        ));
    }
}

// Only observe threads explicitly attached to this turn. Child events must not
// update the parent answer, approvals, token usage or turn completion.
#[derive(Default)]
pub(super) struct Progress {
    children: HashMap<String, Child>,
    streams: HashMap<(String, String), Output>,
    next_request: u64,
}

struct Child {
    next_read: Option<Instant>,
    pending: Option<String>,
    completed: Vec<String>,
    finished: bool,
}

#[derive(Default)]
struct Output {
    title: String,
    buffer: String,
    sent: Option<Instant>,
}

impl Progress {
    fn start(&mut self, rt: &Runtime, remote: &str, name: &str, task: &str) {
        if remote.is_empty() {
            return;
        }
        let child = self.children.entry(remote.into()).or_insert_with(|| Child {
            next_read: Some(Instant::now() + Duration::from_millis(400)),
            pending: None,
            completed: vec![],
            finished: false,
        });
        if child.finished {
            child.finished = false;
            child.next_read = Some(Instant::now());
        }
        rt.emit(Event::Agent(
            remote.into(),
            Activity::Start {
                name: name.into(),
                task: truncate(task, 1024),
            },
        ));
    }

    fn end(&mut self, rt: &Runtime, remote: &str, status: Status, message: &str) {
        if let Some(child) = self.children.get_mut(remote) {
            if child.finished && message.is_empty() {
                return;
            }
            child.finished = true;
            child.next_read = None;
            rt.emit(Event::Agent(
                remote.into(),
                Activity::End(status, truncate(&redact(message), 8192)),
            ));
        }
    }

    pub(super) fn root_item(&mut self, rt: &Runtime, item: &Value) {
        match item["type"].as_str() {
            Some("subAgentActivity") => {
                let id = as_text(&item["agentThreadId"]);
                match item["kind"].as_str() {
                    Some("started" | "interacted") => {
                        self.start(
                            rt,
                            &id,
                            as_text(&item["agentPath"]).trim_start_matches('/'),
                            "",
                        );
                    }
                    Some("completed") => self.end(rt, &id, Status::Done, ""),
                    Some("interrupted") => self.end(rt, &id, Status::Stopped, ""),
                    _ => {}
                }
            }
            Some("collabAgentToolCall" | "collab_tool_call") => {
                let receivers = item["receiverThreadIds"]
                    .as_array()
                    .or_else(|| item["receiver_thread_ids"].as_array());
                let Some(receivers) = receivers else { return };
                let states = item.get("agentsStates").unwrap_or(&item["agents_states"]);
                for id in receivers.iter().filter_map(Value::as_str) {
                    let state = &states[id];
                    let message = state["message"].as_str().unwrap_or_default();
                    let spawn = matches!(
                        item["tool"].as_str(),
                        Some(
                            "spawnAgent"
                                | "spawn_agent"
                                | "resumeAgent"
                                | "followupTask"
                                | "sendInput"
                        )
                    );
                    if spawn && item["status"] != "failed" {
                        self.start(rt, id, "", item["prompt"].as_str().unwrap_or_default());
                    }
                    match state["status"].as_str() {
                        Some("completed") => self.end(rt, id, Status::Done, message),
                        Some("errored" | "notFound") => self.end(rt, id, Status::Failed, message),
                        Some("interrupted" | "shutdown") => {
                            self.end(rt, id, Status::Stopped, message)
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    // Some app-server versions only notify the parent about lifecycle events.
    // Read a small page locally until the child starts streaming its own items.
    pub(super) fn poll(&mut self, rt: &Runtime, process: &mut Process) {
        for (id, child) in &mut self.children {
            if child.pending.is_some() || child.next_read.is_none_or(|at| at > Instant::now()) {
                continue;
            }
            self.next_request += 1;
            let request = format!("nyx-log-{}-{}", rt.turn, self.next_request);
            let read = json!({"id":request,"jsonrpc":"2.0","method":"thread/items/list",
                "params":{"threadId":id,"limit":12,"sortDirection":"desc"}});
            child.next_read = None;
            if process.send(&read).is_ok() {
                child.pending = Some(request);
            }
        }
    }

    pub(super) fn page(&mut self, rt: &Runtime, row: &Value) {
        let Some(request) = row["id"].as_str() else {
            return;
        };
        let Some((remote, child)) = self
            .children
            .iter_mut()
            .find(|(_, c)| c.pending.as_deref() == Some(request))
        else {
            return;
        };
        child.pending = None;
        if child.finished {
            return;
        }
        let Some(items) = row["result"]["data"].as_array() else {
            return;
        };
        child.next_read = Some(Instant::now() + Duration::from_secs(2));
        let mut completed = Vec::new();
        for entry in items.iter().rev() {
            let item = &entry["item"];
            let done = item["status"] != "inProgress" && item["status"] != "in_progress";
            let Some(id) = item["id"].as_str() else {
                continue;
            };
            if done {
                completed.push(id.to_owned());
                if child.completed.iter().any(|old| old == id) {
                    continue;
                }
            }
            if let Some((kind, text)) = describe(item, done) {
                rt.emit(Event::Agent(
                    remote.clone(),
                    Activity::Step {
                        id: id.into(),
                        kind: kind.into(),
                        text,
                    },
                ));
            }
        }
        child.completed = completed;
    }

    pub(super) fn notification(
        &mut self,
        rt: &Runtime,
        thread: &str,
        delegated: bool,
        method: &str,
        p: &mut Value,
    ) {
        if method == "thread/started" && p["thread"]["parentThreadId"] == thread {
            let child = &p["thread"];
            let name = child["agentNickname"]
                .as_str()
                .or(child["agentRole"].as_str())
                .unwrap_or_default();
            self.start(rt, &as_text(&child["id"]), name, "");
            return;
        }
        let remote_id = p["threadId"]
            .as_str()
            .filter(|id| *id != thread)
            .unwrap_or_default()
            .to_owned();
        let remote = remote_id.as_str();
        if !remote.is_empty() {
            let Some(child) = self.children.get_mut(remote) else {
                return;
            };
            if method == "turn/completed" {
                let turn = &p["turn"];
                let status = match turn["status"].as_str() {
                    Some("completed") => Status::Done,
                    Some("failed") => Status::Failed,
                    _ => Status::Stopped,
                };
                let message = crate::access::issue(&turn["error"]).map_or_else(
                    || as_text(&turn["error"]["message"]),
                    |issue| issue.message(Provider::Codex, ""),
                );
                self.end(rt, remote, status, &message);
                return;
            }
            if matches!(
                method,
                "item/started" | "item/completed" | "item/commandExecution/outputDelta"
            ) {
                child.next_read = None;
                child.pending = None;
            }
        } else if matches!(method, "item/started" | "item/completed") {
            self.root_item(rt, &p["item"]);
        }
        if remote.is_empty()
            && !delegated
            && !matches!(
                method,
                "item/started"
                    | "item/completed"
                    | "item/commandExecution/outputDelta"
                    | "item/fileChange/outputDelta"
            )
        {
            return;
        }
        match method {
            "item/started" | "item/completed" => {
                let Some(item) = p.get_mut("item") else {
                    return;
                };
                let id = as_text(&item["id"]);
                let done = method == "item/completed";
                let key = (remote.to_owned(), id.clone());
                if done {
                    if let Some(output) = self.streams.remove(&key)
                        && item["type"] == "commandExecution"
                        && item["aggregatedOutput"].as_str().is_none_or(str::is_empty)
                        && !output.buffer.is_empty()
                    {
                        item["aggregatedOutput"] = Value::String(output.buffer);
                    }
                } else if item["type"] == "commandExecution" {
                    self.streams.entry(key).or_default().title =
                        format!("$ {}\n", as_text(&item["command"]));
                }
                if !done && item["type"] == "fileChange" {
                    self.streams
                        .entry((remote.into(), id.clone()))
                        .or_default()
                        .title = t!("File changes\n", "Thay đổi tệp\n").into();
                }
                if !remote.is_empty()
                    && let Some((kind, text)) = describe(item, done)
                {
                    rt.agent_step(remote, &id, kind, &text);
                }
            }
            "item/commandExecution/outputDelta"
            | "item/fileChange/outputDelta"
            | "item/agentMessage/delta" => {
                let message = method == "item/agentMessage/delta";
                if message && remote.is_empty() {
                    return;
                }
                let id = as_text(&p["itemId"]);
                let output = self.streams.entry((remote.into(), id.clone())).or_default();
                output
                    .buffer
                    .push_str(p["delta"].as_str().unwrap_or_default());
                if output.buffer.len() > 16384 {
                    let start = output.buffer.ceil_char_boundary(output.buffer.len() - 8192);
                    output.buffer.drain(..start);
                }
                if output
                    .sent
                    .is_none_or(|at| at.elapsed() >= Duration::from_millis(80))
                {
                    let kind = if message { "commentary" } else { "running" };
                    let text = redact(&output.buffer);
                    let tail = text.ceil_char_boundary(text.len().saturating_sub(7000));
                    let detail = format!("{}{}", output.title, &text[tail..]);
                    if remote.is_empty() {
                        rt.emit(Event::Item(
                            id,
                            kind.into(),
                            truncate(&redact(&detail), 16000),
                        ));
                    } else {
                        rt.agent_step(remote, &id, kind, &detail);
                    }
                    output.sent = Some(Instant::now());
                }
            }
            "item/mcpToolCall/progress" => {
                let id = format!("progress:{}", as_text(&p["itemId"]));
                rt.agent_step(remote, &id, "info", &as_text(&p["message"]));
            }
            "turn/plan/updated" => {
                if let Some(steps) = p["plan"].as_array() {
                    let plan = steps
                        .iter()
                        .map(|s| {
                            let mark = match s["status"].as_str() {
                                Some("completed") => "[x]",
                                Some("inProgress") => "[>]",
                                _ => "[ ]",
                            };
                            format!("{mark} {}", as_text(&s["step"]))
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    rt.agent_step(remote, "nyx:plan", "plan", &plan);
                }
            }
            _ => {}
        }
    }
}
