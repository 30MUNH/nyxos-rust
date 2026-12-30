//! Account snapshots are kept in memory only. A turn's cost is stored with that turn.
use crate::{model::Provider, process::Process};
use anyhow::{Result, ensure};
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Window {
    pub at: i64,
    pub name: String,
    pub used: f64,
    pub reset: Option<i64>,
}
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub windows: Vec<Window>,
    pub credits: Vec<String>,
    pub credits_at: i64,
    pub at: i64,
    partial: bool,
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite() && *n >= 0.)
}

fn reset(v: &Value) -> Option<i64> {
    if let Some(t) = v.as_i64() {
        return Some(if t > 10_000_000_000 { t / 1000 } else { t });
    }
    chrono::DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|t| t.timestamp())
}

fn label(name: &str) -> String {
    match name {
        "five_hour" | "session" => t!("5 hours", "5 giờ").into(),
        "seven_day" => t!("7 days", "7 ngày").into(),
        _ => crate::context::truncate(name, 65),
    }
}

impl Window {
    pub fn current(&self, now: i64) -> bool {
        now - self.at < 900 && self.reset.is_none_or(|t| t > now)
    }
}

impl Snapshot {
    fn finish(mut self) -> Option<Self> {
        self.at = chrono::Utc::now().timestamp();
        self.credits_at = self.at;
        for window in &mut self.windows {
            window.at = self.at;
        }
        (!self.windows.is_empty() || !self.credits.is_empty()).then_some(self)
    }
    fn add(&mut self, name: String, used: Option<f64>, reset: Option<i64>) {
        if let Some(used) = used.filter(|p| p.is_finite() && *p >= 0.) {
            self.windows.push(Window {
                name,
                used,
                reset,
                at: 0,
            });
        }
    }
    pub fn codex(data: &Value) -> Option<Self> {
        let mut view = Self::default();
        let mut limits = vec![];
        if let Some(all) = data["rateLimitsByLimitId"].as_object() {
            limits.extend(all.values().filter(|v| v.is_object()).take(32));
        }
        if limits.is_empty() {
            limits.push(data.get("rateLimits").unwrap_or(data));
            view.partial = data.get("rateLimitsByLimitId").is_none();
        }
        for limit in limits {
            let tag = limit["limitName"]
                .as_str()
                .or_else(|| limit["limitId"].as_str())
                .unwrap_or("codex");
            for (key, fallback) in [
                ("primary", t!("Primary", "Chính")),
                ("secondary", t!("Secondary", "Phụ")),
            ] {
                let window = &limit[key];
                let duration = match window["windowDurationMins"].as_u64() {
                    Some(m) if m > 0 && m % 1440 == 0 => tf!("{} days", "{} ngày", m / 1440),
                    Some(m) if m > 0 && m % 60 == 0 => tf!("{} hours", "{} giờ", m / 60),
                    Some(m) if m > 0 => tf!("{m} minutes", "{m} phút"),
                    _ => fallback.into(),
                };
                let name = if tag.eq_ignore_ascii_case("codex") {
                    duration
                } else {
                    format!("{} · {duration}", crate::context::truncate(tag, 40))
                };
                view.add(
                    name,
                    number(&window["usedPercent"]),
                    reset(&window["resetsAt"]),
                );
            }
            let credit = &limit["credits"];
            if credit["unlimited"] == true {
                view.credits
                    .push(t!("Unlimited credit", "Credit không giới hạn").into());
            } else if let Some(balance) = number(&credit["balance"]) {
                view.credits
                    .push(tf!("{balance} credit left", "Còn {balance} credit"));
            }
        }
        view.credits.dedup();
        view.finish()
    }

    pub fn claude(row: &Value) -> Option<Self> {
        let mut view = Self::default();
        let data = row.get("usage_report").unwrap_or(row);
        let rates = &data["rate_limits"];
        for limit in rates["limits"].as_array().into_iter().flatten().take(32) {
            if limit["is_active"] == false {
                continue;
            }
            let kind = limit["kind"].as_str().unwrap_or(t!("Limit", "Hạn mức"));
            let mut name = label(kind);
            for key in ["model", "surface"] {
                if let Some(scope) = limit["scope"][key]["display_name"].as_str() {
                    name.push_str(&format!(" · {}", crate::context::truncate(scope, 48)));
                }
            }
            view.add(name, number(&limit["percent"]), reset(&limit["resets_at"]));
        }
        for key in ["five_hour", "seven_day", "spend_limit"] {
            let limit = &rates[key];
            view.add(
                label(key),
                number(&limit["used_percentage"]),
                reset(&limit["resets_at"]),
            );
        }
        let extra = &rates["extra_usage"];
        if extra["is_enabled"] == true
            && let Some(used) = number(&extra["used_credits"])
        {
            let currency = extra["currency"].as_str().unwrap_or("USD");
            let cap = number(&extra["monthly_limit"]).filter(|v| *v > 0.);
            if let Some(amount) = cap {
                view.add(
                    t!("Extra spending", "Chi thêm").into(),
                    Some(used / amount * 100.),
                    None,
                );
            }
            if currency.eq_ignore_ascii_case("USD") {
                view.credits.push(tf!(
                    "Extra used ${:.2}{}",
                    "Đã dùng thêm ${:.2}{}",
                    used / 100.,
                    cap.map(|c| format!(" / ${:.2}", c / 100.))
                        .unwrap_or_default()
                ));
            } else {
                view.credits.push(tf!(
                    "Used {used} smallest units of {}",
                    "Đã dùng {used} đơn vị nhỏ nhất của {}",
                    crate::context::truncate(currency, 8)
                ));
            }
        }
        if let Some(info) = row.get("rate_limit_info") {
            view.partial = true;
            let name = info["rateLimitType"]
                .as_str()
                .or_else(|| info["rate_limit_type"].as_str())
                .unwrap_or(t!("Limit", "Hạn mức"));
            view.add(
                label(name),
                number(&info["utilization"]).map(|v| v * 100.),
                reset(&info["resetsAt"]).or_else(|| reset(&info["resets_at"])),
            );
        }
        view.finish()
    }

    pub fn openrouter(data: &Value) -> Option<Self> {
        let mut view = Self::default();
        let key = &data["data"];
        for (field, title) in [
            ("usage_daily", t!("Today UTC", "Hôm nay UTC")),
            ("usage_monthly", t!("This month UTC", "Tháng UTC")),
            ("usage", t!("Total", "Tổng")),
            ("limit_remaining", t!("Remaining", "Còn lại")),
        ] {
            if let Some(amount) = number(&key[field]) {
                view.credits.push(format!("{title} ${amount:.4}"));
            }
        }
        if let Some(max) = number(&key["limit"]).filter(|n| *n > 0.)
            && let Some(left) = number(&key["limit_remaining"])
        {
            view.add(
                t!("Key limit", "Giới hạn key").into(),
                Some(((max - left) / max * 100.).max(0.)),
                None,
            );
        }
        view.finish()
    }
    pub fn merge(&mut self, mut new: Self) {
        if new.partial {
            self.windows.retain(|old| {
                old.current(new.at) && !new.windows.iter().any(|w| w.name == old.name)
            });
            self.windows.append(&mut new.windows);
            if !new.credits.is_empty() {
                self.credits_at = new.at;
                self.credits = new.credits;
            }
            self.at = new.at;
        } else {
            *self = new;
        }
    }
    pub fn peak(&self, now: i64) -> Option<&Window> {
        self.windows
            .iter()
            .filter(|w| w.current(now))
            .max_by(|a, b| a.used.total_cmp(&b.used))
    }
}

pub fn query(provider: Provider, exe: &std::path::Path) -> Result<Snapshot> {
    read_meter(provider, exe).map_err(|e| crate::access::explain(e, provider, ""))
}
fn read_meter(provider: Provider, exe: &std::path::Path) -> Result<Snapshot> {
    let scratch = tempfile::tempdir()?;
    let codex = provider == Provider::Codex;
    let mut child = if codex {
        let mut p = Process::new(exe, &["app-server".into()], scratch.path())?;
        p.send(&crate::protocol::init())?;
        p
    } else {
        ensure!(
            provider == Provider::Claude,
            t!("Choose a supported CLI", "Chọn CLI được hỗ trợ")
        );
        let args = [
            "-p",
            "/usage",
            "--verbose",
            "--output-format",
            "stream-json",
            "--no-session-persistence",
            "--tools",
            "",
        ]
        .map(String::from);
        let mut p = Process::new(&crate::process::claude(), &args, scratch.path())?;
        p.prompt("")?;
        p
    };
    let start = Instant::now();
    loop {
        ensure!(
            start.elapsed() < Duration::from_secs(15),
            t!("Reading the limits timed out", "Hết giờ đọc hạn mức")
        );
        let Some(row) = child.read(100)? else {
            continue;
        };
        if !codex {
            crate::access::claude(&row)?;
        }
        if codex {
            if row.get("method").is_some() {
                continue;
            }
            crate::access::check(&row["error"])?;
            ensure!(
                row.get("error").is_none(),
                t!(
                    "Codex has not provided limits for this account",
                    "Codex chưa cung cấp hạn mức cho tài khoản này"
                )
            );
            if row["id"] == 1 {
                child.send(&crate::protocol::initialized())?;
                child.send(
                    &serde_json::json!({"id":2,"method":"account/rateLimits/read","params":{}}),
                )?;
            } else if row["id"] == 2 {
                return Snapshot::codex(&row["result"]).ok_or_else(|| {
                    anyhow::anyhow!(t!("Codex limits are missing", "Thiếu hạn mức Codex"))
                });
            }
        } else if let Some(snapshot) = Snapshot::claude(&row)
            && !snapshot.partial
        {
            return Ok(snapshot);
        } else if row["type"] == "result" {
            anyhow::bail!(t!(
                "Claude did not return usage_report. Check your plan and CLI version.",
                "Claude chưa trả usage_report. Kiểm tra gói và phiên bản CLI."
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn partial_updates_leave_other_windows_at_their_original_age() {
        let mut meter = Snapshot::claude(&json!({"rate_limits":{"limits":[
            {"kind":"five_hour","percent":11},
            {"kind":"seven_day","percent":95},
            {"kind":"unused","percent":99,"is_active":false}
        ]}}))
        .unwrap();
        assert_eq!(meter.windows.len(), 2);
        let now = meter.at;
        assert!(meter.peak(now + 900).is_none());
        meter.windows[1].at -= 899;
        let live=Snapshot::claude(&json!({"rate_limit_info":{"rateLimitType":"five_hour","utilization":0.74,"resetsAt":(now+120)*1000}})).unwrap();
        meter.merge(live);
        assert_eq!(meter.peak(now + 1).unwrap().used, 74.);
        assert!(meter.peak(now + 120).is_none());
        assert!(Snapshot::claude(&json!({"rate_limit_info":{"status":"allowed"}})).is_none());
        assert!(Snapshot::codex(&json!({"rateLimits":{}})).is_none());
    }

    #[test]
    fn provider_balances_are_separate_from_session_costs() {
        let meter = Snapshot::openrouter(&json!({"data":{
            "limit":20,"limit_remaining":5,"usage_daily":0.5,"usage_monthly":3.25,"usage":15
        }}))
        .unwrap();
        assert_eq!(meter.windows[0].used, 75.);
        assert_eq!(meter.credits.len(), 4);
        assert!(meter.credits[1].contains("$3.2500"));
        assert!(Snapshot::openrouter(&json!({"data":{"limit":null}})).is_none());
        let meter = Snapshot::codex(&json!({"rateLimitsByLimitId":{
            "base":{"limitId":"codex","primary":{"usedPercent":41}},
            "extra":{"limitName":"Review","primary":{"usedPercent":99,"resetsAt":1}}
        }}))
        .unwrap();
        assert_eq!(meter.windows.len(), 2);
        assert_eq!(meter.peak(meter.at).unwrap().used, 41.);
    }
}
