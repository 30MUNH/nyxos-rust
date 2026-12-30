use super::*;
use crate::{
    meter::Snapshot,
    metrics::{Cost, Spending},
};
use chrono::{Datelike, Local, NaiveDate};
use std::collections::BTreeMap;

#[derive(Default)]
struct Totals {
    count: usize,
    success: usize,
    priced: usize,
    reported: f64,
    estimated: f64,
    tokens: u64,
    output: u64,
    elapsed: u64,
    measured: usize,
}

impl Totals {
    fn add(&mut self, turn: &Turn, cost: Option<Cost>) {
        self.count += 1;
        if turn.status == Status::Done && turn.verified() {
            self.success += 1;
        }
        if let Some(c) = cost {
            self.priced += 1;
            if c.estimated {
                self.estimated += c.usd;
            } else {
                self.reported += c.usd;
            }
        }
        if let Some(u) = turn.usage {
            self.measured += 1;
            self.tokens = self.tokens.saturating_add(u.net());
            self.output = self.output.saturating_add(u.output);
        }
        self.elapsed = self.elapsed.saturating_add(turn.elapsed);
    }
    fn amount(&self) -> f64 {
        self.estimated + self.reported
    }
    fn net_label(&self) -> String {
        if self.measured == 0 {
            return "—".into();
        }
        if self.measured < self.count {
            return format!("{}+", self.tokens);
        }
        self.tokens.to_string()
    }
    fn money(&self) -> String {
        if self.priced == 0 {
            return "—".into();
        }
        let marker = if self.estimated > 0. { "≈" } else { "" };
        format!("{marker}${:.4}", self.amount())
    }
}

fn warning(p: f64) -> u8 {
    [100, 95, 85, 70]
        .into_iter()
        .find(|&n| p >= n as f64)
        .unwrap_or(0)
}
fn color(p: f64) -> Color32 {
    match warning(p) {
        95.. => RED,
        70.. => GOLD,
        _ => GREEN,
    }
}
fn reset_time(at: Option<i64>, now: i64) -> String {
    let Some(t) = at.and_then(|s| chrono::DateTime::from_timestamp(s, 0)) else {
        return String::new();
    };
    let secs = t.timestamp() - now;
    if secs <= 0 {
        return t!(
            "Reset is due · refresh needed",
            "Đến kỳ đặt lại · cần làm mới"
        )
        .into();
    }
    tf!(
        "{} · {}h {:02}m left",
        "{} · còn {}h {:02}m",
        t.with_timezone(&Local).format("%d/%m %H:%M"),
        secs / 3600,
        secs % 3600 / 60
    )
}

#[derive(Default)]
pub(super) struct Monitor {
    request: Option<(Provider, Receiver<Result<Snapshot>>)>,
    date: Option<NaiveDate>,
    revision: u64,
    daily: Totals,
    monthly: Totals,
    today: BTreeMap<String, Totals>,
    alerts: BTreeMap<String, u8>,
    group: usize,
    period: usize,
    page: usize,
    report_key: Option<(u64, NaiveDate, usize, usize)>,
    groups: BTreeMap<String, Totals>,
    provider: Provider,
    model: String,
    rates: [f64; 3],
}

pub(super) fn cost_for(s: &Session, t: &Turn, settings: &Spending) -> Option<Cost> {
    t.cost
        .or_else(|| settings.estimate(s.role.engine.label(), t))
}

impl Monitor {
    fn refresh(&mut self, e: &Engine, day: NaiveDate) {
        self.daily = Totals::default();
        self.monthly = Totals::default();
        self.today.clear();
        self.date = Some(day);
        self.revision = e.stats_revision;
        for s in &e.sessions {
            for t in &s.turns {
                if t.status.live() || t.status == Status::Queued {
                    continue;
                }
                let Some(at) = chrono::DateTime::from_timestamp_millis(t.at) else {
                    continue;
                };
                let date = at.with_timezone(&Local).date_naive();
                if (date.year(), date.month()) != (day.year(), day.month()) {
                    continue;
                }
                let cost = cost_for(s, t, &e.settings.spending);
                self.monthly.add(t, cost);
                if date == day {
                    self.daily.add(t, cost);
                    self.today
                        .entry(s.role.engine.label().into())
                        .or_default()
                        .add(t, cost);
                }
            }
        }
    }
    fn budgets(&self, cfg: &Spending) -> [(&'static str, f64, f64); 2] {
        [
            (t!("Daily", "Ngày"), self.daily.amount(), cfg.daily),
            (t!("Monthly", "Tháng"), self.monthly.amount(), cfg.monthly),
        ]
    }
    fn warnings(&self, e: &Engine) -> BTreeMap<String, u8> {
        let now = chrono::Utc::now().timestamp();
        let mut alerts = BTreeMap::new();
        for (name, data) in &e.meters {
            if now - data.at >= 900 {
                continue;
            }
            for w in &data.windows {
                let level = warning(w.used);
                if level > 0 && w.current(now) {
                    alerts.insert(format!("{name} · {}", w.name), level);
                }
            }
        }
        for (title, amount, max) in self.budgets(&e.settings.spending) {
            if max > 0. && warning(amount / max * 100.) > 0 {
                alerts.insert(
                    tf!("Budget · {title}", "Ngân sách · {title}"),
                    warning(amount / max * 100.),
                );
            }
        }
        alerts
    }
    pub(super) fn warnings_for(&self, e: &Engine, flow: &crate::flows::Flow) -> Vec<String> {
        let mut result = vec![];
        let now = chrono::Utc::now().timestamp();
        let mut providers = std::collections::BTreeSet::new();
        for step in &flow.steps {
            if let Some(role) = e.settings.roles.iter().find(|r| r.name == step.role) {
                providers.insert(role.engine.label());
            }
        }
        for provider in providers {
            if let Some(w) = e.meters.get(provider).and_then(|m| m.peak(now)) {
                if warning(w.used) > 0 {
                    result.push(tf!(
                        "{provider} · {} {:.0}% used · {}",
                        "{provider} · {} đã dùng {:.0}% · {}",
                        w.name,
                        w.used,
                        reset_time(w.reset, now)
                    ));
                }
            } else if matches!(provider, "Claude" | "Codex") {
                result.push(tf!(
                    "{provider} · no recent limit data",
                    "{provider} · chưa có số liệu hạn mức mới"
                ));
            }
        }
        for (label, used, cap) in self.budgets(&e.settings.spending) {
            if cap > 0. && used >= cap * 0.7 {
                result.push(tf!(
                    "{label} budget · ${used:.3} / ${cap:.2} counted",
                    "Ngân sách {label} · đã tính ${used:.3} / ${cap:.2}"
                ));
            }
        }
        result
    }
}

impl Desktop {
    pub(super) fn usage_tick(&mut self) {
        if let Some((provider, rx)) = &self.usage.request
            && let Ok(result) = rx.try_recv()
        {
            let label = provider.label().to_owned();
            self.usage.request = None;
            match result {
                Ok(data) => {
                    self.engine.meters.insert(label, data);
                    self.engine.meters_changed = true;
                }
                Err(e) => {
                    if e.is::<AccessIssue>() {
                        self.engine.meters.remove(&label);
                        self.engine.meters_changed = true;
                    }
                    self.error(e);
                }
            }
        }
        let day = Local::now().date_naive();
        if self.usage.revision != self.engine.stats_revision || self.usage.date != Some(day) {
            self.usage.refresh(&self.engine, day);
        } else if !self.engine.meters_changed {
            return;
        }
        self.engine.meters_changed = false;
        let alerts = self.usage.warnings(&self.engine);
        let new = alerts
            .iter()
            .filter(|(k, v)| self.usage.alerts.get(*k).is_none_or(|old| old < *v))
            .map(|(name, value)| tf!("{name} at {value}%", "{name} đạt {value}%"))
            .collect::<Vec<_>>();
        self.usage.alerts = alerts;
        if !new.is_empty() {
            self.note(new.join("   ·   "));
        }
    }

    pub(super) fn usage_button(&mut self, ui: &mut egui::Ui) {
        let now = chrono::Utc::now().timestamp();
        let mut labels = vec![];
        let mut peak = 0_f64;
        let mut tooltip = Vec::new();
        for (name, snapshot) in &self.engine.meters {
            if let Some(w) = snapshot.peak(now) {
                labels.push(format!("{name} {:.0}%", w.used));
                peak = peak.max(w.used);
                tooltip.push(format!(
                    "{name} · {} · {:.1}% · {}",
                    w.name,
                    w.used,
                    reset_time(w.reset, now)
                ));
            }
        }
        for (period, used, cap) in self.usage.budgets(&self.engine.settings.spending) {
            if cap > 0. {
                peak = peak.max(used / cap * 100.);
                tooltip.push(tf!(
                    "{period} budget · ${used:.3} / ${cap:.2}",
                    "Ngân sách {period} · ${used:.3} / ${cap:.2}"
                ));
            }
        }
        let text = if labels.is_empty() || ui.available_width() < 300. {
            if peak >= 70. {
                tf!("Usage {:.0}%", "Hạn mức {:.0}%", peak)
            } else {
                t!("Usage", "Hạn mức").into()
            }
        } else {
            context::truncate(&labels.join("  ·  "), 42)
        };
        let tint = if peak >= 70. { color(peak) } else { SECONDARY };
        if ui
            .add(egui::Button::new(RichText::new(text).color(tint)).truncate())
            .on_hover_text(tf!(
                "Highest limit used per AI · Costs and budgets\n{}",
                "Hạn mức đã dùng cao nhất mỗi AI · Chi phí và ngân sách\n{}",
                tooltip.join("\n")
            ))
            .clicked()
        {
            self.desk.page = Some(Page::Usage);
        }
    }

    pub(super) fn usage_ui(&mut self, ui: &mut egui::Ui) {
        let now = chrono::Utc::now().timestamp();
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(30));
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading(t!("Account limits", "Hạn mức tài khoản"));
            ui.small(t!("Updates arrive while agents run. Refresh to ask the CLI or service directly.", "Nhận cập nhật trong lúc chạy. Làm mới để hỏi trực tiếp CLI hoặc dịch vụ."));
            for provider in self.engine.settings.providers() {
                ui.separator();
                if self.usage.account_row(ui, &self.engine, provider, now) {
                    let api = self.engine.settings.api(provider).cloned();
                    let exe = crate::protocol::executable();
                    let receiver = background(ui.ctx(), move || match api {
                        Some(api) => api.key_usage(),
                        None => crate::meter::query(provider, &exe),
                    });
                    self.usage.request = Some((provider, receiver));
                }
            }
            ui.add_space(16.);
            ui.heading(t!("Costs in NyxOS", "Chi phí trong NyxOS"));
            ui.small(
                t!("USD by the local date sent. ≈ includes estimates and may include turns covered by a subscription.", "USD theo ngày gửi tại máy. ≈ gồm ước tính, có thể bao gồm lượt dùng gói thuê bao."),
            );
            if self.usage.spending_ui(ui, &mut self.engine.settings) {
                self.engine.stats_revision += 1;
                self.engine.save_config();
                ui.ctx().request_repaint();
            }
            ui.add_space(14.);
            ui.heading(t!("Work efficiency", "Hiệu quả công việc"));
            self.usage.report(ui, &self.engine);
        });
    }
}

impl Monitor {
    fn account_row(
        &self,
        ui: &mut egui::Ui,
        engine: &Engine,
        provider: Provider,
        now: i64,
    ) -> bool {
        let label = provider.label();
        let active = engine
            .sessions
            .iter()
            .filter(|s| s.role.engine == provider && s.active().is_some())
            .count();
        let refreshable = Provider::BUILTINS.contains(&provider)
            || engine
                .settings
                .api(provider)
                .is_some_and(ApiProvider::is_openrouter);
        let mut refresh = false;
        ui.horizontal_wrapped(|ui| {
            ui.strong(label);
            ui.small(tf!("{active} running", "{active} đang chạy"));
            if let Some(t) = self.today.get(label) {
                ui.label(tf!(
                    "Today · {} net tokens · {}",
                    "Hôm nay · {} token ròng · {}",
                    t.net_label(),
                    t.money()
                ));
                if t.elapsed > 0 && t.measured == t.count {
                    let rate = t.output as f64 * 1000. / t.elapsed as f64;
                    ui.small(tf!("{rate:.1} output tokens/s", "{rate:.1} token ra/s"))
                        .on_hover_text(t!(
                            "Average over the whole turn, including time waiting for tools",
                            "Trung bình cả lượt, gồm thời gian chờ công cụ"
                        ));
                }
            }
            if self.request.as_ref().is_some_and(|(p, _)| *p == provider) {
                ui.spinner();
            } else if refreshable {
                refresh = ui
                    .add_enabled(
                        self.request.is_none(),
                        egui::Button::new(t!("Refresh", "Làm mới")),
                    )
                    .clicked();
            }
        });
        if let Some(snapshot) = engine.meters.get(label) {
            let age = (now - snapshot.at).max(0) / 60;
            let stale = if age >= 15 {
                t!(" · refresh needed", " · cần làm mới")
            } else {
                ""
            };
            ui.small(tf!(
                "Updated {age} minutes ago{stale}",
                "Cập nhật {age} phút trước{stale}"
            ));
            for w in &snapshot.windows {
                ui.horizontal_wrapped(|ui| {
                    ui.label(&w.name);
                    let tint = if w.current(now) { color(w.used) } else { MUTED };
                    ui.add(
                        egui::ProgressBar::new((w.used as f32 / 100.).min(1.))
                            .desired_width(148.)
                            .fill(tint)
                            .text(format!("{:.1}%", w.used)),
                    );
                    if w.reset.is_some() {
                        ui.small(reset_time(w.reset, now));
                    }
                    if now - w.at >= 900 {
                        ui.weak(t!("Out of date", "Đã cũ"));
                    }
                });
            }
            for credit in &snapshot.credits {
                if now - snapshot.credits_at >= 900 {
                    ui.weak(tf!("{credit} · out of date", "{credit} · đã cũ"));
                } else {
                    ui.label(credit);
                }
            }
        } else if refreshable {
            ui.small(t!("No limits received yet", "Chưa nhận hạn mức"));
        } else if !self.today.contains_key(label) {
            ui.small(t!("No data today", "Chưa có số liệu trong ngày"));
        }
        refresh
    }

    fn spending_ui(&mut self, ui: &mut egui::Ui, settings: &mut Settings) -> bool {
        let mut changed = false;
        let cfg = &mut settings.spending;
        for (label, total, limit) in [
            (t!("Daily", "Ngày"), &self.daily, &mut cfg.daily),
            (t!("Monthly", "Tháng"), &self.monthly, &mut cfg.monthly),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.strong(label);
                if total.priced == 0 {
                    ui.weak(tf!(
                        "No costs yet · {} turns",
                        "Chưa có chi phí · {} lượt",
                        total.count
                    ));
                } else {
                    ui.label(tf!(
                        "Reported ${:.4} · Estimated ${:.4} · {}/{} turns",
                        "Đã báo ${:.4} · Ước tính ${:.4} · {}/{} lượt",
                        total.reported,
                        total.estimated,
                        total.priced,
                        total.count
                    ));
                }
                ui.label(t!("Budget", "Ngân sách"));
                let input = ui.add(
                    egui::DragValue::new(limit)
                        .prefix("$")
                        .speed(0.1)
                        .range(0.0..=1e8),
                );
                changed |= input.drag_stopped()
                    || input.lost_focus()
                    || (input.changed() && !input.dragged());
                if *limit > 0. && total.priced > 0 {
                    let p = total.amount() / *limit * 100.;
                    ui.colored_label(color(p), format!("{p:.1}%"));
                }
            });
        }
        ui.small(t!("Set 0 to turn a budget off. Alerts appear at 70%, 85%, 95% and 100% of turns with a price.", "Đặt 0 để tắt ngân sách. Cảnh báo ở 70%, 85%, 95% và 100% trên các lượt có giá."));
        ui.collapsing(
            t!(
                "Estimated prices by model · USD / million tokens",
                "Đơn giá ước tính theo model · USD / triệu token"
            ),
            |ui| {
                let mut options = Provider::BUILTINS.to_vec();
                for provider in settings
                    .roles
                    .iter()
                    .map(|r| r.engine)
                    .chain(settings.apis.iter().map(|a| Provider::Api(a.id)))
                    .chain(settings.connectors.iter().map(|c| Provider::Plugin(c.id)))
                {
                    if !options.contains(&provider) {
                        options.push(provider);
                    }
                }
                let previous = self.provider;
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("provider")
                        .selected_text(self.provider.label())
                        .show_ui(ui, |ui| {
                            for p in options {
                                ui.selectable_value(&mut self.provider, p, p.label());
                            }
                        });
                    let edited = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.model)
                                .desired_width(185.)
                                .hint_text(t!("Model ID", "ID model")),
                        )
                        .changed();
                    let key = format!("{}/{}", self.provider.label(), self.model.trim());
                    if edited || previous != self.provider {
                        self.rates = cfg.prices.get(&key).copied().unwrap_or_default();
                    }
                    for (value, label) in
                        self.rates
                            .iter_mut()
                            .zip([t!("Input", "Vào"), "Cache", t!("Output", "Ra")])
                    {
                        ui.label(label);
                        ui.add(
                            egui::DragValue::new(value)
                                .range(0.0..=1e7)
                                .speed(0.01)
                                .max_decimals(5),
                        );
                    }
                    if ui
                        .add_enabled(
                            api_model_id(self.model.trim()),
                            primary(t!("Save price", "Lưu giá")),
                        )
                        .clicked()
                    {
                        cfg.prices.insert(key.clone(), self.rates);
                        changed = true;
                    }
                    if cfg.prices.contains_key(&key)
                        && ui.button(t!("Delete price", "Xóa giá")).clicked()
                    {
                        cfg.prices.remove(&key);
                        changed = true;
                    }
                });
                for (key, [input, cache, output]) in &cfg.prices {
                    ui.small(format!("{key}   ·   {input} / {cache} / {output}"));
                }
            },
        );
        changed
    }

    fn report(&mut self, ui: &mut egui::Ui, e: &Engine) {
        ui.horizontal_wrapped(|ui| {
            for (n, label) in [
                "Agent",
                t!("Session", "Phiên"),
                t!("Project", "Dự án"),
                t!("Workflow", "Quy trình"),
                "Model",
                t!("Provider", "Nhà cung cấp"),
            ]
            .iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.group, n, *label);
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (n, label) in [
                t!("All", "Tất cả"),
                t!("Today", "Hôm nay"),
                t!("This month", "Tháng này"),
            ]
            .iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.period, n, *label);
            }
        });
        let today = Local::now().date_naive();
        let report_key = (e.stats_revision, today, self.group, self.period);
        if self.report_key != Some(report_key) {
            if self
                .report_key
                .is_some_and(|(_, _, group, period)| group != self.group || period != self.period)
            {
                self.page = 0;
            }
            self.report_key = Some(report_key);
            self.groups.clear();
            for session in &e.sessions {
                let provider = session.role.engine.label();
                for t in &session.turns {
                    if t.status.live() || t.status == Status::Queued {
                        continue;
                    }
                    if self.period != 0 {
                        let Some(dt) = chrono::DateTime::from_timestamp_millis(t.at) else {
                            continue;
                        };
                        let d = dt.with_timezone(&Local).date_naive();
                        if d.year() != today.year()
                            || d.month() != today.month()
                            || (self.period == 1 && d != today)
                        {
                            continue;
                        }
                    }
                    let key = match self.group {
                        0 => format!("{} · {provider}", session.role.display_name()),
                        1 => format!("#{} · {}", session.id, session.display()),
                        2 => session.project().display().to_string(),
                        3 => {
                            let Some((stamp, name)) = &t.workflow else {
                                continue;
                            };
                            format!("{name} · #{stamp}")
                        }
                        4 => format!("{provider} · {}", t.model),
                        _ => provider.into(),
                    };
                    self.groups
                        .entry(key)
                        .or_default()
                        .add(t, cost_for(session, t, &e.settings.spending));
                }
            }
        }
        if self.groups.is_empty() {
            ui.weak(t!(
                "No finished turns in this period.",
                "Chưa có lượt hoàn tất trong khoảng này."
            ));
            return;
        }
        ui.small(t!("Passed = finished and passed any required test. Cost per passed turn includes failed attempts and only appears when all data is available.", "Đạt = hoàn tất và vượt kiểm thử bắt buộc. Chi phí / lượt đạt gồm cả lần thử thất bại, chỉ hiện khi đủ dữ liệu."));
        const PAGE_SIZE: usize = 50;
        let pages = self.groups.len().div_ceil(PAGE_SIZE);
        self.page = self.page.min(pages - 1);
        if pages > 1 {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(self.page > 0, egui::Button::new(t!("Previous", "Trước")))
                    .clicked()
                {
                    self.page -= 1;
                }
                ui.label(format!("{} / {pages}", self.page + 1));
                if ui
                    .add_enabled(self.page + 1 < pages, egui::Button::new(t!("Next", "Sau")))
                    .clicked()
                {
                    self.page += 1;
                }
            });
        }
        egui::ScrollArea::horizontal().show(ui, |ui| {
            egui::Grid::new("spending")
                .striped(true)
                .spacing([18., 8.])
                .show(ui, |ui| {
                    for title in [
                        t!("Group", "Nhóm"),
                        t!("Passed / turns", "Đạt / lượt"),
                        t!("Net tokens", "Token ròng"),
                        t!("Reported", "Đã báo"),
                        t!("Estimated", "Ước tính"),
                        t!("Priced", "Có giá"),
                        t!("USD / passed", "USD / đạt"),
                        t!("Total seconds", "Tổng giây"),
                    ] {
                        ui.strong(title);
                    }
                    ui.end_row();
                    for (key, g) in self
                        .groups
                        .iter()
                        .skip(self.page * PAGE_SIZE)
                        .take(PAGE_SIZE)
                    {
                        ui.add_sized([200., 22.], egui::Label::new(key).truncate())
                            .on_hover_text(key);
                        ui.label(format!("{} / {}", g.success, g.count));
                        ui.label(g.net_label());
                        for amount in [g.reported, g.estimated] {
                            ui.label(if g.priced == 0 {
                                "—".into()
                            } else {
                                format!("{amount:.4}")
                            });
                        }
                        ui.label(format!("{}/{}", g.priced, g.count));
                        ui.label(if g.priced == g.count && g.success > 0 {
                            let marker = if g.estimated > 0. { "≈" } else { "" };
                            format!("{marker}{:.4}", g.amount() / g.success as f64)
                        } else {
                            "—".into()
                        });
                        ui.label(format!("{:.1}", g.elapsed as f64 / 1000.));
                        ui.end_row();
                    }
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::Usage;
    #[test]
    fn workflow_warning_checks_only_relevant_roles_and_the_local_budget() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut engine = Engine::open(temp.path().join("data"), PathBuf::from("unused"))?;
        let role = engine.settings.roles[0].clone();
        let provider = role.engine.label().to_owned();
        let flow = crate::flows::Flow {
            name: "demo".into(),
            steps: vec![
                crate::flows::Step {
                    role: role.name.clone(),
                    action: "test".into(),
                    write: false,
                    parallel: false
                };
                2
            ],
        };
        let meter = Snapshot::codex(&serde_json::json!({"primary":{"usedPercent":85}})).unwrap();
        engine.meters.insert(provider.clone(), meter.clone());
        engine.meters.insert("unrelated".into(), meter);
        let mut monitor = Monitor::default();
        engine.settings.spending.daily = 1.;
        let mut t = Turn::new("task".into(), vec![], &role);
        t.status = Status::Done;
        t.cost = Some(Cost {
            usd: 0.98,
            estimated: false,
        });
        let id = engine.create(None, role, None)?;
        let index = engine.index(id).unwrap();
        engine.sessions[index].turns.push(t);
        monitor.refresh(&engine, Local::now().date_naive());
        let alerts = monitor.warnings_for(&engine, &flow);
        assert_eq!(alerts.len(), 2);
        assert!(alerts[0].contains(&provider) && alerts[0].contains("85%"));
        assert!(alerts[1].contains(t!("budget", "Ngân sách")));
        assert_eq!(
            monitor.warnings(&engine)[t!("Budget · Daily", "Ngân sách · Ngày")],
            95
        );
        Ok(())
    }

    #[test]
    fn alert_boundaries_and_pricing() {
        assert_eq!(
            [69.9, 70., 84.9, 85., 94.9, 95., 102.].map(warning),
            [0, 70, 70, 85, 85, 95, 100]
        );
        let mut cfg = Spending::default();
        let role = roster()[0].clone();
        let mut t = Turn::new("task".into(), vec![], &role);
        t.usage = Some(Usage {
            input: 1_000_000,
            cached: 500_000,
            output: 100_000,
        });
        let provider = role.engine.label();
        assert!(cfg.estimate(provider, &t).is_none());
        cfg.prices
            .insert(format!("{provider}/{}", t.model), [2., 0.5, 5.]);
        let price = cfg.estimate(provider, &t).unwrap();
        assert!(price.estimated);
        assert_eq!(price.usd, 1.75);
        let mut totals = Totals::default();
        t.status = Status::Failed;
        totals.add(&t, Some(price));
        t.status = Status::Done;
        totals.add(
            &t,
            Some(Cost {
                usd: 0.25,
                estimated: false,
            }),
        );
        assert_eq!(
            (totals.success, totals.count, totals.tokens),
            (1, 2, 1_200_000)
        );
        assert_eq!(totals.amount(), 2.);
        assert!(Cost::parse(&serde_json::json!(-1), false).is_none());
    }
}
