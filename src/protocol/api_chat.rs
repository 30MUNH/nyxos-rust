use super::*;

impl Runtime {
    pub(super) fn api_chat(
        &mut self,
        job: &Job,
        counter: &mut Counter,
        text: &str,
        images: &[PathBuf],
    ) -> Result<Status> {
        let chat = job.api.as_ref().context(t!(
            "The API is off or not configured",
            "API đang tắt hoặc chưa cấu hình"
        ))?;
        let provider = &chat.provider;
        ensure!(
            provider.enabled
                && job.role.engine == Provider::Api(provider.id)
                && job.role.read_only
                && job.files.is_empty()
                && images.is_empty()
                && job.snapshot.is_none()
                && job.fork.is_none(),
            t!(
                "APIs only support text chat",
                "API chỉ hỗ trợ hội thoại văn bản"
            )
        );
        let mut child = chat.send(&job.role.model, &job.role.instructions, text)?;
        self.emit(Event::Process(child.pid()));
        self.emit(Event::Ready {
            thread: format!("api-{}", self.id),
            model: job.role.model.clone(),
            mode: format!("api/{}", provider.id.as_str()),
        });
        let response = loop {
            if self.cancelled(&mut child)? {
                return Ok(Status::Stopped);
            }
            ensure!(
                self.start.elapsed() < Duration::from_secs(305),
                t!("The API response timed out", "Hết thời gian phản hồi API")
            );
            if let Some(response) = child.read(50)? {
                break response;
            }
        };
        child.check_exit()?;
        if self.limit(&response)
            || (!matches!(response["status"].as_u64(), Some(401 | 403))
                && self.limit(&response["body"]["error"]))
        {
            bail!(Limited);
        }
        let body = crate::api::response_body(&response)?;
        let price = if provider.is_openrouter() {
            &body["usage"]["cost"]
        } else {
            &body["usage"]["cost_usd"]
        };
        if let Some(cost) = crate::metrics::Cost::parse(price, false) {
            self.emit(Event::Cost(cost, false));
        }
        let usage = &body["usage"];
        counter.current = Usage::parse(&json!({
            "input_tokens":usage["prompt_tokens"],
            "output_tokens":usage["completion_tokens"],
            "cached_input_tokens":usage["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or_default()
        }));
        let choice = &body["choices"][0];
        ensure!(
            choice["message"]["tool_calls"].is_null()
                || choice["message"]["tool_calls"]
                    .as_array()
                    .is_some_and(Vec::is_empty),
            t!(
                "The API asked for tools outside chat mode",
                "API yêu cầu công cụ ngoài chế độ chat"
            )
        );
        ensure!(
            !matches!(
                choice["finish_reason"].as_str(),
                Some("length" | "content_filter" | "tool_calls")
            ),
            t!(
                "The API response is incomplete",
                "Phản hồi API chưa hoàn chỉnh"
            )
        );
        let answer = choice["message"]["content"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .context(t!(
                "The API did not return a text answer",
                "API thiếu câu trả lời văn bản"
            ))?;
        self.emit(Event::Item(
            "stream".into(),
            "assistant".into(),
            redact(answer),
        ));
        Ok(Status::Done)
    }
}
