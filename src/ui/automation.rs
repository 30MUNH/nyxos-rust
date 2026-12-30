use super::*;
use crate::concurrency::Concurrency;
use crate::flows::{Flow, Rule, Rules, Run, Step};

fn concurrency_controls(ui: &mut egui::Ui, mode: &mut Concurrency) -> bool {
    let previous = *mode;
    ui.horizontal_wrapped(|ui| {
        ui.label(t!("Run in parallel", "Chạy song song"));
        ui.selectable_value(mode, Concurrency::Auto, t!("Auto", "Tự động"))
            .on_hover_text(t!(
                "Adjusts to CPU and RAM, and keeps your machine responsive",
                "Điều chỉnh theo CPU và RAM, ưu tiên giữ máy phản hồi tốt"
            ));
        ui.selectable_value(
            mode,
            Concurrency::Performance,
            t!("Performance", "Hiệu suất"),
        )
        .on_hover_text(t!(
            "Favors speed, with less CPU and RAM kept free",
            "Ưu tiên tốc độ với mức dự phòng CPU và RAM thấp hơn"
        ));
        let custom = matches!(mode, Concurrency::Custom(_));
        if ui
            .selectable_label(custom, t!("Custom", "Tùy chỉnh"))
            .clicked()
            && !custom
        {
            *mode = Concurrency::Custom(Some(2));
        }
        if let Concurrency::Custom(limit) = mode {
            egui::ComboBox::from_id_salt("concurrency")
                .selected_text(limit.map_or_else(
                    || t!("Unlimited", "Không giới hạn").to_owned(),
                    |n| format!("{n} agent"),
                ))
                .show_ui(ui, |ui| {
                    for n in [2, 4, 8, 16] {
                        ui.selectable_value(limit, Some(n), format!("{n} agent"));
                    }
                    ui.selectable_value(limit, None, t!("Unlimited", "Không giới hạn"));
                });
        }
    });
    match mode {
        Concurrency::Auto => ui.small(t!(
            "Adjusts to the available CPU and RAM, and leaves resources for your desktop.",
            "Tự điều chỉnh theo CPU và RAM khả dụng, dành tài nguyên cho desktop."
        )),
        Concurrency::Performance => ui.small(t!(
            "Uses more CPU and RAM for independent steps.",
            "Tận dụng thêm CPU và RAM cho các bước độc lập."
        )),
        Concurrency::Custom(_) => ui.small(t!(
            "Applies your limit to the whole group, regardless of CPU and RAM load.",
            "Áp dụng giới hạn đã chọn cho cả nhóm, bỏ qua mức tải CPU và RAM."
        )),
    };
    previous != *mode
}

#[derive(Default)]
pub(super) struct Automation {
    flow: Flow,
    task: String,
    pub run: Option<Run>,
    rules: Rules,
    scheduled: Option<(Instant, Run)>,
    delay: u32,
    history: Vec<i64>,
}
impl Desktop {
    pub(super) fn tick_schedule(&mut self, ctx: &egui::Context) {
        let Some((deadline, _)) = &self.automation.scheduled else {
            return;
        };
        let wait = deadline.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait.min(std::time::Duration::from_secs(30)));
            return;
        }
        let (_, run) = self.automation.scheduled.take().unwrap();
        if self
            .automation
            .run
            .as_ref()
            .is_some_and(|r| !r.finished && !r.stopped)
        {
            self.note(t!(
                "The schedule was dropped because a workflow is running",
                "Đã bỏ lịch vì có quy trình đang chạy"
            ));
        } else if let Err(e) = run.preflight(&self.engine) {
            self.error(e)
        } else {
            self.automation.run = Some(run);
        }
    }
    pub(super) fn workflow_ui(&mut self, ui: &mut egui::Ui) {
        let mut open = None;
        let mut error = None;
        let a = &mut self.automation;
        let engine = &mut self.engine;
        let busy = a.run.as_ref().is_some_and(|r| !r.finished && !r.stopped);
        egui::ScrollArea::vertical().show(ui, |ui| {
            if concurrency_controls(ui, &mut engine.settings.concurrency) {
                engine.save_config();
                ui.ctx().request_repaint();
            }
            ui.separator();
            run_controls(
                ui,
                a,
                engine,
                &mut self.review,
                &mut self.desk,
                self.applying.is_none(),
                &mut open,
            )
            .unwrap_or_else(|e| error = Some(e));
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("templates")
                    .selected_text(t!("Choose template", "Chọn mẫu"))
                    .show_ui(ui, |ui| {
                        if ui.button(t!("Default change review", "Duyệt thay đổi mặc định")).clicked() {
                            a.flow = Flow::default();
                            a.rules.clear();
                        }
                        for flow in &engine.settings.flows {
                            if ui.button(&flow.name).clicked() {
                                a.flow = flow.clone();
                                a.rules = engine
                                    .settings
                                    .plans
                                    .get(&flow.name)
                                    .cloned()
                                    .unwrap_or_default();
                            }
                        }
                    });
                ui.text_edit_singleline(&mut a.flow.name);
                let found = engine
                    .settings
                    .flows
                    .iter()
                    .position(|f| f.name == a.flow.name);
                if ui
                    .button(if found.is_some() {
                        t!("Update template", "Cập nhật mẫu")
                    } else {
                        t!("Save template", "Lưu mẫu")
                    })
                    .clicked()
                {
                    if let Err(e) = a.flow.validate(&engine.settings.roles) {
                        error = Some(e);
                    } else {
                        if let Some(n) = found {
                            engine.settings.flows[n] = a.flow.clone()
                        } else {
                            engine.settings.flows.push(a.flow.clone())
                        }
                        engine
                            .settings
                            .plans
                            .insert(a.flow.name.clone(), a.rules.clone());
                        engine.save_config();
                    }
                }
                if let Some(n) = found
                    && ui.button(t!("Remove template", "Gỡ mẫu")).clicked()
                {
                    engine.settings.flows.remove(n);
                    engine.settings.plans.remove(&a.flow.name);
                    engine.save_config();
                }
            });
            ui.add(
                egui::TextEdit::multiline(&mut a.task)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text(t!("Shared task for the steps, in the selected session's folder", "Nhiệm vụ chung cho các bước trong thư mục phiên đang chọn")),
            );
            ui.add_space(8.);
            let mut remove = None;
            let mut swap = None;
            a.rules.resize(a.flow.steps.len(), Rule::default());
            for (i, step) in a.flow.steps.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tf!("Step {}", "Bước {}", i + 1)).font(bold(14.)));
                        egui::ComboBox::from_id_salt("role")
                            .selected_text(&step.role)
                            .show_ui(ui, |ui| {
                                for r in engine.settings.roles.iter().filter(|r| !r.private) {
                                    ui.selectable_value(
                                        &mut step.role,
                                        r.name.clone(),
                                        format!("{} · {}", r.name, r.engine.label()),
                                    );
                                }
                            });
                        if i > 0 {
                            ui.checkbox(&mut step.parallel, t!("Same group as previous", "Cùng nhóm trước"));
                            if ui.button(t!("Up", "Lên")).clicked() {
                                swap = Some(i);
                            }
                        } else {
                            step.parallel = false;
                        }
                        if let Some(r) = engine.settings.roles.iter().find(|r| r.name == step.role)
                        {
                            ui.small(r.engine.label());
                            if !r.read_only {
                                ui.checkbox(&mut step.write, t!("Can edit files", "Cho sửa tệp"));
                            } else {
                                step.write = false;
                            }
                        }
                        if ui.button(t!("Delete", "Xóa")).clicked() {
                            remove = Some(i);
                        }
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut step.action)
                            .desired_width(f32::INFINITY)
                            .hint_text(t!("Instructions for this step", "Chỉ dẫn cho bước này")),
                    );
                    let rule = &mut a.rules[i];
                    ui.horizontal_wrapped(|ui| {
                        ui.label(t!("After step", "Sau bước"));
                        ui.add(
                            egui::TextEdit::singleline(&mut rule.after)
                                .desired_width(84.)
                                .hint_text(t!("Automatic", "Tự động")),
                        )
                        .on_hover_text(t!("Enter 1,2 or - to run independently. Leave empty to follow the groups.", "Nhập 1,2 hoặc - để chạy độc lập. Để trống để theo nhóm."));
                        ui.add(
                            egui::TextEdit::singleline(&mut rule.file)
                                .desired_width(160.)
                                .hint_text(t!("Required existing file", "Cần tệp có sẵn")),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut rule.test)
                                .desired_width(210.)
                                .hint_text(t!("Required test command", "Lệnh test bắt buộc")),
                        );
                        if step.role == "cross-reviewer" {
                            ui.checkbox(&mut rule.skip_review, t!("Reuse if Git and the request match", "Dùng lại nếu Git và yêu cầu trùng"));
                        }
                    });
                    ui.separator();
                });
            }
            if let Some(n) = remove {
                a.flow.steps.remove(n);
                a.rules.remove(n);
            }
            if let Some(n) = swap {
                a.flow.steps.swap(n, n - 1);
                a.rules.swap(n, n - 1);
            }
            if a.flow.steps.len() > 1 {
                for warning in self.usage.warnings_for(engine, &a.flow) {
                    ui.colored_label(GOLD, warning);
                }
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(t!("+ Step", "+ Bước")).clicked() {
                    a.flow.steps.push(Step {
                        role: DIRECT.into(),
                        action: String::new(),
                        write: false,
                        parallel: false,
                    });
                }
                let count = a.flow.steps.len();
                ui.label(t!("Starts after", "Sau"));
                ui.add(
                    egui::DragValue::new(&mut a.delay)
                        .range(0..=10080)
                        .suffix(t!(" minutes", " phút")),
                );
                let allowed = a.delay == 0
                    || (a.scheduled.is_none() && !a.flow.steps.iter().any(|s| s.write));
                if ui
                    .add_enabled(
                        allowed && !busy && !a.task.trim().is_empty(),
                        primary(&if a.delay == 0 {
                            tf!("Run {count} steps", "Chạy {count} bước")
                        } else {
                            t!("Schedule run", "Hẹn chạy").into()
                        }),
                    )
                    .clicked()
                {
                    match Run::prepare(engine, a.flow.clone(), a.task.clone(), a.rules.clone()) {
                        Ok(r) => {
                            if a.delay > 0 {
                                a.scheduled = Some((
                                    Instant::now()
                                        + std::time::Duration::from_secs(a.delay as u64 * 60),
                                    r,
                                ));
                            } else {
                                a.run = Some(r);
                            }
                            ui.ctx().request_repaint();
                        }
                        Err(e) => error = Some(e),
                    }
                }
                ui.small(t!("Only read-only workflows can be scheduled, while the app is open.", "Chỉ hẹn quy trình đọc khi app mở."));
                ui.small(
                    t!("Writing steps that run in parallel or have custom dependencies use a separate worktree from HEAD.", "Bước ghi song song hoặc có phụ thuộc tùy chỉnh dùng worktree riêng từ HEAD."),
                );
            });
        });
        if let Some(id) = open {
            self.select(id);
        }
        if let Some(e) = error {
            self.error(e);
        }
    }
}

fn run_controls(
    ui: &mut egui::Ui,
    a: &mut Automation,
    engine: &mut Engine,
    review: &mut review::Review,
    desk: &mut Desk,
    can_integrate: bool,
    open: &mut Option<u64>,
) -> Result<()> {
    let mut error = None;
    let busy = a.run.as_ref().is_some_and(|r| !r.finished && !r.stopped);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(!busy, egui::Button::new(t!("Run history", "Lịch sử chạy")))
            .clicked()
        {
            a.history = Run::history(engine);
        }
        if !busy && !a.history.is_empty() {
            egui::ComboBox::from_id_salt("runs")
                .selected_text(t!("Open run", "Mở lần chạy"))
                .show_ui(ui, |ui| {
                    for &stamp in &a.history {
                        if let Some(date) = chrono::DateTime::from_timestamp_micros(stamp)
                            && ui
                                .button(
                                    date.with_timezone(&chrono::Local)
                                        .format("%d/%m %T%.3f")
                                        .to_string(),
                                )
                                .clicked()
                        {
                            match Run::restore(engine, stamp) {
                                Ok(run) => {
                                    a.task = run.task.clone();
                                    a.flow = run.flow.clone();
                                    a.rules = run.rules.clone();
                                    a.run = Some(run);
                                }
                                Err(e) => error = Some(e),
                            }
                        }
                    }
                });
        }
    });
    if let Some((deadline, run)) = &a.scheduled {
        ui.label(tf!(
            "{} · starts in {} seconds · session #{}",
            "{} · hẹn sau {} giây · phiên #{}",
            run.flow.name,
            deadline.saturating_duration_since(Instant::now()).as_secs(),
            run.origin
        ));
        if ui.button(t!("Cancel schedule", "Hủy lịch")).clicked() {
            a.scheduled = None;
        }
    }
    if let Some(run) = &mut a.run {
        run.follow_retries(engine);
        ui.horizontal_wrapped(|ui| {
            let state = if run.finished {
                t!("Done", "Hoàn tất")
            } else if run.stopped {
                t!("Stopped", "Đã dừng")
            } else {
                t!("Running", "Đang chạy")
            };
            ui.label(
                RichText::new(format!("{}  ·  {state}", run.flow.name))
                    .font(bold(16.))
                    .color(ACCENT),
            );
            if !run.finished
                && !run.stopped
                && ui.button(t!("Stop workflow", "Dừng quy trình")).clicked()
            {
                run.cancel(engine)
            }
            if run.stopped && ui.button(t!("Continue", "Tiếp tục")).clicked() {
                match run.preflight(engine) {
                    Ok(()) => {
                        run.stopped = false;
                        ui.ctx().request_repaint();
                    }
                    Err(e) => error = Some(e),
                }
            }
        });
        let mut used = 0u64;
        let mut samples = 0;
        let mut retry = None;
        let mut integrate = None;
        for i in 0..run.nodes.len() {
            ui.push_id(("node", i), |ui| {
                ui.horizontal_wrapped(|ui| {
                    let node = &run.nodes[i];
                    ui.strong(format!("{}. {}", i + 1, run.flow.steps[i].role));
                    if !node.dependencies.is_empty() {
                        ui.small(format!(
                            "← {}",
                            node.dependencies
                                .iter()
                                .map(|n| (n + 1).to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                    if let Some(t) = run.turn(engine, i) {
                        let id = node.session.unwrap();
                        if !node.reused
                            && let Some(s) = engine.index(id).map(|n| &engine.sessions[n])
                        {
                            for t in &s.turns[..=node.slot] {
                                if let Some(u) = t.usage {
                                    used = used.saturating_add(u.net());
                                    samples += 1;
                                }
                            }
                        }
                        if ui.button(format!("#{id}")).clicked() {
                            *open = Some(id)
                        }
                        let gate = run.gate(engine, i);
                        ui.colored_label(
                            if gate.is_some() && !t.status.live() {
                                GOLD
                            } else {
                                status_color(Some(&t.status))
                            },
                            gate.unwrap_or(t!("Done", "Hoàn tất")),
                        );
                        if node.reused {
                            ui.small(t!("Review reused", "Đã dùng lại review"));
                        }
                        let failed =
                            matches!(t.status, Status::Failed | Status::Stopped | Status::Blocked);
                        let unverified = t.status == Status::Done && !run.verified(engine, i);
                        if !node.reused
                            && !run.finished
                            && (failed || unverified)
                            && ui.button(t!("Retry step", "Thử lại bước")).clicked()
                        {
                            retry = Some(i);
                        }
                        if node.isolated && t.status == Status::Done {
                            if ui.button(t!("Review diff", "Duyệt diff")).clicked() {
                                engine.select(id);
                                review.choose(id, node.slot);
                                desk.page = Some(Page::Review);
                            }
                            if gate == Some(t!("Waiting for diff integration", "Chờ tích hợp diff"))
                                && can_integrate
                                && ui
                                    .button(t!("I have integrated this", "Tôi đã tích hợp"))
                                    .on_hover_text(t!(
                                        "Confirm this yourself after checking the original project",
                                        "Xác nhận thủ công sau khi kiểm tra dự án gốc"
                                    ))
                                    .clicked()
                            {
                                integrate = Some(i);
                            }
                        }
                    } else {
                        ui.small(t!("Not run yet", "Chưa chạy"));
                    }
                })
            });
        }
        if let Some(i) = retry
            && let Err(e) = run.retry(engine, i)
        {
            error = Some(e)
        }
        if let Some(i) = integrate {
            run.nodes[i].integrated = true;
            if let Err(e) = run.save(engine) {
                error = Some(e)
            }
        }
        if !run.finished && !run.stopped {
            if run.capacity == 0 {
                ui.colored_label(GOLD, t!("Waiting for resources", "Chờ tài nguyên"));
            } else if run.monitor.unavailable() {
                ui.small(t!("CPU/RAM data is missing", "Thiếu số liệu CPU/RAM"));
            } else {
                ui.small(tf!(
                    "Limit of {} agents",
                    "Giới hạn {} agent",
                    run.capacity.min(run.nodes.len())
                ));
            }
        }
        ui.small(tf!(
            "{used} tokens after cache · {samples} turns with data",
            "{used} token sau cache · {samples} lượt có số liệu"
        ));
        ui.separator();
    }
    error.map_or(Ok(()), Err)
}
