//! Owner-only profiles are loaded separately. Only an inert role reference enters a session.
use crate::{
    context,
    model::{Provider, Role, Session, Settings, Status},
    store,
};
use anyhow::{Context, Result, ensure};
use regex::Regex;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

#[derive(Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Profile {
    role: Role,
    projects: Vec<PathBuf>,
    #[serde(default)]
    scratch: bool,
    server: String,
    command: PathBuf,
    #[serde(default)]
    args: Vec<String>,
    tools: Vec<String>,
    #[serde(default)]
    shared_server: Option<String>,
}

struct Entry {
    path: PathBuf,
    profile: Profile,
}
#[derive(Default)]
pub(crate) struct Registry(BTreeMap<String, Entry>);

#[cfg(windows)]
fn owned(_: &Path) -> Result<fs::Metadata> {
    anyhow::bail!(t!(
        "Private profiles need a Unix ownership check",
        "Hồ sơ riêng cần kiểm tra quyền sở hữu Unix"
    ))
}

#[cfg(unix)]
fn owned(path: &Path) -> Result<fs::Metadata> {
    use std::os::unix::fs::MetadataExt;
    let m = path.symlink_metadata()?;
    // SAFETY: geteuid has no preconditions and does not access process memory.
    ensure!(
        !m.is_symlink() && m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0,
        t!(
            "A 700 folder and 600 files owned by the current user are needed",
            "Cần thư mục 700 và tệp 600 thuộc người dùng hiện tại"
        )
    );
    Ok(m)
}

fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}

impl Profile {
    fn read(path: &Path) -> Result<Self> {
        let meta = owned(path)?;
        ensure!(
            meta.is_file() && meta.len() <= 65536,
            t!("The profile file is not valid", "Tệp hồ sơ không hợp lệ")
        );
        let mut profile: Self = store::read(path)?;
        let role = &mut profile.role;
        role.private = true;
        ensure!(
            role.valid()
                && role.engine == Provider::Codex
                && role.read_only
                && !role.auto_model
                && !role.model.is_empty()
                && !role.instructions.trim().is_empty()
                && role.seat < 64
                && !matches!(
                    role.name.as_str(),
                    "claude" | "lead" | "deputy-lead" | crate::model::DIRECT
                )
                && !role.name.starts_with("ai-"),
            t!(
                "Check the read-only private agent configuration",
                "Kiểm tra cấu hình agent riêng chỉ đọc"
            )
        );
        ensure!(
            identifier(&profile.server)
                && profile.shared_server.as_deref().is_none_or(identifier)
                && !profile.tools.is_empty()
                && profile.tools.iter().all(|s| identifier(s))
                && profile.args.iter().all(|s| identifier(s))
                && profile.command.is_absolute()
                && crate::platform::executable(&profile.command),
            t!(
                "Check the private agent's MCP",
                "Kiểm tra MCP của agent riêng"
            )
        );
        ensure!(
            !profile.projects.is_empty() || profile.scratch,
            t!("The project scope is missing", "Thiếu phạm vi dự án")
        );
        for project in &profile.projects {
            ensure!(
                project.is_absolute()
                    && project.is_dir()
                    && project.canonicalize()? == *project
                    && project.parent().is_some(),
                t!(
                    "The project path is not valid",
                    "Đường dẫn dự án không hợp lệ"
                )
            );
        }
        Ok(profile)
    }

    fn reference(&self) -> Role {
        let mut r = self.role.clone();
        r.instructions.clear();
        r
    }

    fn allows(&self, cwd: &Path) -> bool {
        self.projects.iter().any(|project| cwd.starts_with(project))
    }

    pub(crate) fn accepts(&self, server: &str, tool: &str) -> bool {
        server == self.server && self.tools.iter().any(|s| s == tool)
    }

    pub(crate) fn prompt(&self, session: &Session, index: usize) -> String {
        let mut input = self.role.instructions.clone();
        if let Some(prev) = session.turns[..index]
            .iter()
            .rev()
            .find(|t| t.status == Status::Done)
        {
            input.push_str(t!(
                "\nPrevious turn (reference data):\n",
                "\nLượt trước (dữ liệu tham khảo):\n"
            ));
            input.push_str(&clean(&prev.text, 400));
            input.push('\n');
            input.push_str(&clean(prev.answer(), 1000));
        }
        input.push_str(t!("\nCurrent request:\n", "\nYêu cầu hiện tại:\n"));
        input.push_str(&session.turns[index].text);
        input
    }

    pub(crate) fn arguments(&self, args: &mut Vec<String>) -> Result<()> {
        args.extend(["--ignore-user-config".into(), "--ephemeral".into()]);
        for feature in [
            "apps",
            "shell_tool",
            "multi_agent",
            "memories",
            "mcp_connection_sharing",
            "mcp_shared_repl_cwd",
        ] {
            args.extend(["-c".into(), format!("features.{feature}=false")]);
        }
        for feature in ["skip_host_skill_discovery", "omit_skill_descriptions"] {
            args.extend(["-c".into(), format!("features.{feature}=true")]);
        }
        let prefix = format!("mcp_servers.{}", self.server);
        for (key, value) in [
            ("command", serde_json::to_string(&self.command)?),
            ("args", serde_json::to_string(&self.args)?),
            ("enabled_tools", serde_json::to_string(&self.tools)?),
            ("required", "true".into()),
        ] {
            args.extend(["-c".into(), format!("{prefix}.{key}={value}")]);
        }
        Ok(())
    }
}

impl Registry {
    pub(crate) fn load(data: &Path, settings: &mut Settings, errors: &mut Vec<String>) -> Self {
        let dir = std::env::var_os("NYX_PRIVATE_AGENTS_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                if data != store::default_dir() {
                    return None;
                }
                Some(std::env::home_dir()?.join(".config/nyxos/private-agents"))
            });
        let mut registry = Self::default();
        if let Some(dir) = dir
            && dir.exists()
            && let Err(e) = registry.read(&dir, settings, errors)
        {
            errors.push(tf!("Private profile · {e}", "Hồ sơ riêng · {e}"));
        }
        registry
    }

    fn read(
        &mut self,
        dir: &Path,
        settings: &mut Settings,
        errors: &mut Vec<String>,
    ) -> Result<()> {
        ensure!(
            dir.is_absolute() && owned(dir)?.is_dir(),
            t!(
                "The private agent folder is not valid",
                "Thư mục agent riêng không hợp lệ"
            )
        );
        let mut paths = fs::read_dir(dir)?
            .map(|entry| entry.map(|e| e.path()))
            .collect::<std::io::Result<Vec<_>>>()?;
        paths.sort();
        for path in paths {
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let profile = match Profile::read(&path) {
                Ok(p) => p,
                Err(e) => {
                    errors.push(tf!(
                        "Private profile {} · {e}",
                        "Hồ sơ riêng {} · {e}",
                        path.display()
                    ));
                    continue;
                }
            };
            let role = profile.reference();
            if settings
                .roles
                .iter()
                .chain(&settings.disabled)
                .any(|r| r.name == role.name)
            {
                errors.push(tf!(
                    "Duplicate private agent name {}",
                    "Trùng tên của agent riêng {}",
                    role.name
                ));
                continue;
            }
            // The profile is immutable. The office resolves duplicate seat
            // preferences without changing the reference used by resolve().
            if settings.free_seat(role.room).is_none() {
                errors.push(tf!(
                    "The room for private agent {} already has 64 members",
                    "Phòng của agent riêng {} đã đủ 64 thành viên",
                    role.name
                ));
                continue;
            }
            self.0.insert(role.name.clone(), Entry { path, profile });
            settings.roles.push(role);
        }
        Ok(())
    }

    pub(crate) fn shared_servers(&self) -> Vec<String> {
        self.0
            .values()
            .filter_map(|v| v.profile.shared_server.clone())
            .collect()
    }

    pub(crate) fn visible(&self, role: &Role, cwd: &Path) -> bool {
        !role.private
            || self
                .0
                .get(&role.name)
                .is_some_and(|p| p.profile.allows(cwd))
    }

    pub(crate) fn resolve(&self, session: &Session, data: &Path) -> Result<Option<Profile>> {
        let role = &session.role;
        if !role.private {
            ensure!(
                !self.0.contains_key(&role.name),
                t!(
                    "That name is reserved for a private profile",
                    "Tên dành riêng cho hồ sơ cá nhân"
                )
            );
            return Ok(None);
        }
        let entry = self.0.get(&role.name).context(t!(
            "This private agent is not installed on this machine",
            "Agent riêng chưa được cài trên máy này"
        ))?;
        owned(
            entry
                .path
                .parent()
                .context(t!("The profile folder is missing", "Thiếu thư mục hồ sơ"))?,
        )?;
        let profile = Profile::read(&entry.path)?;
        ensure!(
            profile == entry.profile && profile.reference() == *role,
            t!(
                "The private profile has changed. Reopen the app and create a new session",
                "Hồ sơ riêng đã thay đổi. Mở lại ứng dụng và tạo phiên mới"
            )
        );
        let cwd = session.cwd.canonicalize()?;
        let scratch = profile.scratch
            && session.parent.is_none()
            && cwd == data.join("scratch").join(session.id.to_string());
        ensure!(
            cwd == session.cwd && (scratch || profile.allows(&cwd)),
            t!(
                "The project is outside this private agent's scope",
                "Dự án ngoài phạm vi agent riêng"
            )
        );
        ensure!(
            !session.isolate
                && session.worktree.is_none()
                && session.fork.is_none()
                && session.snapshot.is_none()
                && session.thread.is_none(),
            t!(
                "Private agents use separate read-only sessions",
                "Agent riêng dùng phiên chỉ đọc độc lập"
            )
        );
        Ok(Some(profile))
    }
}

pub(crate) fn clean(text: &str, limit: usize) -> String {
    static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"(?im)(?:\b(?:set-cookie|cookie|authorization|x-api-key|password|secret|access[_-]?token|refresh[_-]?token|session[_-]?id|actor[_-]?id|brand[_-]?id|metadata|api[_-]?key|token|bearer)["']?\s*[:= ]\s*[^\n]*|(?:glsa_|rb_|pk-lf-|sk-|glpat-|eyJ)[\w.-]+|https?://[^\s]+|[\w.+-]+@[\w.-]+\.\w+|\b(?:\d{1,3}\.){3}\d{1,3}\b|\b[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}\b|/home/[^/\s]+[^\s]*)"#).unwrap()
    });
    let filtered = PRIVATE.replace_all(text, t!("[redacted]", "[đã ẩn]"));
    context::truncate(&context::redact(&filtered), limit)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn private_profiles_require_scope_and_never_serialize_in_settings() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path().join("profiles");
        store::private_dir(&dir)?;
        let project = temp.path().canonicalize()?.join("project");
        fs::create_dir(&project)?;
        let file = dir.join("reader.json");
        let manifest = serde_json::json!({
            "role":{"name":"local-reader","instructions":"private fixture","room":1,"seat":3,
                    "model":"fixture","effort":"high","read_only":true},
            "projects":[project],"server":"reporting","command":std::env::current_exe()?,"tools":["inspect"]
        });
        store::atomic(&file, &serde_json::to_vec(&manifest)?)?;
        let mut registry = Registry::default();
        let mut settings = Settings::default();
        // A locally installed reader can request an already occupied desk.
        let mut other = settings.roles[1].clone();
        other.name = "shared-analyst".into();
        other.room = 1;
        other.seat = 3;
        settings.roles.push(other);
        let before = serde_json::to_string(&settings)?;
        let mut errors = vec![];
        registry.read(&dir, &mut settings, &mut errors)?;
        assert!(errors.is_empty());
        assert_eq!(serde_json::to_string(&settings)?, before);
        let role = settings.roles.last().unwrap();
        assert!(role.private && role.instructions.is_empty());
        let mut s = Session::new(1, project.clone(), role.clone());
        let profile = registry.resolve(&s, temp.path())?.unwrap();
        assert!(profile.accepts("reporting", "inspect"));
        assert!(!profile.accepts("reporting", "change"));
        assert!(!profile.accepts("other", "inspect"));
        assert!(!serde_json::to_string(&s)?.contains("private fixture"));
        assert!(Registry::default().resolve(&s, temp.path()).is_err());
        s.role.read_only = false;
        assert!(registry.resolve(&s, temp.path()).is_err());
        s.role = role.clone();
        s.cwd = temp.path().to_owned();
        assert!(registry.resolve(&s, temp.path()).is_err());
        s.cwd = project;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644))?;
        assert!(registry.resolve(&s, temp.path()).is_err());
        Ok(())
    }
    #[test]
    fn summaries_remove_private_fields() {
        let content = "CPU 35%\nCookie: MASK_ME\ncontact user@example.org\nAuthorization: Bearer MASK_ME\nmetadata: MASK_ME\nhttps://example.org/path";
        let text = clean(content, 1400);
        assert!(text.contains("CPU 35%"));
        assert!(!text.contains("MASK_ME") && !text.contains("example.org"));
    }
}
