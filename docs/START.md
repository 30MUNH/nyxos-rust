# NyxOS Rust

The interface is in English and Vietnamese. English is the default. Change it at the top of the first-run screen or in **Settings**. This guide uses the English labels.

## Open the app

Extract the whole package into its own folder. The desktop app needs OpenGL 3.3. Install Git to use diffs and worktrees.

| Operating system | How to open it | Default data folder |
| --- | --- | --- |
| Windows 10 x64 (1809 or later) or Windows 11 x64 | Open `nyxos-rust.exe`. Keep the `examples` folder beside it. | `%LOCALAPPDATA%\NyxOS` |
| macOS 12 or later, Intel or Apple Silicon | Drag `NyxOS.app` to Applications. The test build has an ad-hoc signature, so Gatekeeper may block a downloaded copy. | `~/Library/Application Support/NyxOS` |
| Linux x86-64, X11 or Wayland | Run `./nyxos-rust` in the extracted folder. | `$XDG_DATA_HOME/nyxos-rust` or `~/.local/share/nyxos-rust` |

## Connect an AI

### Chat through an API

1. Have `curl` and a server compatible with OpenAI Chat Completions ready. Choose **Use another model** on first launch. An API alone is enough to start.
2. Start your Ollama or LM Studio server and choose the matching template. For Gemini, OpenRouter or **Custom**, check the base URL, such as `https://example.org/v1`. Use HTTPS for remote servers.
3. If you need a key, set an environment variable such as `NYX_API_KEY` before opening the app, then enter the **variable name** in NyxOS. Leave it empty if the server allows that. If you use a terminal, open the app from the terminal where you set the variable.
4. Click **Get model list** or type a chat model ID, then choose **Use this model → Apply to new sessions**. Press **Ctrl+Shift+O** and choose **Direct** to begin.
5. To add or reload models later, open **Ctrl+J → AI connections**. Choose an API per session, or per agent under **AI team**.

Model list requests and messages go to the server you chose, with the key if you set one. API chat sends the agent's instructions, your message and up to four recent exchanges from the session. For work that reads a project, edits files or runs commands, choose a CLI or an adapter with suitable permissions.

### Use a CLI or adapter

1. Install Codex CLI or Claude Code on the same operating system as NyxOS and sign in. Check it with `codex --version` or `claude --version`. On Windows, use a native Windows CLI. A CLI inside WSL has its own environment and history.
2. Open NyxOS and choose **Use the default team** to start. Choose **Set up manually** to pick a model for each agent, or **Scan and see suggestions** to analyze local history. You can review the list before saving.
3. Press **Ctrl+Shift+O** (the Control key on a Mac). Choose a project folder and the **Direct** agent, then send a request. Each request uses the account of the CLI you selected.
4. Open **Ctrl+J → AI connections** to add an adapter you trust. The included `nyx_local` sample needs `curl` and a compatible server at `127.0.0.1:11434`.

If a CLI is not found, set `NYX_CODEX_BIN` or `NYX_CLAUDE_BIN` to the absolute path of the executable and reopen NyxOS. On Windows, point to the `.exe`. On a Mac, you can run `/Applications/NyxOS.app/Contents/MacOS/NyxOS` from a terminal that has these variables.

## When a session needs authentication

Open the chat or **Ctrl+J → Needs attention** to see the service and the cause. The queue of the affected session pauses, and stays paused after you reopen the app.

- If the CLI asks you to sign in again, run `codex login` or `claude auth login` in a terminal under the account that runs NyxOS.
- For HTTP 401 or an expired key, check the environment variable named in the chat. After replacing the key, reopen NyxOS from the updated environment. If the variable name is wrong, choose **AI connections → Edit key variable** and enter a name such as `NYX_API_KEY`. The key itself stays outside the app.
- For HTTP 403, check your access to the model, project or organization.

**Retry** sends the request again before the waiting messages. **Skip turn** keeps later messages paused until you choose **Resume queue**.

## Read code and check costs

- Click a path such as `src/main.rs:10`, or press **Ctrl+P**, to open a file beside the chat. Right-click to open it in your IDE. Expand a **Read**, **Edit**, **Run** or **Search** row to see its output.
- **Ctrl+F** searches the code and **Ctrl+G** goes to a line. Click a line number, hold **Shift** and click the last line. **Add … to chat** puts the selection in your draft. **Diff** opens Git changes. **Close panel** closes the side panel.
- **Ctrl+J → Limits and costs** shows data from your CLIs and APIs. Click **Refresh** to query Codex, Claude or an OpenRouter key. The **Context** percentage under a message belongs to that session.
- Set a daily or monthly budget in USD, or 0 to turn it off. Alerts include turns with estimated prices. Enter prices per model to convert tokens when an API reports no cost. Check the **Priced** column before comparing efficiency.

## Options by operating system

- The terminal uses PowerShell through ConPTY on Windows, and Bash on macOS and Linux. Remote connections need OpenSSH.
- When background work finishes, Windows signals through the taskbar icon, macOS uses `osascript` and Linux uses `notify-send`.
- If you just installed a CLI, click **Check again** on the team setup screen.
- Private agent profiles rely on Unix ownership on Linux and macOS. On Windows, use the regular agents and the adapters under **AI connections**.
- Set `NYX_DATA_DIR` to the absolute path of an empty folder for a separate NyxOS profile. An upgrade can replace the install folder. Close the app and back up the data folder before changing versions.

## Platform support and known issues

| Platform | What has been checked |
| --- | --- |
| Linux x64 | Main development platform. The CI workflow is set up to check formatting, Clippy, all tests and WebGL. |
| Windows 11 x64 | Automated tests, packaging, and use of the real window with Codex CLI. |
| macOS | A packaging workflow exists. No results from a real machine have been published. |

Remaining problems on Windows:

- **The built-in terminal does not work yet.** PowerShell opens but stops before its prompt. Use Windows Terminal instead.
- **Open IDE** reports a missing program if VS Code is only available as `code.cmd`.
- Workflows with a required test command do not recognize the result when Codex runs the command through PowerShell.
- File suggestions in a folder outside Git may include `node_modules` and deeply nested hidden folders.
- **Close** from the taskbar has no effect while the window is minimized. Restore the window first.
