use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Concurrency {
    #[default]
    Auto,
    Performance,
    /// None lets the entire read-only group run together.
    Custom(Option<usize>),
}

#[cfg(not(any(windows, target_os = "macos")))]
use std::fs;
#[cfg(any(test, not(any(windows, target_os = "macos"))))]
#[derive(Clone, Copy)]
struct Cpu {
    idle: u64,
    total: u64,
}

#[cfg(any(test, not(any(windows, target_os = "macos"))))]
impl Cpu {
    fn parse(line: &str) -> Option<Self> {
        let mut fields = line.split_ascii_whitespace();
        if fields.next()? != "cpu" {
            return None;
        }
        // Guest time is already included in the user and nice counters.
        let mut ticks = [0u64; 8];
        for value in &mut ticks {
            *value = fields.next()?.parse().ok()?;
        }
        Some(Self {
            idle: ticks[3] + ticks[4],
            total: ticks.iter().sum(),
        })
    }

    fn free_cores(self, previous: Self, cores: usize) -> Option<f64> {
        let total = self.total.checked_sub(previous.total)?;
        let idle = self.idle.checked_sub(previous.idle)?;
        (total > 0 && idle <= total).then_some(cores as f64 * idle as f64 / total as f64)
    }
}

#[derive(Clone, Copy)]
struct Resources {
    total_mib: usize,
    available_mib: usize,
    free_cores: f64,
}

#[cfg(not(any(windows, target_os = "macos")))]
impl Resources {
    fn read(cpu: Option<Cpu>, previous: Option<Cpu>) -> Option<Self> {
        let mem = fs::read_to_string("/proc/meminfo").ok()?;
        let mib = |name: &str| {
            let field = mem.lines().find_map(|line| line.strip_prefix(name))?;
            Some(
                field
                    .split_ascii_whitespace()
                    .next()?
                    .parse::<usize>()
                    .ok()?
                    / 1024,
            )
        };
        let cores = std::thread::available_parallelism().ok()?.get();
        let free_cores = cpu
            .zip(previous)
            .and_then(|(now, old)| now.free_cores(old, cores))
            .or_else(|| {
                // A cold launch has no pair of CPU samples yet.
                let load = fs::read_to_string("/proc/loadavg").ok()?;
                let busy = load.split_ascii_whitespace().next()?.parse::<f64>().ok()?;
                Some((cores as f64 - busy).clamp(0.0, cores as f64))
            })?;
        Some(Self {
            total_mib: mib("MemTotal:")?,
            available_mib: mib("MemAvailable:")?,
            free_cores,
        })
    }
}

impl Concurrency {
    fn limit(self, resources: Option<Resources>) -> usize {
        // The local CLI RSS samples were around 530 MiB. Leave extra room
        // for tools, plus a separate reserve for the desktop.
        let (reserve_divisor, minimum_reserve, per_agent, cores_per_agent) = match self {
            Self::Auto => (5, 2048, 768, 2.0),
            Self::Performance => (10, 1024, 640, 1.0),
            Self::Custom(limit) => return limit.unwrap_or(usize::MAX).max(1),
        };
        let Some(r) = resources else { return 1 };
        let reserve = (r.total_mib / reserve_divisor)
            .max(minimum_reserve)
            .min(r.total_mib / 2);
        let ram_slots = r.available_mib.saturating_sub(reserve) / per_agent;
        let cpu_slots = (r.free_cores / cores_per_agent).floor() as usize;
        ram_slots.min(cpu_slots.max(1))
    }
}

#[derive(Default)]
pub(crate) struct Monitor {
    last_read: Option<Instant>,
    #[cfg(not(any(windows, target_os = "macos")))]
    cpu: Option<Cpu>,
    #[cfg(any(windows, target_os = "macos"))]
    system: sysinfo::System,
    resources: Option<Resources>,
}

impl Monitor {
    pub fn limit(&mut self, mode: Concurrency) -> usize {
        if matches!(mode, Concurrency::Custom(_)) {
            return mode.limit(None);
        }
        if self
            .last_read
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            #[cfg(not(any(windows, target_os = "macos")))]
            {
                let cpu = fs::read_to_string("/proc/stat")
                    .ok()
                    .and_then(|s| Cpu::parse(&s));
                self.resources = Resources::read(cpu, self.cpu);
                self.cpu = cpu;
            }
            #[cfg(any(windows, target_os = "macos"))]
            {
                self.system
                    .refresh_memory_specifics(sysinfo::MemoryRefreshKind::nothing().with_ram());
                self.system.refresh_cpu_usage();
                let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
                let busy = self.system.global_cpu_usage().clamp(0., 100.) as f64 / 100.;
                let total_mib = (self.system.total_memory() >> 20) as usize;
                self.resources = (total_mib > 0).then_some(Resources {
                    total_mib,
                    available_mib: (self.system.available_memory() >> 20) as usize,
                    free_cores: cores as f64 * (1. - busy),
                });
            }
            self.last_read = Some(Instant::now());
        }
        mode.limit(self.resources)
    }

    pub fn unavailable(&self) -> bool {
        self.resources.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_settings_default_to_auto_and_modes_round_trip() {
        let mut settings: crate::model::Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.concurrency, Concurrency::Auto);
        for mode in [
            Concurrency::Auto,
            Concurrency::Performance,
            Concurrency::Custom(Some(16)),
            Concurrency::Custom(None),
        ] {
            settings.concurrency = mode;
            let saved = serde_json::to_string(&settings).unwrap();
            let loaded: crate::model::Settings = serde_json::from_str(&saved).unwrap();
            assert_eq!(loaded.concurrency, mode);
        }
    }

    #[test]
    fn cpu_uses_counter_deltas_and_ignores_guest_time() {
        let start = Cpu::parse("cpu 20 0 0 80 0 0 0 0 20 0").unwrap();
        let end = Cpu::parse("cpu 40 0 0 155 5 0 0 0 30 0").unwrap();
        assert_eq!(end.free_cores(start, 10), Some(8.0));
        assert!(start.free_cores(end, 10).is_none());
        assert!(end.free_cores(end, 10).is_none());
    }

    #[test]
    fn adaptive_capacity_tracks_ram_cpu_and_missing_data() {
        let mut r = Resources {
            total_mib: 16 * 1024,
            available_mib: 12 * 1024,
            free_cores: 12.0,
        };
        assert_eq!(Concurrency::Auto.limit(Some(r)), 6);
        assert_eq!(Concurrency::Performance.limit(Some(r)), 12);
        r.free_cores = 2.5;
        assert_eq!(Concurrency::Auto.limit(Some(r)), 1);
        assert_eq!(Concurrency::Performance.limit(Some(r)), 2);
        r.free_cores = 12.0;
        r.available_mib = 5 * 1024;
        assert_eq!(Concurrency::Auto.limit(Some(r)), 2);
        assert_eq!(Concurrency::Performance.limit(Some(r)), 5);
        r.available_mib = 1400;
        assert_eq!(Concurrency::Auto.limit(Some(r)), 0);
        assert_eq!(Concurrency::Performance.limit(Some(r)), 0);
        assert_eq!(Concurrency::Auto.limit(None), 1);
        assert_eq!(Concurrency::Custom(None).limit(Some(r)), usize::MAX);
        for limit in [2, 4, 8, 16] {
            assert_eq!(Concurrency::Custom(Some(limit)).limit(None), limit);
        }
    }
}
