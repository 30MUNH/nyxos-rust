use crate::{context, model::Worktree};
use anyhow::{Context, Result, ensure};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const MAX_PATCH: usize = 2 * 1024 * 1024;
fn git(cwd: &Path) -> Command {
    let mut git = crate::platform::command("git");
    git.current_dir(cwd)
        .args(["-c", "core.hooksPath=/dev/null", "-c", "color.ui=false"]);
    git
}
fn field(cwd: &Path, args: &[&str]) -> Result<String> {
    let out = git(cwd).args(args).output()?;
    ensure!(
        out.status.success(),
        t!(
            "A Git folder with at least one commit is needed",
            "Cần thư mục Git đã có commit"
        )
    );
    Ok(String::from_utf8(out.stdout)?.trim_end().to_owned())
}
pub fn check_head(cwd: &Path) -> Result<()> {
    field(cwd, &["rev-parse", "--verify", "HEAD"])?;
    Ok(())
}
pub fn isolate(source: &Path, data: &Path) -> Result<(PathBuf, Worktree)> {
    let base = field(source, &["rev-parse", "--verify", "HEAD"])?;
    let prefix = field(source, &["rev-parse", "--show-prefix"])?;
    let tmp = tempfile::Builder::new()
        .prefix("nyx-")
        .tempdir_in(data.join("scratch"))?;
    let checkout = tmp.path().join("checkout");
    let result = git(source)
        .args(["worktree", "add", "--detach"])
        .arg(&checkout)
        .arg(&base)
        .output()?;
    ensure!(
        result.status.success(),
        tf!(
            "The worktree could not be created · {}",
            "Không thể tạo worktree · {}",
            context::redact(&String::from_utf8_lossy(&result.stderr))
        )
    );
    let path = checkout.join(prefix);
    if !path.is_dir() {
        let _ = git(source)
            .args(["worktree", "remove"])
            .arg(&checkout)
            .status();
        anyhow::bail!(t!(
            "The subfolder is not in HEAD yet",
            "Thư mục con chưa có trong HEAD"
        ))
    }
    let _ = tmp.keep();
    Ok((
        path,
        Worktree {
            source: source.to_owned(),
            base,
        },
    ))
}

fn bounded(command: &mut Command, allow_diff: bool) -> Result<Vec<u8>> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut data = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take((MAX_PATCH + 1) as u64)
        .read_to_end(&mut data);
    let status = child.wait()?;
    read?;
    ensure!(
        data.len() <= MAX_PATCH,
        t!(
            "The changes are over 2 MiB. Open them in your IDE to see more.",
            "Thay đổi vượt 2 MiB. Mở bằng IDE để xem thêm."
        )
    );
    ensure!(
        status.success() || (allow_diff && status.code() == Some(1)),
        t!(
            "The Git changes could not be read",
            "Không đọc được thay đổi Git"
        )
    );
    Ok(data)
}
pub fn file_diff(cwd: &Path, relative: &Path) -> Result<String> {
    let mut command = git(cwd);
    command
        .args([
            "--literal-pathspecs",
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--relative",
            "HEAD",
            "--",
        ])
        .arg(relative);
    let mut data = bounded(&mut command, false)?;
    if data.is_empty()
        && !bounded(
            git(cwd)
                .args([
                    "--literal-pathspecs",
                    "ls-files",
                    "--others",
                    "--exclude-standard",
                    "--",
                ])
                .arg(relative),
            false,
        )?
        .is_empty()
    {
        data = bounded(
            git(cwd)
                .args([
                    "diff",
                    "--no-index",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--",
                    "/dev/null",
                ])
                .arg(relative),
            true,
        )?;
    }
    Ok(context::redact(&String::from_utf8(data)?))
}
/// Untracked files that belong in a review. Likely secrets and links stay out.
fn new_files(cwd: &Path) -> Result<Vec<String>> {
    let names = bounded(
        git(cwd).args([
            "ls-files",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
            ".",
        ]),
        false,
    )?;
    let mut files = Vec::new();
    for (n, raw) in names
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .enumerate()
    {
        ensure!(
            n < 100,
            t!(
                "Over 100 new files. Choose a smaller folder.",
                "Quá 100 tệp mới. Hãy thu hẹp thư mục."
            )
        );
        let name = std::str::from_utf8(raw)?;
        let secret = name.split('/').any(|part| part.starts_with(".env"))
            || name.ends_with(".pem")
            || name.ends_with(".key");
        let file = cwd.join(name);
        if !secret && file.is_file() && !file.is_symlink() {
            files.push(name.to_owned());
        }
    }
    Ok(files)
}
pub fn diff(cwd: &Path, base: &str) -> Result<String> {
    ensure!(
        base == "HEAD" || (base.len() >= 40 && base.bytes().all(|b| b.is_ascii_hexdigit())),
        t!("The Git reference is not valid", "Mốc Git không hợp lệ")
    );
    let mut patch = bounded(
        git(cwd).args([
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--relative",
            base,
            "--",
            ".",
        ]),
        false,
    )?;
    for name in new_files(cwd)? {
        ensure!(
            cwd.join(&name).metadata()?.len() <= MAX_PATCH as u64,
            t!(
                "A new file is too large to show in the diff",
                "Tệp mới quá lớn để xem diff"
            )
        );
        patch.extend(bounded(
            git(cwd).args([
                "diff",
                "--no-index",
                "--no-ext-diff",
                "--no-textconv",
                "--",
                "/dev/null",
                &name,
            ]),
            true,
        )?);
        ensure!(
            patch.len() <= MAX_PATCH,
            t!(
                "The diff is too large to show in the app",
                "Diff quá lớn để xem trong ứng dụng"
            )
        );
    }
    Ok(String::from_utf8(patch)?)
}

// Only an explicitly reviewed worktree diff can be applied. Re-read both the
// checkout and its base before touching the target. git apply is atomic per patch.
pub fn apply(
    cwd: &Path,
    tree: &Worktree,
    reviewed: &str,
    selected: &str,
    reverse: bool,
) -> Result<()> {
    ensure!(
        cwd != tree.source && !selected.is_empty() && reviewed.contains(selected),
        t!("No change is selected", "Chưa chọn thay đổi")
    );
    ensure!(
        field(cwd, &["rev-parse", "--show-prefix"])?.is_empty()
            && field(&tree.source, &["rev-parse", "--show-prefix"])?.is_empty(),
        t!(
            "Applying directly only works in a Git root folder",
            "Áp dụng trực tiếp chỉ hỗ trợ thư mục gốc Git"
        )
    );
    ensure!(
        field(&tree.source, &["rev-parse", "HEAD"])? == tree.base
            && field(cwd, &["rev-parse", "HEAD"])? == tree.base,
        t!(
            "HEAD has changed. Review again.",
            "HEAD đã thay đổi. Hãy duyệt lại."
        )
    );
    ensure!(
        diff(cwd, &tree.base)? == reviewed,
        t!(
            "The worktree has changed. Reload it.",
            "Worktree đã thay đổi. Hãy tải lại."
        )
    );
    ensure!(
        !selected.contains("Binary files ") && context::redact(selected) == selected,
        t!(
            "Review binary files or redacted content yourself",
            "Cần duyệt thủ công tệp nhị phân hoặc nội dung đã ẩn"
        )
    );
    let target = if reverse { cwd } else { &tree.source };
    for check in [true, false] {
        let mut cmd = git(target);
        cmd.args(["apply", "--whitespace=nowarn"]);
        if reverse {
            cmd.arg("--reverse");
        }
        if check {
            cmd.arg("--check");
        }
        let mut child = cmd.stdin(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let send = child
            .stdin
            .take()
            .context("git stdin")?
            .write_all(selected.as_bytes());
        let status = child.wait()?;
        send?;
        ensure!(
            status.success(),
            t!(
                "The patch conflicts or is already applied. Check it again.",
                "Patch xung đột hoặc đã được áp dụng. Hãy kiểm tra lại."
            )
        );
    }
    Ok(())
}

/// A test that NyxOS itself ran on one exact diff.
#[derive(Clone, Debug)]
pub struct Proof {
    pub command: String,
    pub patch: String,
    pub ok: bool,
    pub seconds: f32,
    pub output: String,
}
fn unchanged(cwd: &Path, base: &str, reviewed: &str) -> Result<()> {
    ensure!(
        !reviewed.is_empty() && diff(cwd, base)? == reviewed,
        t!(
            "The files no longer match the diff you reviewed. Load the diff again.",
            "Tệp không còn khớp diff bạn đã duyệt. Hãy tải lại diff."
        )
    );
    Ok(())
}
pub fn verify(cwd: &Path, base: &str, reviewed: &str, command: &str) -> Result<Proof> {
    unchanged(cwd, base, reviewed)?;
    let start = std::time::Instant::now();
    let mut cmd;
    if cfg!(windows) {
        cmd = crate::platform::command("powershell");
        cmd.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]);
    } else {
        cmd = Command::new("/bin/bash");
        cmd.arg("-lc");
    }
    let out = crate::process::output(cmd.arg(command).current_dir(cwd), 600)?;
    let seconds = start.elapsed().as_secs_f32();
    unchanged(cwd, base, reviewed)?;
    let text = [out.stdout, out.stderr].concat();
    let tail = String::from_utf8_lossy(&text[text.len().saturating_sub(8000)..]);
    Ok(Proof {
        command: command.into(),
        patch: reviewed.into(),
        ok: out.status.success(),
        seconds,
        output: context::redact(tail.trim()),
    })
}

fn feed(cmd: &mut Command, input: &[u8]) -> Result<()> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let sent = child.stdin.take().context("git stdin")?.write_all(input);
    let out = child.wait_with_output()?;
    ensure!(
        out.status.success(),
        "Git · {}",
        context::redact(String::from_utf8_lossy(&out.stderr).trim())
    );
    Ok(sent?)
}
fn current_branch(cwd: &Path) -> Option<String> {
    field(cwd, &["symbolic-ref", "--short", "-q", "HEAD"]).ok()
}
fn remote(cwd: &Path) -> Result<String> {
    let all = field(cwd, &["remote"])?;
    all.lines()
        .find(|r| *r == "origin")
        .or(all.lines().next())
        .map(Into::into)
        .context(t!(
            "This repository has no remote",
            "Kho Git này chưa có remote"
        ))
}
fn is_default(cwd: &Path, branch: &str) -> bool {
    matches!(branch, "main" | "master")
        || remote(cwd).is_ok_and(|r| {
            field(
                cwd,
                &["symbolic-ref", "-q", &format!("refs/remotes/{r}/HEAD")],
            )
            .is_ok_and(|head| head == format!("refs/remotes/{r}/{branch}"))
        })
}
/// The branch to keep committing to, unless it is the default one.
pub fn feature_branch(cwd: &Path) -> Option<String> {
    current_branch(cwd).filter(|b| !is_default(cwd, b))
}

/// Commits exactly the reviewed files. Files staged elsewhere stay staged.
pub fn commit(
    cwd: &Path,
    base: &str,
    reviewed: &str,
    branch: &str,
    message: &str,
) -> Result<String> {
    ensure!(
        !message.trim().is_empty(),
        t!("Enter a title", "Nhập tiêu đề")
    );
    ensure!(
        field(cwd, &["check-ref-format", "--branch", branch]).is_ok_and(|b| b == branch),
        t!("The branch name is not valid", "Tên nhánh không hợp lệ")
    );
    ensure!(
        !is_default(cwd, branch),
        t!(
            "Choose a new branch name. This one is the default branch.",
            "Chọn tên nhánh mới. Đây là nhánh mặc định."
        )
    );
    unchanged(cwd, base, reviewed)?;
    let mut paths = bounded(
        git(cwd).args([
            "diff",
            "--name-only",
            "--no-renames",
            "--no-ext-diff",
            "--relative",
            "-z",
            "HEAD",
            "--",
            ".",
        ]),
        false,
    )?;
    for name in new_files(cwd)? {
        paths.extend(name.bytes().chain([0]));
    }
    ensure!(
        !paths.is_empty(),
        t!(
            "Everything is already committed",
            "Mọi thay đổi đã được commit"
        )
    );
    if current_branch(cwd).as_deref() != Some(branch) {
        feed(git(cwd).args(["switch", "-q", "-c", branch]), &[])?;
    }
    let from_stdin = ["--pathspec-from-file=-", "--pathspec-file-nul"];
    feed(
        git(cwd)
            .args(["--literal-pathspecs", "add", "-A"])
            .args(from_stdin),
        &paths,
    )?;
    feed(
        git(cwd)
            .args(["--literal-pathspecs", "commit", "-q", "--only", "-m"])
            .arg(message)
            .args(from_stdin),
        &paths,
    )?;
    field(cwd, &["rev-parse", "--short", "HEAD"])
}

/// Pushes the branch. Returns its new pull request page when the host is known.
pub fn publish(cwd: &Path, branch: &str, title: &str, body: &str) -> Result<Option<String>> {
    ensure!(
        current_branch(cwd).as_deref() == Some(branch) && !is_default(cwd, branch),
        t!(
            "The branch has changed. Load the diff again.",
            "Nhánh đã thay đổi. Hãy tải lại diff."
        )
    );
    let remote = remote(cwd)?;
    let out = crate::process::output(
        git(cwd)
            .args(["push", "-q", "-u", &remote, branch])
            .env("GIT_TERMINAL_PROMPT", "0"),
        180,
    )?;
    ensure!(
        out.status.success(),
        "Git · {}",
        context::redact(String::from_utf8_lossy(&out.stderr).trim())
    );
    let url = field(cwd, &["remote", "get-url", &remote])?;
    Ok(request_page(&url, branch, title, body))
}
fn request_page(remote: &str, branch: &str, title: &str, body: &str) -> Option<String> {
    let full = if remote.contains("://") {
        remote.to_owned()
    } else {
        format!("ssh://{}", remote.replacen(':', "/", 1))
    };
    let parsed = url::Url::parse(&full).ok()?;
    let host = parsed.host_str()?;
    let path = parsed.path().trim_matches('/').trim_end_matches(".git");
    // Browsers and servers reject very long addresses.
    let body: String = body.chars().take(4000).collect();
    let mut page = url::Url::parse(&format!("https://{host}/")).ok()?;
    if host.contains("github") {
        page.set_path(&format!("{path}/compare/{branch}"));
        page.query_pairs_mut()
            .append_pair("expand", "1")
            .append_pair("title", title)
            .append_pair("body", &body);
    } else if host.contains("gitlab") {
        page.set_path(&format!("{path}/-/merge_requests/new"));
        page.query_pairs_mut()
            .append_pair("merge_request[source_branch]", branch)
            .append_pair("merge_request[title]", title)
            .append_pair("merge_request[description]", &body);
    } else {
        return None;
    }
    Some(page.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sh(cwd: &Path, args: &[&str]) -> String {
        let out = git(cwd).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?} {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().into()
    }

    #[test]
    fn only_the_reviewed_and_tested_diff_is_committed_and_pushed() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let (dir, bare) = (temp.path().join("work"), temp.path().join("remote.git"));
        fs::create_dir(&dir)?;
        sh(temp.path(), &["init", "-q", "--bare", "remote.git"]);
        sh(&dir, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "fixture"),
            ("user.email", "fixture@example.invalid"),
            ("commit.gpgSign", "false"),
            ("core.autocrlf", "false"),
            ("remote.origin.url", bare.to_str().unwrap()),
        ] {
            sh(&dir, &["config", key, value]);
        }
        for name in ["edit", "gone", "staged"] {
            fs::write(dir.join(name), "1\n")?;
        }
        sh(&dir, &["add", "."]);
        sh(&dir, &["commit", "-qm", "base"]);
        fs::write(dir.join("edit"), "2\n")?;
        fs::write(dir.join("new [1].txt"), "tiếng Việt\n")?;
        fs::write(dir.join(".env"), "TOKEN=x\n")?;
        fs::remove_file(dir.join("gone"))?;
        let patch = diff(&dir, "HEAD")?;

        assert!(verify(&dir, "HEAD", &patch, "git diff --check")?.ok);
        assert!(!verify(&dir, "HEAD", &patch, "git rev-parse --verify nope")?.ok);
        // A test that edits files proves nothing about the reviewed diff.
        assert!(verify(&dir, "HEAD", &patch, "echo 3 > edit").is_err());
        assert!(commit(&dir, "HEAD", &patch, "nyxos/fix", "Fix").is_err());
        fs::write(dir.join("edit"), "2\n")?;
        assert_eq!(diff(&dir, "HEAD")?, patch);

        for branch in ["main", "bad name", "-x", "@{-1}"] {
            assert!(commit(&dir, "HEAD", &patch, branch, "Fix").is_err());
        }
        assert_eq!(feature_branch(&dir), None);
        commit(&dir, "HEAD", &patch, "nyxos/fix", "Fix\n\nBody")?;
        assert_eq!(feature_branch(&dir).as_deref(), Some("nyxos/fix"));
        assert_eq!(
            sh(&dir, &["show", "--name-status", "--format=", "-z"]).replace('\0', " "),
            "M edit D gone A new [1].txt "
        );
        assert_eq!(sh(&dir, &["log", "-1", "--format=%s"]), "Fix");
        assert_eq!(sh(&dir, &["status", "--porcelain"]), "?? .env");
        assert_eq!(publish(&dir, "nyxos/fix", "Fix", "")?, None);
        assert_eq!(
            sh(&bare, &["rev-parse", "nyxos/fix"]),
            sh(&dir, &["rev-parse", "HEAD"])
        );
        assert!(publish(&dir, "main", "Fix", "").is_err());
        Ok(())
    }

    #[test]
    fn request_pages_drop_credentials_and_escape_text() {
        for remote in [
            "https://user:secret@github.com/o/r.git",
            "git@github.com:o/r.git",
            "ssh://git@github.com:22/o/r",
        ] {
            assert_eq!(
                request_page(remote, "nyxos/a", "A & b", "x\ny").as_deref(),
                Some("https://github.com/o/r/compare/nyxos/a?expand=1&title=A+%26+b&body=x%0Ay")
            );
        }
        assert!(
            request_page("git@gitlab.com:g/s/r.git", "b", "t", "")
                .unwrap()
                .starts_with("https://gitlab.com/g/s/r/-/merge_requests/new?")
        );
        assert_eq!(request_page("/srv/r.git", "b", "t", ""), None);
        assert_eq!(request_page("git@example.org:r.git", "b", "t", ""), None);
    }
}
