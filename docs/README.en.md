<h1 align="center">
  <img src="../assets/nyxos.png" alt="" width="64" height="64" valign="middle">
  NyxOS Rust
</h1>

<p align="center">
  A desktop workspace for local and hosted chat models, Codex CLI, Claude Code and custom agents.
</p>

<p align="center">
  <a href="../README.md">Tiếng Việt</a> ·
  <a href="../.github/CONTRIBUTING.md">Contributing</a> ·
  <a href="../.github/SECURITY.md">Security</a> ·
  <a href="../LICENSE">MIT</a>
</p>

![NyxOS showing the 3D office beside a sample agent conversation during a test run](images/split.png)

## Desktop test packages

Build on Windows x64, macOS or Linux x64 with `python3 scripts/package.py` (use `py -3` on Windows) or run **Actions → Desktop packages**. Extract the matching artifact and open `nyxos-rust.exe`, `NyxOS.app` or `./nyxos-rust`. The macOS bundle targets both Intel and Apple Silicon with an ad-hoc signature. Gatekeeper may block downloaded test builds. On Windows, CLI integrations use native executables. [Packaging instructions](../.github/CONTRIBUTING.md#đóng-gói-desktop)

## Run from source

NyxOS uses Rust, egui and OpenGL. The desktop interface is in Vietnamese. You need OpenGL 3.3, Git, a native toolchain (MSVC on Windows, Xcode Command Line Tools on macOS, or a C linker on Linux with X11 or Wayland) and stable Rust with edition 2024 support. For API access, make sure curl is on PATH. For CLI access, sign in to your chosen CLI. From the directory containing `Cargo.toml`, run

```bash
cargo run --release --locked --bin nyxos-rust
```

You can set `NYX_CODEX_BIN` or `NYX_CLAUDE_BIN` to an absolute executable path. To add an API or adapter, open **Ctrl+J → Kết nối AI** and choose the connection type. [Rust SDK](../sdk/adapter.rs) · [Local server example](../examples/nyx_local.rs)

## First launch

- **Dùng model khác** lets you start with an OpenAI-compatible Chat Completions server. Pick Ollama, LM Studio, Gemini, OpenRouter or **Tùy chỉnh** for a custom base URL. Remote hosts require HTTPS. For authentication, set your key in an environment variable ending in `_API_KEY` before launching NyxOS and enter only its name. Leave it blank for unauthenticated local servers.
- Use **Lấy danh sách model** to request `GET /models` or enter a chat model ID directly. Choose **Dùng model này**, review the assignments and click **Áp dụng cho phiên mới**. The server receives the bearer token if configured. Chat requests include the role instructions, the current prompt and up to four prior exchanges from this session. Workflow prompts can include previous step results.
- **Dùng đội mặc định** starts with the built-in roles and CLI defaults.
- **Tự thiết lập** lets you pick roles, providers, models and reasoning effort. Leave the model ID blank to use your CLI's default.
- **Quét và xem gợi ý** suggests roles based on local Codex and Claude Code sessions. Select the sources, choose **Bắt đầu quét** and review the proposal. **Áp dụng cho phiên mới** saves the selection for new sessions.

The optional scan reads a sample of JSONL files under `~/.codex/sessions` and `~/.claude/projects`, respecting `CODEX_HOME` and `CLAUDE_CONFIG_DIR`. It reads at most 48 files and 16 MiB per source, skips missing working directories and runs locally without model calls. Sending work to an agent uses your provider account. To revisit setup, choose **Đội ngũ AI → Thiết lập đội**.

## Try a task

Press **Ctrl+Shift+O**, pick a project folder and select **Trực tiếp** for a direct conversation or use a CLI-backed **lead** to coordinate a team. API connections support text chat. Use a suitable CLI or adapter for files, commands and code edits. Choose **Chia đôi** to keep chat beside the office. Click an agent's activity bubble to inspect its steps. **Đóng chat** returns to the office.

Click a local path in chat or press **Ctrl+P** to open code beside the conversation. Use **Ctrl+F** to search and **Ctrl+G** to jump to a line. Shift-click line numbers to select a range and add it to your draft. Expand a tool step to inspect its output.

**Ctrl+J → Hạn mức & chi phí** shows account limits and reset times when available. Refresh Codex, Claude or an OpenRouter key on demand. Set daily and monthly USD budgets and compare cost per successful turn across agents, projects and workflows. Budget alerts include estimates. Account usage may include other tools using the same credentials.

Open **Ctrl+J → Quy trình** to run a workflow with dependencies, review changes in separate Git worktrees and check test results. **Ctrl+J → Khôi phục** shows interrupted work.

New profiles use `%LOCALAPPDATA%\NyxOS` on Windows, `~/Library/Application Support/NyxOS` on macOS and `$XDG_DATA_HOME/nyxos-rust` or `~/.local/share/nyxos-rust` on Linux. Set `NYX_DATA_DIR` to the absolute path of an empty directory for a separate profile. [Detailed setup in Vietnamese](../SETUP.md) · [User guide in Vietnamese](USAGE.md)

## Benchmarks and status

Median of 8 rounds on Windows 11, same CLI, model and effort on both sides.

| Task | CLI directly | Through NyxOS |
| --- | --- | --- |
| Codex, first turn reading a file | 10.7 s | 10.3 s |
| Codex, follow-up | 4.8 s | 2.9 s |
| Claude Code, first turn reading a file | 5.3 s | 5.2 s |
| Claude Code, follow-up | 3.7 s | 4.0 s |

NyxOS itself adds about 51 ms per turn. Codex follow-ups are faster because the process stays warm, but they used more uncached tokens. [Method, limits and raw data](BENCHMARKS.md)

Version 0.1.0 is experimental and developed mainly on Linux. On Windows the built-in terminal does not work yet, **Mở IDE** cannot start VS Code when only `code.cmd` is on PATH, and required test commands run by Codex through PowerShell are not recognized.
