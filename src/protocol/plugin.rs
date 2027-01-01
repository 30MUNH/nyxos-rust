use super::*;

// One request per process. Session continuity belongs to the adapter.
impl Runtime {
    pub(super) fn plugin(
        &mut self,
        job: &Job,
        counter: &mut Counter,
        text: &str,
        images: &[PathBuf],
    ) -> Result<Status> {
        let c = job
            .connector
            .as_ref()
            .context(t!("The adapter is turned off", "Adapter đang tắt"))?;
        ensure!(
            c.enabled && c.executable.is_absolute() && Provider::Plugin(c.id) == job.role.engine,
            t!("The AI connection is wrong", "Sai kết nối AI")
        );
        ensure!(
            job.role.read_only || c.writes,
            t!("The adapter is read-only", "Adapter chỉ đọc")
        );
        ensure!(
            job.fork.is_none() && job.snapshot.is_none(),
            t!(
                "This adapter does not support importing history",
                "Adapter chưa hỗ trợ nhập lịch sử"
            )
        );
        if let Some(args) = &c.acp {
            return self.acp(job, args, text, images);
        }
        let mut child = Process::new(&c.executable, &[], &job.cwd)?;
        self.emit(Event::Process(child.pid()));
        let request = json!({"version":1,"type":"turn","provider":c.id,"thread":job.thread,
            "model":job.role.model,"effort":job.role.effort,"permission":job.sandbox(),
            "instructions":job.role.instructions,"prompt":text,"images":images});
        child.prompt_async(format!("{request}\n"))?;
        let mut ready = false;
        let mut answer = String::new();
        let mut events = 0;
        let mut streamed = Instant::now();
        let mut size = 0;
        loop {
            ensure!(
                ready || self.start.elapsed() < Duration::from_secs(90),
                t!(
                    "Confirming the connection took too long",
                    "Quá thời gian xác nhận kết nối"
                )
            );
            if self.cancelled(&mut child)? {
                return Ok(Status::Stopped);
            }
            let Some(row) = child.read(50)? else { continue };
            events += 1;
            size += row["text"].as_str().map_or(0, str::len);
            ensure!(
                size <= 8 * 1024 * 1024,
                t!("The adapter returned over 8 MiB", "Adapter trả quá 8 MiB")
            );
            ensure!(
                events <= 50000,
                t!(
                    "The adapter sent too many events",
                    "Adapter gửi quá nhiều sự kiện"
                )
            );
            let value = || {
                row["text"]
                    .as_str()
                    .context(t!("text is missing", "Thiếu text"))
            };
            if matches!(row["type"].as_str(), Some("done" | "error"))
                && let Some(cost) = crate::metrics::Cost::parse(&row["cost_usd"], false)
            {
                self.emit(Event::Cost(cost, false));
            }
            match row["type"].as_str() {
                Some("ready") if !ready => {
                    let thread = row["thread"]
                        .as_str()
                        .filter(|s| !s.is_empty() && s.len() <= 256)
                        .context(t!("thread is missing", "Thiếu thread"))?;
                    ensure!(
                        job.thread.as_deref().is_none_or(|old| old == thread),
                        t!(
                            "The thread is wrong for this session",
                            "Sai thread khi tiếp tục"
                        )
                    );
                    self.emit(Event::Ready {
                        thread: thread.into(),
                        model: as_text(&row["model"]),
                        mode: format!("plugin/{}", c.id.as_str()),
                    });
                    ready = true;
                }
                Some("delta") if ready => {
                    answer.push_str(value()?);
                    ensure!(
                        answer.len() <= 4_000_000,
                        t!("The answer is too large", "Câu trả lời quá lớn")
                    );
                    if events == 2 || streamed.elapsed() >= Duration::from_millis(70) {
                        self.emit(Event::Live("stream".into(), redact(&answer)));
                        streamed = Instant::now();
                    }
                }
                Some("check") if ready => {
                    let command = row["command"]
                        .as_str()
                        .context(t!("command is missing", "Thiếu command"))?;
                    let code = row["exit"]
                        .as_i64()
                        .context(t!("exit is missing", "Thiếu exit"))?;
                    self.emit(Event::Check(redact(command), code == 0));
                    self.emit(Event::Item(
                        String::new(),
                        if code == 0 { "tool" } else { "error" }.into(),
                        format!("$ {}\nexit {code}", redact(command)),
                    ));
                }
                Some("log") if ready => self.emit(Event::Item(
                    as_text(&row["id"]),
                    "tool".into(),
                    truncate(&redact(value()?), 16000),
                )),
                Some("diff") if ready => {
                    self.emit(Event::Diff(truncate(&redact(value()?), 2 * 1024 * 1024)))
                }
                Some("error") => {
                    counter.current = Usage::parse(&row["usage"]);
                    crate::access::check(&row)?;
                    self.limit(&row);
                    bail!(
                        "{} · {}",
                        c.id.as_str(),
                        redact(
                            row["message"]
                                .as_str()
                                .unwrap_or(t!("The adapter reported an error", "Adapter báo lỗi"))
                        )
                    )
                }
                Some("done") if ready => {
                    let output = row["text"].as_str().unwrap_or(&answer);
                    ensure!(
                        !output.trim().is_empty(),
                        t!("The adapter returned nothing", "Adapter trả về rỗng")
                    );
                    counter.current = Usage::parse(&row["usage"]);
                    child.check_exit()?;
                    self.emit(Event::Item(
                        "stream".into(),
                        "assistant".into(),
                        redact(output),
                    ));
                    return Ok(Status::Done);
                }
                _ => bail!(t!(
                    "An adapter event is not valid or out of order",
                    "Sự kiện adapter không hợp lệ hoặc sai thứ tự"
                )),
            }
        }
    }
}
