use super::*;
use egui::{Align, Frame, Layout, ScrollArea};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Page {
    Board,
    Activity,
    Connections,
    Grid,
    Services,
    Review,
    Memory,
    Search,
    Branches,
    Flows,
    Performance,
    Usage,
    Recovery,
    Files,
    Market,
}

fn pages() -> [(Page, Icon, &'static str); 15] {
    [
        (Page::Board, Icon::Labels, t!("Work", "Công việc")),
        (
            Page::Activity,
            Icon::Activity,
            t!("Needs attention", "Cần xử lý"),
        ),
        (
            Page::Connections,
            Icon::Team,
            t!("AI connections", "Kết nối AI"),
        ),
        (Page::Grid, Icon::Split, t!("Agent grid", "Lưới agent")),
        (
            Page::Services,
            Icon::Folder,
            t!("Git and remote", "Git và từ xa"),
        ),
        (Page::Review, Icon::Check, t!("Code review", "Duyệt mã")),
        (
            Page::Memory,
            Icon::Pin,
            t!("Project memory", "Bộ nhớ dự án"),
        ),
        (
            Page::Search,
            Icon::Search,
            t!("Search chats", "Tìm hội thoại"),
        ),
        (Page::Branches, Icon::Split, t!("Branches", "Phân nhánh")),
        (Page::Flows, Icon::Activity, t!("Workflows", "Quy trình")),
        (
            Page::Usage,
            Icon::Chart,
            t!("Limits and costs", "Hạn mức & chi phí"),
        ),
        (
            Page::Performance,
            Icon::Chart,
            t!("Performance", "Hiệu suất"),
        ),
        (Page::Recovery, Icon::Clock, t!("Recovery", "Khôi phục")),
        (Page::Files, Icon::Folder, t!("Outputs", "Sản phẩm")),
        (Page::Market, Icon::Team, t!("Agent library", "Kho agent")),
    ]
}

#[derive(Default)]
pub(super) struct Desk {
    pub page: Option<Page>,
    local: bool,
    lane: Option<usize>,
    pages: [usize; 4],
    point: Option<(u64, usize)>,
    isolate: bool,
}

fn repeated_command(t: &Turn) -> bool {
    let mut recent = t
        .entries
        .iter()
        .rev()
        .filter(|e| matches!(e.kind.as_str(), "tool" | "running"))
        .filter_map(|e| e.text.lines().next())
        .take(3);
    let Some(first) = recent.next().filter(|line| line.starts_with("$ ")) else {
        return false;
    };
    recent.next() == Some(first) && recent.next() == Some(first)
}
impl Desktop {
    pub(super) fn workspace(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        egui::Panel::left("tools")
            .exact_size(206.)
            .resizable(false)
            .frame(Frame::NONE.fill(PANEL).inner_margin(12))
            .show(root, |ui| {
                window::title_bar(ui);
                ui.horizontal(|ui| {
                    window::controls(ui);
                    ui.label(RichText::new(t!("Manage", "Điều hành")).font(bold(16.)));
                });
                ui.add_space(18.);
                ScrollArea::vertical().show(ui, |ui| {
                    for (page, icon, label) in pages() {
                        if matches!(page, Page::Flows | Page::Recovery) {
                            ui.separator();
                        }
                        if sessions::navigation(ui, icon, label, "", self.desk.page == Some(page)) {
                            self.desk.page = Some(page);
                        }
                    }
                    ui.separator();
                    if sessions::navigation(
                        ui,
                        Icon::Panel,
                        t!("Minimize", "Thu gọn"),
                        "Mini",
                        false,
                    ) {
                        self.toggle_mini(ctx);
                    }
                });
            });
        let Some(page) = self.desk.page else { return };
        egui::Panel::top("desk-header")
            .exact_size(window::HEIGHT)
            .frame(
                Frame::NONE
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(18, 10)),
            )
            .show(root, |ui| {
                window::title_bar(ui);
                ui.horizontal_centered(|ui| {
                    let title = pages().iter().find(|p| p.0 == page).unwrap().2;
                    ui.label(RichText::new(title).font(bold(18.)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t!("Close   Esc", "Đóng   Esc")).clicked() {
                            self.desk.page = None
                        }
                        self.approvals_button(ui);
                        let selected = self.engine.selected().map(|i| &self.engine.sessions[i]);
                        let label = selected.map_or_else(
                            || t!("Choose session", "Chọn phiên").into(),
                            |s| format!("#{}   {}", s.id, compact(&s.cwd)),
                        );
                        let mut pick = None;
                        egui::ComboBox::from_id_salt("desk-session")
                            .width(ui.available_width().min(232.))
                            .selected_text(label)
                            .show_ui(ui, |ui| {
                                let mut sessions = self.engine.sessions.iter().collect::<Vec<_>>();
                                sessions.sort_by_key(|s| std::cmp::Reverse(s.updated));
                                for s in sessions {
                                    if ui
                                        .selectable_label(
                                            self.engine.settings.current == Some(s.id),
                                            format!(
                                                "#{}  {} · {}",
                                                s.id,
                                                compact(&s.cwd),
                                                context::truncate(s.display(), 48)
                                            ),
                                        )
                                        .clicked()
                                    {
                                        pick = Some(s.id);
                                    }
                                }
                            });
                        if let Some(id) = pick {
                            self.engine.select(id);
                        }
                    });
                });
            });
        self.area = root.available_rect_before_wrap();
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(BG).inner_margin(18))
            .show(root, |ui| {
                ui.push_id(format!("{page:?}"), |ui| {
                    ui.set_min_size(ui.available_size());
                    match page {
                        Page::Board => self.board(ui),
                        Page::Activity => self.activity_ui(ui),
                        Page::Connections => self.connections_ui(ui),
                        Page::Grid => self.grid_ui(ui),
                        Page::Services => self.services_ui(ui),
                        Page::Review => self.review_ui(ui),
                        Page::Memory => self.memory_ui(ui),
                        Page::Search => self.search_ui(ui),
                        Page::Branches => self.branches_ui(ui),
                        Page::Flows => self.workflow_ui(ui),
                        Page::Usage => self.usage_ui(ui),
                        Page::Performance => self.performance_ui(ui),
                        Page::Recovery => self.recovery_ui(ui),
                        Page::Files => self.files_ui(ui),
                        Page::Market => self.market_ui(ui),
                    }
                });
            });
    }

    fn performance_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(t!("Limits and costs", "Hạn mức & chi phí"))
                .clicked()
            {
                self.desk.page = Some(Page::Usage);
            }
            ui.checkbox(
                &mut self.desk.local,
                t!("Selected project only", "Chỉ dự án đang chọn"),
            );
            if ui
                .button(t!("Export all sessions as JSON", "Xuất JSON tất cả phiên"))
                .clicked()
            {
                match self.engine.export() {
                    Ok(path) => self.note(path.display().to_string()),
                    Err(e) => self.error(e),
                }
            }
        });
        ui.small(t!("p50 time of successful turns · Net tokens = input − cache + output for every turn with data, including child agents.", "Thời gian p50 của lượt thành công · Token ròng = đầu vào − cache + đầu ra của mọi lượt có số liệu, kể cả agent con."));
        ui.separator();
        let project = self
            .engine
            .selected()
            .map(|i| self.engine.sessions[i].project());
        let mut groups = std::collections::BTreeMap::new();
        for s in &self.engine.sessions {
            if self.desk.local && project.is_some_and(|p| p != s.project()) {
                continue;
            }
            for t in s
                .turns
                .iter()
                .filter(|t| !t.status.live() && t.status != Status::Queued)
            {
                let name = if t.model.is_empty() {
                    s.role.engine.label()
                } else {
                    &t.model
                };
                groups
                    .entry((s.role.display_name(), name, &t.effort))
                    .or_insert_with(Vec::new)
                    .push(t);
            }
        }
        if groups.is_empty() {
            ui.label(t!("No finished turns yet.", "Chưa có lượt đã kết thúc."));
            return;
        }
        fn median(mut data: Vec<u64>) -> String {
            if data.is_empty() {
                return "—".into();
            }
            data.sort_unstable();
            let n = data.len();
            format!(
                "{:.2}s",
                data[(n - 1) / 2].midpoint(data[n / 2]) as f64 / 1000.
            )
        }
        egui::ScrollArea::both().show(ui, |ui| {
            egui::Grid::new("results")
                .striped(true)
                .spacing([16., 10.])
                .show(ui, |ui| {
                    for title in [
                        "Agent",
                        "Model",
                        "Effort",
                        t!("Done / Error / Stopped", "Xong / Lỗi / Dừng"),
                        t!("Passed / Rated", "Đạt / Đã chấm"),
                        t!("Send → receive", "Gửi → nhận"),
                        t!("Response", "Phản hồi"),
                        t!("Net tokens", "Token ròng"),
                        t!("With data", "Có số liệu"),
                        t!("Queue", "Xếp hàng"),
                        t!("Ready", "Sẵn sàng"),
                        t!("Run", "Chạy"),
                        t!("Result received", "Nhận kết quả"),
                    ] {
                        ui.colored_label(SECONDARY, title);
                    }
                    ui.end_row();
                    for ((agent, model, effort), turns) in groups {
                        ui.label(agent);
                        ui.label(model);
                        ui.label(effort);
                        let count = |status| turns.iter().filter(|t| t.status == status).count();
                        ui.label(format!(
                            "{} / {} / {}",
                            count(Status::Done),
                            count(Status::Failed),
                            count(Status::Stopped)
                        ));
                        ui.label(format!(
                            "{} / {}",
                            turns.iter().filter(|t| t.rating == Some(true)).count(),
                            turns.iter().filter(|t| t.rating.is_some()).count()
                        ));
                        let done = turns.iter().copied().filter(|t| t.status == Status::Done);
                        ui.label(median(done.clone().filter_map(Turn::end_to_end_ms).collect()))
                            .on_hover_text(t!("From sending the request until the app receives the result, including time in the queue", "Từ khi gửi lệnh đến khi ứng dụng nhận kết quả, gồm cả thời gian xếp hàng"));
                        ui.label(median(done.clone().filter_map(|t| t.first).collect()))
                            .on_hover_text(t!("From the start of processing until the first text", "Từ lúc bắt đầu xử lý đến khi có văn bản đầu tiên"));
                        let used = turns.iter().filter_map(|t| t.usage).collect::<Vec<_>>();
                        ui.label(if used.is_empty() {
                            "—".into()
                        } else {
                            used.iter().map(|u| u.net()).sum::<u64>().to_string()
                        });
                        ui.label(format!("{}/{}", used.len(), turns.len()))
                            .on_hover_text(t!("Turns with token data out of all finished turns", "Số lượt có số liệu token trên tổng số lượt đã kết thúc"));
                        ui.label(median(done.clone().filter_map(|t| t.queue_ms).collect()));
                        ui.label(median(done.clone().filter_map(|t| t.ready).collect()));
                        ui.label(median(done.clone().map(|t| t.elapsed).collect()));
                        ui.label(median(done.filter_map(|t| t.delivery_ms).collect()))
                            .on_hover_text(t!("From when the worker ends until the app receives the result", "Từ lúc worker kết thúc đến khi ứng dụng nhận kết quả"));
                        ui.end_row();
                    }
                });
        });
    }
    fn branches_ui(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.engine.selected() else {
            ui.label(t!(
                "Choose a session to branch.",
                "Chọn phiên cần phân nhánh."
            ));
            return;
        };
        let s = &self.engine.sessions[i];
        let mut go = None;
        let mut create = false;
        let mut point = self
            .desk
            .point
            .filter(|(id, _)| *id == s.id)
            .map_or(s.turns.len(), |(_, n)| n);
        ui.horizontal_wrapped(|ui| {
            if let Some(f) = &s.fork
                && ui
                    .button(tf!(
                        "To original session #{} · turn {}",
                        "Về phiên gốc #{} · lượt {}",
                        f.source,
                        f.count
                    ))
                    .clicked()
            {
                go = Some(f.source);
            }
            egui::ComboBox::from_id_salt("point")
                .width(224.)
                .selected_text(tf!("After turn {point}", "Sau lượt {point}"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut point, s.turns.len(), t!("Latest", "Mới nhất"));
                    if s.role.engine == Provider::Codex {
                        for (n, t) in s
                            .turns
                            .iter()
                            .enumerate()
                            .rev()
                            .filter(|(_, t)| t.turn_id.is_some())
                        {
                            ui.selectable_value(
                                &mut point,
                                n + 1,
                                format!("{} · {}", n + 1, context::truncate(&t.text, 50)),
                            );
                        }
                    }
                });
            ui.checkbox(
                &mut self.desk.isolate,
                t!("Separate worktree from HEAD", "Worktree riêng từ HEAD"),
            );
            create = ui
                .add_enabled(
                    s.active().is_none() && (s.thread.is_some() || s.snapshot.is_some()),
                    primary(t!("Create branch", "Tạo nhánh")),
                )
                .clicked();
        });
        self.desk.point = Some((s.id, point));
        ui.small(
            t!("The context is copied when you send the first request. By default, branches share the project's files.", "Sao chép ngữ cảnh khi gửi lệnh đầu tiên. Mặc định các nhánh dùng chung tệp dự án."),
        );
        ui.separator();
        ScrollArea::vertical().show(ui, |ui| {
            if let Some(t) = s.turns[..point].last() {
                ui.label(
                    RichText::new(t!("At the selected point", "Tại mốc đã chọn")).color(ACCENT),
                );
                ui.label(context::truncate(t.answer(), 1600));
            }
            let family = s.fork.as_ref().map_or(s.id, |f| f.source);
            for other in &self.engine.sessions {
                if other.id == s.id
                    || (other.id != family
                        && !other
                            .fork
                            .as_ref()
                            .is_some_and(|f| f.source == family || f.source == s.id))
                {
                    continue;
                }
                ui.separator();
                if ui
                    .button(format!("#{}   {}", other.id, other.display()))
                    .clicked()
                {
                    go = Some(other.id);
                }
                if let Some(t) = other.turns.last() {
                    ui.label(context::truncate(t.answer(), 1600));
                }
            }
        });
        if create {
            match self.engine.branch(i, point, self.desk.isolate) {
                Ok(id) => self.select(id),
                Err(e) => self.error(e),
            }
        } else if let Some(id) = go
            && self.engine.index(id).is_some()
        {
            self.engine.select(id);
        }
    }
    fn board(&mut self, ui: &mut egui::Ui) {
        let current = self
            .engine
            .selected()
            .map(|i| self.engine.sessions[i].project().to_owned());
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(primary(t!("+ Assign work", "+ Giao việc")))
                .clicked()
            {
                self.begin(DIRECT);
            }
            ui.add_enabled_ui(current.is_some(), |ui| {
                ui.checkbox(
                    &mut self.desk.local,
                    t!("Selected project only", "Chỉ dự án đang chọn"),
                );
            });
            if ui
                .add_enabled(
                    !self.engine.pending.is_empty(),
                    egui::Button::new(tf!(
                        "Needs approval  {}",
                        "Cần duyệt  {}",
                        self.engine.pending.len()
                    )),
                )
                .clicked()
            {
                self.approval_open = true;
            }
        });
        ui.add_space(10.);
        let mut columns: [Vec<(usize, usize)>; 4] = Default::default();
        for (i, s) in self.engine.sessions.iter().enumerate() {
            if self.desk.local && current.as_ref().is_some_and(|cwd| cwd != s.project()) {
                continue;
            }
            for (n, t) in s.turns.iter().enumerate().rev() {
                let col = match t.status {
                    Status::Queued => 0,
                    Status::Running => 1,
                    Status::Waiting => 2,
                    Status::Blocked | Status::Failed if !t.acknowledged => 2,
                    _ if !t.acknowledged
                        && (t.interrupted || t.rating == Some(false) || !t.verified()) =>
                    {
                        2
                    }
                    _ => 3,
                };
                columns[col].push((i, n));
            }
        }
        let headings = [
            t!("Queue", "Hàng chờ"),
            t!("Running", "Đang chạy"),
            t!("Needs attention", "Cần xử lý"),
            t!("Results", "Kết quả"),
        ];
        let narrow = ui.available_width() < 830.;
        let mut lane = self.desk.lane.unwrap_or_else(|| {
            if !self.engine.pending.is_empty() {
                2
            } else {
                [1, 2, 0, 3]
                    .into_iter()
                    .find(|i| !columns[*i].is_empty())
                    .unwrap_or(0)
            }
        });
        if narrow {
            ui.horizontal_wrapped(|ui| {
                for (col, label) in headings.iter().enumerate() {
                    if ui
                        .selectable_value(
                            &mut lane,
                            col,
                            format!("{label}  {}", columns[col].len()),
                        )
                        .clicked()
                    {
                        self.desk.lane = Some(lane);
                    }
                }
            });
        }
        let mut open = None;
        let mut ack = None;
        let mut rate = None;
        let mut changes = None;
        let mut cancel = None;
        let width = ui.available_width();
        ui.columns(if narrow { 1 } else { 4 }, |uis| {
            for (idx, ui) in uis.iter_mut().enumerate() {
                let col = if narrow { lane } else { idx };
                let rows = &mut columns[col];
                rows.sort_by_key(|&(i, n)| {
                    let t = &self.engine.sessions[i].turns[n];
                    (t.status != Status::Waiting, std::cmp::Reverse(t.at))
                });
                ui.horizontal(|ui| {
                    let color = [MUTED, ACCENT, GOLD, GREEN][col];
                    ui.label(RichText::new(headings[col]).font(bold(14.)).color(color));
                    ui.label(
                        RichText::new(rows.len().to_string())
                            .size(13.)
                            .color(SECONDARY),
                    );
                });
                ui.separator();
                if rows.is_empty() {
                    ui.colored_label(
                        MUTED,
                        [
                            t!("No work waiting", "Chưa có việc chờ"),
                            t!("No agents running", "Chưa có agent chạy"),
                            t!("All seen", "Đã xem hết"),
                            t!("No results yet", "Chưa có kết quả"),
                        ][col],
                    );
                }
                let page = &mut self.desk.pages[col];
                let per_page = 30;
                let pages = rows.len().div_ceil(per_page);
                *page = (*page).min(pages.saturating_sub(1));
                if pages > 1 {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(*page > 0, egui::Button::new(t!("Previous", "Trước")))
                            .clicked()
                        {
                            *page -= 1;
                        }
                        ui.small(format!("{}/{}", *page + 1, pages));
                        if ui
                            .add_enabled(*page + 1 < pages, egui::Button::new(t!("Next", "Sau")))
                            .clicked()
                        {
                            *page += 1;
                        }
                    });
                }
                ScrollArea::vertical().id_salt((col, *page)).show(ui, |ui| {
                    for &(i, n) in rows.iter().skip(*page * per_page).take(per_page) {
                        let s = &self.engine.sessions[i];
                        let t = &s.turns[n];
                        ui.push_id((s.id, n), |ui| {
                            Frame::NONE
                                .fill(FIELD)
                                .corner_radius(10.)
                                .inner_margin(12)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let task = if t.text.is_empty() {
                                        s.display()
                                    } else {
                                        &t.text
                                    };
                                    let title = context::truncate(
                                        task.lines().next().unwrap_or_default(),
                                        if width > 1000. { 78 } else { 55 },
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!(
                                                "{}   ·   #{}",
                                                s.role.name, s.id
                                            ))
                                            .size(12.5)
                                            .color(SECONDARY),
                                        )
                                        .truncate(),
                                    );
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new(title).font(bold(14.)))
                                                .wrap()
                                                .frame(false),
                                        )
                                        .on_hover_text(t!("Open conversation", "Mở hội thoại"))
                                        .clicked()
                                    {
                                        open = Some((s.id, Pane::Chat))
                                    }
                                    let secs = self
                                        .engine
                                        .timers
                                        .get(&s.id)
                                        .filter(|_| t.status.live())
                                        .map_or(t.elapsed / 1000, |timer| {
                                            timer.elapsed().as_secs()
                                        });
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  ·  {}s",
                                            if t.status == Status::Done && !t.verified() {
                                                t!("Not verified", "Chưa xác minh")
                                            } else if t.status == Status::Done && !t.acknowledged {
                                                t!("Done · unread", "Hoàn tất · chưa đọc")
                                            } else {
                                                t.status_label()
                                            },
                                            secs
                                        ))
                                        .color(status_color(Some(&t.status)))
                                        .size(13.),
                                    );
                                    if t.status.live() && repeated_command(t) {
                                        ui.colored_label(
                                            GOLD,
                                            t!(
                                                "Same command repeated 3 times",
                                                "Lặp cùng lệnh 3 lần"
                                            ),
                                        );
                                    }
                                    if let Some(step) = t.entries.last() {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(context::truncate(&step.text, 120))
                                                    .size(12.5)
                                                    .color(MUTED),
                                            )
                                            .truncate(),
                                        );
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        if t.status == Status::Waiting
                                            && ui.button(t!("Review", "Duyệt")).clicked()
                                        {
                                            self.approval_open = true;
                                        }
                                        if t.status == Status::Queued
                                            && ui.button(t!("Cancel", "Hủy")).clicked()
                                        {
                                            cancel = Some((i, n));
                                        }
                                        if t.status.live()
                                            && ui.button(t!("Log", "Nhật ký")).clicked()
                                        {
                                            open = Some((s.id, Pane::Trace));
                                        }
                                        if t.status == Status::Blocked
                                            && !t.acknowledged
                                            && ui.button(t!("Handle", "Xử lý")).clicked()
                                        {
                                            open = Some((s.id, Pane::Chat))
                                        }
                                        if !t.status.live()
                                            && !matches!(t.status, Status::Queued | Status::Blocked)
                                        {
                                            if ui
                                                .button(if t.acknowledged {
                                                    t!("To review", "Cần xem")
                                                } else {
                                                    t!("Seen", "Đã xem")
                                                })
                                                .clicked()
                                            {
                                                ack = Some((i, n));
                                            }
                                            if ui.button("Diff").clicked() {
                                                changes = Some((s.id, n));
                                            }
                                            for (value, label) in [
                                                (true, t!("Passed", "Đạt")),
                                                (false, t!("Needs fixes", "Cần sửa")),
                                            ] {
                                                if ui
                                                    .selectable_label(
                                                        t.rating == Some(value),
                                                        label,
                                                    )
                                                    .clicked()
                                                {
                                                    rate = Some((i, n, value));
                                                }
                                            }
                                        }
                                    });
                                });
                        });
                    }
                });
            }
        });
        if let Some((i, n, v)) = rate {
            let t = &mut self.engine.sessions[i].turns[n];
            t.rating = (t.rating != Some(v)).then_some(v);
            self.engine.save(i);
        }
        if let Some((i, n)) = ack {
            let t = &mut self.engine.sessions[i].turns[n];
            t.acknowledged = !t.acknowledged;
            self.engine.save(i);
        }
        if let Some((i, n)) = cancel {
            self.engine.sessions[i].turns[n].status = Status::Stopped;
            self.engine.save(i);
        }
        if let Some((id, pane)) = open {
            self.engine.select(id);
            self.open_pane(pane);
        }
        if let Some((id, n)) = changes {
            self.review.choose(id, n);
            self.engine.select(id);
            self.desk.page = Some(Page::Review);
        }
    }
}
