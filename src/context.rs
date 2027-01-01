use crate::{
    model::*,
    store::{self, Store},
};
use anyhow::{Context, Result, ensure};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::LazyLock,
};

pub fn truncate(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    format!("{}…", &text[..text.floor_char_boundary(limit)])
}
pub fn redact(text: &str) -> String {
    static KEYS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:\b(?:sk-|gh[pousr]_|glpat-|xox[baprs]-)[\w-]{10,}|(?:token|api[_-]?key|secret|password|authorization|bearer)["']?[\s:=]+["']?(?:bearer )?[^\s,"']{4,}|-----BEGIN [^-]*PRIVATE KEY-----[\s\S]*?(?:-----END [^-]*PRIVATE KEY-----|$))"#).unwrap()
    });
    KEYS.replace_all(text, t!("[redacted]", "[đã ẩn]"))
        .into_owned()
}
fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn read_small(path: &Path) -> Result<Vec<u8>> {
    let f = crate::platform::open_file(path, false)?;
    let mut bytes = Vec::new();
    f.take(20 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 20 * 1024 * 1024,
        t!("The file is over 20 MiB", "Tệp quá 20 MiB")
    );
    Ok(bytes)
}
fn attachment_path(root: &Path, f: &Attachment) -> Result<PathBuf> {
    ensure!(
        f.digest.len() == 64 && f.digest.bytes().all(|x| x.is_ascii_hexdigit()),
        t!("The file ID is wrong", "Sai mã tệp")
    );
    let ext = Path::new(&f.name)
        .extension()
        .and_then(|s| s.to_str())
        .filter(|s| s.len() < 12 && s.bytes().all(|x| x.is_ascii_alphanumeric()))
        .unwrap_or("bin");
    Ok(root.join("files").join(format!("{}.{}", f.digest, ext)))
}
pub fn attach(store: &Store, path: &Path) -> Result<Attachment> {
    let bytes = read_small(path)?;
    let name = path
        .file_name()
        .context(t!("The file name is missing", "Thiếu tên tệp"))?
        .to_string_lossy()
        .to_string();
    ensure!(
        !name.contains(['\n', '\r']),
        t!("The file name is not valid", "Tên tệp không hợp lệ")
    );
    let image = matches!(
        image::guess_format(&bytes),
        Ok(image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP)
    );
    let f = Attachment {
        name,
        digest: digest(&bytes),
        image,
        size: bytes.len() as u64,
    };
    store::atomic(&attachment_path(&store.dir, &f)?, &bytes)?;
    Ok(f)
}
pub fn message(root: &Path, text: &str, files: &[Attachment]) -> Result<(String, Vec<PathBuf>)> {
    ensure!(
        files.len() <= 10 && files.iter().map(|f| f.size).sum::<u64>() <= 20 * 1024 * 1024,
        t!(
            "Up to 10 files, 20 MiB in total",
            "Tối đa 10 tệp, tổng 20 MiB"
        )
    );
    let mut body = text.to_string();
    let mut images = vec![];
    for f in files {
        let path = attachment_path(root, f)?;
        let data = read_small(&path)?;
        ensure!(
            digest(&data) == f.digest,
            t!(
                "The file has changed, please choose it again",
                "Tệp đã thay đổi, vui lòng chọn lại"
            )
        );
        if f.image {
            images.push(path);
            continue;
        }
        if let Ok(s) = std::str::from_utf8(&data)
            && !s.contains('\0')
            && s.len() <= 120000
        {
            body.push_str(&tf!(
                "\n\n[Attachment {:?}]\n{}\n[/Attachment]",
                "\n\n[Đính kèm {:?}]\n{}\n[/Đính kèm]",
                f.name,
                s
            ));
        } else {
            body.push_str(&tf!(
                "\n[File {:?}] {}",
                "\n[Tệp {:?}] {}",
                f.name,
                path.display()
            ));
        }
    }
    Ok((body, images))
}

pub fn mentions(cwd: &Path) -> Vec<String> {
    let allowed = |s: &str| {
        !s.split('/').any(|p| {
            p.starts_with('.')
                || matches!(
                    p,
                    "node_modules" | "target" | "dist" | "build" | "vendor" | "__pycache__"
                )
        })
    };
    if let Ok(out) = crate::platform::command("git")
        .current_dir(cwd)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            ".",
        ])
        .output()
        && out.status.success()
    {
        return out
            .stdout
            .split(|c| *c == 0)
            .filter_map(|s| std::str::from_utf8(s).ok())
            .filter(|s| !s.is_empty() && allowed(s))
            .take(30000)
            .map(String::from)
            .collect();
    }
    let mut paths = vec![];
    let mut todo = vec![cwd.to_path_buf()];
    while let Some(dir) = todo.pop() {
        if let Ok(list) = dir.read_dir() {
            for ent in list.flatten() {
                let path = ent.path();
                let mut rel = path
                    .strip_prefix(cwd)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .into_owned();
                // Git lists paths with `/` on every system.
                if cfg!(windows) {
                    rel = rel.replace('\\', "/");
                }
                if !allowed(&rel) || crate::platform::is_link(&path) {
                    continue;
                }
                if path.is_dir() {
                    todo.push(path.clone());
                }
                paths.push(rel);
                if paths.len() >= 5000 {
                    return paths;
                }
            }
        }
    }
    paths
}

pub fn observation(sessions: &[Session], dir: &Path, role: &str) -> String {
    let oldest = chrono::Utc::now().timestamp_millis() - 30 * 86400000;
    let mut turns: Vec<_> = sessions
        .iter()
        .filter(|s| s.cwd == dir && s.role.name == role)
        .flat_map(|s| &s.turns)
        .filter(|t| t.at > oldest && matches!(t.status, Status::Done | Status::Failed))
        .collect();
    turns.sort_by_key(|t| std::cmp::Reverse(t.at));
    turns.truncate(80);
    if turns.is_empty() {
        return String::new();
    }
    let failures = turns.iter().filter(|t| t.status == Status::Failed).count();
    let mut labels = vec![];
    for e in turns
        .iter()
        .take(8)
        .flat_map(|t| &t.entries)
        .filter(|e| e.kind == "error")
    {
        let lower = e.text.to_lowercase();
        for (pattern, label) in [
            ("heap", t!("memory", "bộ nhớ")),
            ("timeout", t!("timeout", "quá hạn")),
            ("quota", t!("limit", "hạn mức")),
            ("lint", "lint"),
            ("test", "test"),
            ("network", t!("connection", "kết nối")),
        ] {
            if lower.contains(pattern) && !labels.contains(&label) {
                labels.push(label)
            }
        }
    }
    tf!(
        "[NyxOS · {} recent turns by this role in this project, {} errors. Error groups: {}]\n",
        "[NyxOS · {} lượt gần đây của vai trò này tại dự án, {} lỗi. Nhóm lỗi: {}]\n",
        turns.len(),
        failures,
        labels.join(", ")
    )
}

// A receipt is reusable only for a cleanly identified worktree and exact scope.
pub fn revision(cwd: &Path) -> Option<String> {
    let mut hasher = Sha256::new();
    for args in [
        &["rev-parse", "HEAD"][..],
        &["rev-parse", "--abbrev-ref", "HEAD"],
        &["diff", "--no-ext-diff", "--binary", "--cached"],
        &["diff", "--no-ext-diff", "--binary"],
        &["ls-files", "--others", "--exclude-standard"],
    ] {
        let result = crate::platform::command("git")
            .current_dir(cwd)
            .args(args)
            .output()
            .ok()?;
        if !result.status.success() || args[0] == "ls-files" && !result.stdout.is_empty() {
            return None;
        }
        hasher.update(Sha256::digest(&result.stdout));
    }
    Some(format!("{:x}", hasher.finalize()))
}

pub fn role_instructions(path: &Path) -> Result<String> {
    ensure!(
        path.extension().is_some_and(|e| e == "md"),
        t!("Choose a Markdown file", "Cần chọn tệp Markdown")
    );
    let text = String::from_utf8(read_small(path)?)?.replace("\r\n", "\n");
    let body = if let Some(rest) = text.strip_prefix("---\n") {
        rest.split_once("\n---\n")
            .context(t!(
                "The configuration section has no closing marker",
                "Thiếu dấu kết thúc phần cấu hình"
            ))?
            .1
    } else {
        &text
    };
    let body = body.trim();
    ensure!(
        !body.is_empty() && body.len() <= 32000,
        t!(
            "Instructions must be 1 to 32,000 bytes",
            "Chỉ dẫn cần từ 1 đến 32.000 byte"
        )
    );
    Ok(body.to_owned())
}
