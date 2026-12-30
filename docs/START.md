# NyxOS Rust

The interface is in Vietnamese. This guide gives each label as it appears on screen, followed by its English meaning.

## Open the app

Extract the whole package into its own folder. The desktop app needs OpenGL 3.3. Install Git to use diffs and worktrees.

| Operating system | How to open it | Default data folder |
| --- | --- | --- |
| Windows 10 x64 (1809 or later) or Windows 11 x64 | Open `nyxos-rust.exe`. Keep the `examples` folder beside it. | `%LOCALAPPDATA%\NyxOS` |
| macOS 12 or later, Intel or Apple Silicon | Drag `NyxOS.app` to Applications. The test build has an ad-hoc signature, so Gatekeeper may block a downloaded copy. | `~/Library/Application Support/NyxOS` |
| Linux x86-64, X11 or Wayland | Run `./nyxos-rust` in the extracted folder. | `$XDG_DATA_HOME/nyxos-rust` or `~/.local/share/nyxos-rust` |

## Connect an AI

### Chat through an API

1. Have `curl` and a server compatible with OpenAI Chat Completions ready. Choose **Dùng model khác** (Use another model) on first launch. An API alone is enough to start.
2. Start your Ollama or LM Studio server and choose the matching template. For Gemini, OpenRouter or **Tùy chỉnh** (Custom), check the base URL, such as `https://example.org/v1`. Use HTTPS for remote servers.
3. If you need a key, set an environment variable such as `NYX_API_KEY` before opening the app, then enter the **variable name** in NyxOS. Leave it empty if the server allows that. If you use a terminal, open the app from the terminal where you set the variable.
4. Click **Lấy danh sách model** (Get model list) or type a chat model ID, then choose **Dùng model này → Áp dụng cho phiên mới** (Use this model → Apply to new sessions). Press **Ctrl+Shift+O** and choose **Trực tiếp** (Direct) to begin.
5. To add or reload models later, open **Ctrl+J → Kết nối AI** (AI connections). Choose an API per session, or per agent under **Đội ngũ AI** (AI team).

Model list requests and messages go to the server you chose, with the key if you set one. API chat sends the agent's instructions, your message and up to four recent exchanges from the session. For work that reads a project, edits files or runs commands, choose a CLI or an adapter with suitable permissions.

### Use a CLI or adapter

1. Install Codex CLI or Claude Code on the same operating system as NyxOS and sign in. Check it with `codex --version` or `claude --version`. On Windows, use a native Windows CLI. A CLI inside WSL has its own environment and history.
2. Open NyxOS and choose **Dùng đội mặc định** (Use the default team) to start. Choose **Tự thiết lập** (Set up manually) to pick a model for each agent, or **Quét và xem gợi ý** (Scan and see suggestions) to analyze local history. You can review the list before saving.
3. Press **Ctrl+Shift+O** (the Control key on a Mac). Choose a project folder and the **Trực tiếp** (Direct) agent, then send a request. Each request uses the account of the CLI you selected.
4. Open **Ctrl+J → Kết nối AI** to add an adapter you trust. The included `nyx_local` sample needs `curl` and a compatible server at `127.0.0.1:11434`.

If a CLI is not found, set `NYX_CODEX_BIN` or `NYX_CLAUDE_BIN` to the absolute path of the executable and reopen NyxOS. On Windows, point to the `.exe`. On a Mac, you can run `/Applications/NyxOS.app/Contents/MacOS/NyxOS` from a terminal that has these variables.

## When a session needs authentication

Open the chat or **Ctrl+J → Cần xử lý** (Needs attention) to see the service and the cause. The queue of the affected session pauses, and stays paused after you reopen the app.

- If the CLI asks you to sign in again, run `codex login` or `claude auth login` in a terminal under the account that runs NyxOS.
- For HTTP 401 or an expired key, check the environment variable named in the chat. After replacing the key, reopen NyxOS from the updated environment. If the variable name is wrong, choose **Kết nối AI → Sửa biến khóa** (AI connections → Edit key variable) and enter a name such as `NYX_API_KEY`. The key itself stays outside the app.
- For HTTP 403, check your access to the model, project or organization.

**Thử lại** (Retry) sends the request again before the waiting messages. **Bỏ lượt** (Skip turn) keeps later messages paused until you choose **Tiếp tục hàng chờ** (Resume queue).

## Read code and check costs

- Click a path such as `src/main.rs:10`, or press **Ctrl+P**, to open a file beside the chat. Right-click to open it in your IDE. Expand a **Read**, **Edit**, **Run** or **Search** row to see its output.
- **Ctrl+F** searches the code and **Ctrl+G** goes to a line. Click a line number, hold **Shift** and click the last line. **Thêm … vào chat** (Add … to chat) puts the selection in your draft. **Diff** opens Git changes. **Đóng bảng** (Close panel) closes the side panel.
- **Ctrl+J → Hạn mức & chi phí** (Limits and costs) shows data from your CLIs and APIs. Click **Làm mới** (Refresh) to query Codex, Claude or an OpenRouter key. The **Ngữ cảnh** (Context) percentage under a message belongs to that session.
- Set a daily or monthly budget in USD, or 0 to turn it off. Alerts include turns with estimated prices. Enter prices per model to convert tokens when an API reports no cost. Check the **Có giá** (Priced) column before comparing efficiency.

## Options by operating system

- The terminal uses PowerShell through ConPTY on Windows, and Bash on macOS and Linux. Remote connections need OpenSSH.
- When background work finishes, Windows signals through the taskbar icon, macOS uses `osascript` and Linux uses `notify-send`.
- If you just installed a CLI, click **Kiểm tra lại** (Check again) on the team setup screen.
- Private agent profiles rely on Unix ownership on Linux and macOS. On Windows, use the regular agents and the adapters under **Kết nối AI**.
- Set `NYX_DATA_DIR` to the absolute path of an empty folder for a separate NyxOS profile. An upgrade can replace the install folder. Close the app and back up the data folder before changing versions.

## Platform support and known issues

| Platform | What has been checked |
| --- | --- |
| Linux x64 | Main development platform. The CI workflow is set up to check formatting, Clippy, all tests and WebGL. |
| Windows 11 x64 | Automated tests, packaging, and use of the real window with Codex CLI. |
| macOS | A packaging workflow exists. No results from a real machine have been published. |

Remaining problems on Windows:

- **The built-in terminal does not work yet.** PowerShell opens but stops before its prompt. Use Windows Terminal instead.
- **Mở IDE** (Open IDE) reports a missing program if VS Code is only available as `code.cmd`.
- Workflows with a required test command do not recognize the result when Codex runs the command through PowerShell.
- File suggestions in a folder outside Git may include `node_modules` and deeply nested hidden folders.
- **Close** from the taskbar has no effect while the window is minimized. Restore the window first.
