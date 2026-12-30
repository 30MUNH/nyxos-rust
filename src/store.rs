use crate::model::{Session, Settings, Status};
use crate::platform;
use anyhow::{Context, Result, ensure};
use serde::de::DeserializeOwned;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    fs::{self, File},
    io::BufReader,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[cfg(not(feature = "packaged"))]
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
// Keep existing in-tree desktop profiles, but never write fresh profiles to the build path.
pub fn default_dir() -> &'static Path {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        #[cfg(not(feature = "packaged"))]
        {
            let legacy = root().join("data");
            if std::env::current_exe().is_ok_and(|p| p.starts_with(root().join("target")))
                && (legacy.join("settings.json").is_file() || legacy.join("sessions").is_dir())
            {
                return legacy;
            }
        }
        platform::data_dir()
    })
}
pub fn private_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    ensure!(
        !platform::is_link(dir) && dir.is_dir(),
        t!(
            "The data folder is not valid",
            "Thư mục dữ liệu không hợp lệ"
        )
    );
    #[cfg(unix)]
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    Ok(())
}
pub(crate) fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    serde_json::from_reader(BufReader::new(platform::open_file(path, false)?))
        .with_context(|| tf!("Read {}", "Đọc {}", path.display()))
}
pub fn atomic(path: &Path, data: &[u8]) -> Result<()> {
    let mut temp = NamedTempFile::new_in(
        path.parent()
            .context(t!("The folder is missing", "Thiếu thư mục"))?,
    )?;
    temp.write_all(data)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}
pub struct Store {
    pub dir: PathBuf,
    lock: File,
}
impl Drop for Store {
    fn drop(&mut self) {
        // Close-on-exec alone can leave the lock held briefly by a concurrent fork.
        let _ = self.lock.unlock();
    }
}
impl Store {
    pub fn open(dir: PathBuf) -> Result<Self> {
        private_dir(&dir)?;
        let lock = platform::open_file(&dir.join("instance.lock"), true)?;
        lock.try_lock().context(t!(
            "NyxOS Rust is already using this data folder",
            "NyxOS Rust đang dùng thư mục dữ liệu này"
        ))?;
        for sub in ["sessions", "files", "scratch"] {
            private_dir(&dir.join(sub))?;
        }
        Ok(Self {
            dir: platform::canonicalize(&dir)?,
            lock,
        })
    }
    pub fn scratch(&self, id: u64) -> Result<PathBuf> {
        let path = self.dir.join("scratch").join(id.to_string());
        private_dir(&path)?;
        Ok(path)
    }
    pub fn cwd(&self, path: &Path) -> Result<PathBuf> {
        let cwd = platform::canonicalize(path).context(t!(
            "The project folder was not found",
            "Không tìm thấy thư mục dự án"
        ))?;
        let user = std::env::home_dir()
            .context(t!("The home folder is missing", "Thiếu thư mục người dùng"))?;
        let legacy = [
            "van-phong-AI",
            ".local/share/agent-dashboard",
            ".config/agent-dashboard",
            ".local/state/agent-dashboard",
        ];
        ensure!(
            cwd.is_dir()
                && legacy.iter().all(|dir| {
                    let target = user.join(dir);
                    let target = platform::canonicalize(&target).unwrap_or(target);
                    !cwd.starts_with(&target) && !target.starts_with(&cwd)
                }),
            t!(
                "The folder is the same as, or contains, the original NyxOS",
                "Thư mục trùng hoặc bao gồm NyxOS gốc"
            )
        );
        ensure!(
            cwd.starts_with(self.dir.join("scratch"))
                || cwd.starts_with(self.dir.join("imported/scratch"))
                || !(cwd.starts_with(&self.dir) || self.dir.starts_with(&cwd)),
            t!(
                "Choose a folder outside the app's data area",
                "Chọn thư mục ngoài vùng dữ liệu ứng dụng"
            )
        );
        Ok(cwd)
    }
    pub fn settings(&self) -> Result<Settings> {
        let file = self.dir.join("settings.json");
        if !file.exists() {
            return Ok(Settings {
                setup_pending: true,
                ..Settings::default()
            });
        }
        let cfg: Settings = read(&file)?;
        ensure!(
            cfg.roles
                .first()
                .is_some_and(|r| r.name == crate::model::DIRECT)
                && cfg.roles.iter().chain(&cfg.disabled).all(|r| r.valid()),
            t!(
                "The team configuration is not valid",
                "Cấu hình đội không hợp lệ"
            )
        );
        Ok(cfg)
    }
    pub fn save_settings(&self, cfg: &Settings) -> Result<()> {
        atomic(
            &self.dir.join("settings.json"),
            &serde_json::to_vec_pretty(cfg)?,
        )
    }
    pub fn save(&self, s: &Session) -> Result<()> {
        atomic(
            &self.dir.join(format!("sessions/{}.json", s.id)),
            &serde_json::to_vec(s)?,
        )
    }
    pub fn load(&self) -> Result<(Vec<Session>, Vec<String>)> {
        let mut items = vec![];
        let mut warnings = vec![];
        for file in fs::read_dir(self.dir.join("sessions"))? {
            let path = file?.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let mut s = match read::<Session>(&path) {
                Ok(s) if path.ends_with(format!("{}.json", s.id)) && s.role.valid() => s,
                _ => {
                    warnings.push(tf!(
                        "Session {} could not be read",
                        "Lỗi đọc phiên {}",
                        path.display()
                    ));
                    continue;
                }
            };
            // A crash or restart must never replay outstanding commands automatically.
            let held = s.paused || s.blocked().is_some();
            for turn in &mut s.turns {
                if turn.status.live() || (!held && turn.status == Status::Queued) {
                    turn.status = Status::Stopped;
                    turn.interrupted = true;
                }
            }
            items.push(s);
        }
        items.sort_by_key(|s| std::cmp::Reverse(s.updated));
        Ok((items, warnings))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_reopens_even_if_a_child_still_holds_a_descriptor() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("data");
        let store = Store::open(path.clone())?;
        // Simulate the brief period between a concurrent fork and exec.
        let inherited = store.lock.try_clone()?;
        assert!(Store::open(path.clone()).is_err());
        drop(store);
        let reopened = Store::open(path.clone())?;
        drop(inherited);
        assert!(Store::open(path).is_err());
        drop(reopened);
        Ok(())
    }
}
