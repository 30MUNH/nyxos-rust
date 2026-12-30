# Set up NyxOS Rust

Each agent can use its own model through an API, Codex CLI, Claude Code or an adapter. To start with just a chat server, go to [Use another model](#use-another-model).

The interface is in Vietnamese. This guide gives each label as it appears on screen, followed by its English meaning.

## 1. Prepare and run

If you have a desktop package, extract it and open the executable for your system. [Windows, macOS and Linux instructions](docs/START.md)

To run from source, install Git, Cargo and stable Rust with edition 2024 support. The app uses OpenGL 3.3. Each system also needs its own build tools:

- **Windows:** Rust MSVC and Visual Studio Build Tools with Desktop development with C++.
- **macOS:** Xcode Command Line Tools.
- **Linux:** a C linker and an X11 or Wayland session.

From the folder containing `Cargo.toml`, run

```bash
cargo run --locked --release --bin nyxos-rust
```

If you use a CLI, install it and sign in from a terminal under the same operating system account. Check it with `codex --version` or `claude --version`. You can configure the team before signing in. **Đã tìm thấy CLI** (CLI found) only means the executable was found. The provider decides which models, effort levels and limits are available when you send a request.

On Windows, use a CLI installed on Windows. If an npm install only exposes a `.cmd` command, NyxOS also looks for the original Codex or Claude Code `.exe` in the npm folder. You can set the path to the `.exe` in PowerShell and open the app from the same window

```powershell
$env:NYX_CODEX_BIN = 'C:\Tools\codex.exe'
.\nyxos-rust.exe
```

On macOS, NyxOS also looks in `~/.local/bin`, `~/.cargo/bin`, `/opt/homebrew/bin` and `/usr/local/bin`. To name an executable on Linux or macOS, set the variable before opening the app, for example

```bash
NYX_CODEX_BIN="/path/to/codex" NYX_CLAUDE_BIN="/path/to/claude" ./target/release/nyxos-rust
```

### Add to the application menu

On Linux you can run the app from the build folder. To install it for your account, make sure your desktop session has `~/.local/bin` in `PATH`, then run this from the source folder

```bash
install -Dm755 target/release/nyxos-rust "$HOME/.local/bin/nyxos-rust"
install -Dm644 assets/nyxos.png "$HOME/.local/share/icons/hicolor/192x192/apps/io.nyxos.rust.png"
install -Dm644 io.nyxos.rust.desktop "$HOME/.local/share/applications/io.nyxos.rust.desktop"
```

These commands replace an existing install with the same name. Open **NyxOS Rust** from the menu. If the terminal finds your CLI but the menu version does not, check the desktop session's `PATH` or start the app with the variables above.

## 2. Choose how to start

![Team setup screen with CLI status and four ways to start](docs/images/start.png)

| Button | When to use it | What happens |
| --- | --- | --- |
| **Dùng đội mặc định** (Use the default team) | You want to start now. This is the main button when NyxOS finds a CLI. | Saves every role with the CLI's own model and effort. If only Claude is found, the app uses Claude. Otherwise it uses Codex. |
| **Dùng model khác** (Use another model) | You have a local server or an API account. | You choose a chat model, review it and assign it to roles. |
| **Quét và xem gợi ý** (Scan and see suggestions) | You already have Codex or Claude sessions on this machine. | You choose the sources, then review and adjust the suggested roles before saving. |
| **Tự thiết lập** (Set up manually) | You want to choose everything, or have no history. | Opens the full table of agents, providers and models. |

Only **Quét và xem gợi ý** reads your history. To return to setup, open **Đội ngũ AI → Thiết lập đội** (AI team → Set up team). In an existing profile, tick each row you want to update. **Hủy** (Cancel) discards the draft. Sessions that already exist keep their own configuration.

### Use another model

You need `curl` in `PATH` and a server that supports OpenAI Chat Completions. This connection alone is enough to finish setup.

1. Choose **Dùng model khác** on first launch, or **Ctrl+J → Kết nối AI** (AI connections) in an existing profile.
2. Pick a template from the table or **Tùy chỉnh** (Custom). Give the connection its own ID, such as `my-ai`. Paste the base URL including its version, such as `https://example.org/v1`. Remote servers need HTTPS. HTTP works for loopback addresses.
3. If the server needs a key, put the key in an environment variable before opening NyxOS. In the app, enter only the variable's name. It must use capital letters, digits and underscores, and end in `_API_KEY`. Leave the field empty if the server allows anonymous access.
4. Click **Lấy danh sách model** (Get model list) and choose a chat model. If the server has no `GET /models`, or the list includes other kinds of model, type the chat model ID from your provider. IDs look like `org/model` or `model:7b`.
5. Click **Dùng model này** (Use this model), check each row, then choose **Áp dụng cho phiên mới** (Apply to new sessions). In an existing profile, click **Thêm kết nối API** (Add API connection), then select it under **Phiên mới** (New session) or **Đội ngũ AI → Sửa** (AI team → Edit). Use **Tải lại model** (Reload models) when the server adds models.

| Template | Base URL | Suggested environment variable |
| --- | --- | --- |
| [Ollama](https://docs.ollama.com/api/openai-compatibility) | `http://127.0.0.1:11434/v1` | Leave empty for a default local server |
| [LM Studio](https://lmstudio.ai/docs/developer/openai-compat) | `http://127.0.0.1:1234/v1` | Depends on your server settings |
| [Gemini](https://ai.google.dev/gemini-api/docs/openai) | `https://generativelanguage.googleapis.com/v1beta/openai` | `GEMINI_API_KEY` |
| [OpenRouter](https://openrouter.ai/docs/quickstart) | `https://openrouter.ai/api/v1` | `OPENROUTER_API_KEY` |

In Bash on Linux or macOS, enter the key when asked and open the app from the same terminal.

```bash
read -rs -p "API key " NYX_API_KEY
export NYX_API_KEY
./nyxos-rust
```

With the macOS desktop package, replace the last line with `/Applications/NyxOS.app/Contents/MacOS/NyxOS`. On Windows, open PowerShell in the extracted folder.

```powershell
$env:NYX_API_KEY = (Get-Credential -UserName nyx -Message "API key").GetNetworkCredential().Password
.\nyxos-rust.exe
```

In both examples, enter `NYX_API_KEY` as the variable name. NyxOS stores the variable name, URL and model list in your profile. When it gets the model list or sends a message, it sends the key as a Bearer token to the server you chose. [Data sent with each turn](docs/USAGE.md#connect-more-ai)

### How NyxOS suggests roles

Open **Quét và xem gợi ý**, choose the sources and click **Bắt đầu quét** (Start scan). A background task reads JSONL files from those sources on your machine.

| Source | Default folder | If the environment variable is set |
| --- | --- | --- |
| Codex CLI | `~/.codex/sessions/` | `$CODEX_HOME/sessions/` |
| Claude Code | `~/.claude/projects/` | `$CLAUDE_CONFIG_DIR/projects/` |

- **What is read:** the app considers up to 4,096 entries per source and picks up to 48 of the most recently modified files. It reads at most the first 1 MiB of each file and 16 MiB per source, so requests late in a long session may be missed.
- **How roles are matched:** NyxOS compares Vietnamese and English keywords in your messages with the built-in roles. For example, "sửa API" (fix the API) suggests `backend-dev` and "thiết kế giao diện" (design the interface) suggests `ui-designer`. A session can suggest several roles, each counted once. Each role prefers an installed CLI, then the number of related sessions, then the total number of sessions.
- **What is skipped:** files without a valid working folder, recognizable child sessions, symbolic links and malformed lines. Tool results and AI answers are not used for matching. If the sample gives too little to go on, choose from the full list yourself.
- **Where it runs:** the scan is local and uses **0 AI tokens**. Its temporary result contains counts and the model IDs it recognized. NyxOS only saves the configuration you accept. Source sessions stay where they are, separate from the NyxOS chat list. Use **Dừng quét** (Stop scan) during a scan, or **Quay lại** (Back) to discard the suggestion.

## 3. Configure models

![Table for choosing the AI, model and effort for each agent](docs/images/setup.png)

*Leave the model ID empty to use the CLI default.*

1. **Agent:** tick the roles you need. On first launch NyxOS keeps Direct, `lead`, `deputy-lead`, `cross-reviewer` and `playtest-qa` to support coordination and code review. You can turn other roles back on under **Ctrl+J → Kho agent → Bật lại** (Agent library → Turn back on).
2. **AI:** choose an enabled CLI, API or adapter for each row. For an API, choose a chat model ID. The server decides the effort.
3. **ID model** (Model ID): leave it empty for the CLI default. To fix a model, enter an ID your account supports or click a name under **Từng dùng** (Used before). That column suggests models that appear often in matching samples, based on IDs such as `gpt-…` or `claude-…`. Your access may have changed since then.
4. **Effort:** start with **Mặc định** (Default). Choose a level if the CLI and model support it. If the CLI rejects the model or effort, clear the ID, return to **Mặc định** and try a new session.
5. To use one configuration for several agents, edit **Trực tiếp** (Direct), tick the target rows and click **Dùng cấu hình Trực tiếp cho các dòng đã chọn** (Use the Direct configuration for selected rows). Check the rows, then choose **Áp dụng cho phiên mới**.

For example, if you only have Claude Code, keep Claude on every row with the default ID and effort. If you have both CLIs, you could run Direct and `backend-dev` on Codex and `cross-reviewer` on Claude, then set individual models where needed.

## 4. Test and adjust

Press **Ctrl+Shift+O**, choose an agent and a test folder, check the provider and model, then send a short request. This uses your real account and limits. The log is under **Hoạt động** (Activity).

- **Đội ngũ AI → Sửa** (AI team → Edit) changes a role's model, effort and permissions for new sessions. **Làm mới model** (Refresh models) gets the list from Codex. For Claude, enter an ID or use the CLI default.
- **Ctrl+J → Kết nối AI** adds a provider through an API or adapter. Select it under **Phiên mới** or when editing a specialist role. The automatic scan supports the two history formats in the table above. [Adapter guide](docs/USAGE.md#connect-more-ai)
- **Your profile** is stored in `%LOCALAPPDATA%\NyxOS` on Windows and `~/Library/Application Support/NyxOS` on macOS. On Linux it is in `$XDG_DATA_HOME/nyxos-rust`, or `~/.local/share/nyxos-rust` by default. A build run from an older source tree that has a `data/` profile keeps using it.
- **To start from scratch,** set `NYX_DATA_DIR` to the absolute path of an empty folder. This only moves NyxOS data. `CODEX_HOME` and `CLAUDE_CONFIG_DIR` still decide the scan sources.
