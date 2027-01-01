# Using NyxOS Rust

[Home](../README.md) · [Setup and models](../SETUP.md) · [Workflows](#multi-agent-workflows) · [Adapters](#connect-more-ai) · [Controls](#everyday-use) · [Data](#scope-and-data)

The interface is in English and Vietnamese. English is the default. Change it at the top of the first-run screen or in **Settings**. This guide uses the English labels.

## Manage your work

- **Ctrl+J** opens the **Work** panel. Choose a session in the top bar to review code, manage notes, create branches, run workflows, check performance, recover requests, open outputs or visit the agent library. **Esc** closes the panel.
- **Needs attention** puts sessions waiting for approval, over their limit or missing test evidence first. After a 429 error, or when no session slot is free, that session's queue pauses. Choose **Retry** to send again with attachments, or **Skip turn** to skip the blocked request. You can also open another session with the same provider in the project. If messages remain after a skipped turn, resume the queue yourself. The reset time depends on what the service reports.
- **Needs attention** also shows accumulated CPU time and RSS for NyxOS and for each CLI. Linux includes child processes that are still running. Windows and macOS show the main process only. **Sleep** closes an idle local connection. The service decides when the slot is free again.
- **Layout** in the top bar places chat beside the log, diff, files or terminal. **Close panel** closes the side panel. **Ctrl+J → Agent grid** shows 2–4 logs at once.
- In **Chat + Diff**, click the first line, hold **Shift** and click the last line. Write a comment and click **Add** for each selection. **Compose together** puts the comments in your draft, and **Send in one turn** sends them all.
- **Ctrl+Shift+F** searches conversations and activity on this machine, optionally within one project. **Ctrl+Shift+M** turns the Mini window on or off.
- While Codex is working, **Adjust now** adds instructions to the current turn. **Enter** queues a message. **Stop and replace** interrupts the turn and sends a new request if the queue is empty.
- Right-click a character in the office to assign work, follow it or open its log. Click an agent's bubble to see its current steps. You can turn off background desktop notifications under **Settings**.
- **Recovery** lists drafts and interrupted requests. Choose **Copy to draft**, then check the text and files before sending again.

## Sign-in and API keys

When a service reports an authentication error, NyxOS shows the connection, reason and fix in the chat, **Needs attention** and **AI connections**. The background notification gives the session ID, service, error type and queue state. Once fixed, choose **Retry** in the session. [How to sign in or replace a key](START.md#when-a-session-needs-authentication)

NyxOS learns about errors when you send a request, load models or refresh limits. If a running turn has no update for 30 seconds, the chat shows how long it has waited. You can keep waiting or click **Stop**. Some APIs only return data once the whole answer is ready.

## Read code beside the chat

Choose a session and press **Ctrl+P**, or open **Layout → Chat + File**. Type part of a path and press **Enter** to open the first result. **Rescan** updates the file list. Narrow windows use the **Outputs** page. On a Mac, use the Control key.

- **Paths in answers:** hover over `src/main.rs:42` to preview a few lines. Click to open that line. Right-click to copy the relative or absolute path or open it in your IDE. Markdown links such as `[View function](src/main.rs#L42)` also work. The file must be inside the session's working folder.
- **Tool steps:** expand **Read**, **Edit**, **Search** or **Run** to see paths, changes or output. Status changes on the same row. Details appear as the CLI reports them, and some tools only report at the end. Click again to collapse.
- **View modes:** **Code** shows line numbers, syntax colors and lines that are new in Git. **Diff** compares the file with `HEAD`, including staged changes. **Preview** renders Markdown. Images and PDFs open as previews. **Reload** reads the latest version on disk.
- **Search and select:** **Ctrl+F** finds text, **Enter** goes to the next result and **Shift+Enter** goes back. Press **Ctrl+G**, type a line number and press **Enter**. Click the first line number, hold **Shift** and click the last. **Add … to chat** puts the selection and its location in your draft. Nothing reaches the AI until you send the message.
- **IDE:** **IDE…** saves a command name or program path. The default is `code`. VS Code, VSCodium, Cursor, Windsurf and Zed receive the line number. Other editors receive the file path.
- **Limits:** up to 12 tabs stay open, and only the current tab's content is loaded. Quick preview reads up to 128 KiB and the code panel reads the first 2 MiB. Each addition to chat is limited to 64 KB. Open large files in your IDE to read them in full.

## Limits and costs

Click **Usage** or a percentage in the top bar, or open **Ctrl+J → Limits and costs**. Each percentage in the top bar is the service's most used limit window. The panel shows every window, the reset time on your clock, the time left, running sessions and today's tokens. **Context** under a message shows how much of the model's context window the session has used.

| Source | How to read the numbers |
| --- | --- |
| Codex | Receives events from the app-server. **Refresh** reads account limits through the CLI. Remaining credits appear when available. |
| Claude | Receives usage percentages from the CLI. **Refresh** runs `/usage` in a temporary folder. Hourly, weekly and extra-spend windows depend on the version, plan and sign-in type. USD costs calculated by the CLI are marked as estimates. |
| OpenRouter | With the URL `https://openrouter.ai/api/v1`, **Refresh** calls `GET /key`. Daily and monthly spending use UTC and may include other apps using the same key. The cost of each turn comes from `usage.cost`. |
| Other APIs and adapters | An API can return `usage.cost_usd`. An adapter can send `cost_usd` with `done` or `error`. Both are USD for exactly one turn. |

The panel gets its numbers from turns you run and queries you start. Limit data is kept in memory. After 15 minutes, or once a limit resets, click **Refresh** so alerts have current data. A dash (**—**) means the number is missing. Opening the panel and viewing code only use local data.

### Budgets and efficiency

1. Set a daily or monthly budget in USD, or 0 to turn it off. Alerts appear at 70%, 85%, 95% and 100%. When you compose a multi-step workflow, alerts for the AIs involved also appear on the run button.
2. For models without a cost, open **Estimated prices by model**, choose the provider and enter the exact model ID. Enter prices per million uncached input, cached input and output tokens, then click **Save price**. Turns that already have a cost keep it. For older turns without one, the panel applies the current price if it has enough token data.
3. Budgets add up the cost of NyxOS turns by the local date they were sent, including estimates. **Reported** uses prices from the API or adapter. **Estimated** may include the equivalent value of turns covered by a subscription. Check the actual bill with your provider. **Priced** shows how many turns have a price.
4. Under **Work efficiency**, group by agent, session, project, workflow run, model or provider, for today, this month or all time.
   - A successful turn has finished and passed any required test.
   - **USD / passed** divides the total cost, including failed attempts, by the number of successful turns. It appears when every turn has a price.
   - Net tokens are input minus cached input, plus output. A `+` means some turns lack data.
   - Total time includes steps that ran in parallel.
   - New runs carry a workflow ID for grouping.

## Multi-agent workflows

1. Choose a project session and open **Ctrl+J → Workflows**. Enter the shared task, then choose each step's role, instructions, write permission and required files. **Auto** adjusts how many steps run at once based on RAM and CPU. **Performance** uses more resources. **Custom** offers 2, 4, 8, 16 or **Unlimited**.
2. Leave **After step** empty to use the older grouping with **Same group as previous**. Enter `-` for an independent step, or the numbers of the steps that must finish first. For example, `-`, `-` and `1,2` give two independent steps and one that combines them.
3. Writing steps that run in parallel, or belong to a workflow with custom dependencies, each get a Git worktree created from `HEAD`. Uncommitted changes in the original folder are not in that copy. Review the diff, apply what you need to the project and check it. Then click **I have integrated this** to open the dependent steps. Writing steps that run one after another in the older grouping can work directly in the session folder.
4. Fill in **Required test command** if you need evidence from an actual run. A step without a successful result shows **Not verified** and blocks the steps that depend on it. **Retry step** keeps the results of finished branches. A read-only `cross-reviewer` can reuse a valid result when the Git state, request and role configuration all match.
5. **Run history → Open run** reads saved data from `data/runs/`. Unfinished workflows wait for **Continue**. **Schedule run** runs once while the app is open, and only for read-only workflows.

## Connect more AI

### Models through an API

Choose **Use another model** during setup, or **Ctrl+J → AI connections**, to add one or more servers. Each API has its own ID. **Reload models** updates the list for new sessions and keeps the default ID you set. Each connection can be turned off. [URL templates and key setup](../SETUP.md#use-another-model)

NyxOS runs `curl` when needed. **Get model list** calls `GET /models` and saves up to 512 IDs once you confirm. Each chat turn calls `POST /chat/completions` once, shows the answer when the server finishes and records tokens if `usage` is present. After HTTP 429, the turn waits for you to handle the limit.

Each request contains the role's instructions, the current message and up to four of the latest completed exchanges in the session, with at most 32,000 bytes of history. In a workflow, it may include results from earlier steps. Tasks delegated by a coordinator go to the server of the agent that receives them. Choose a server you trust with this content.

This connection supports text only. Paste the passage you want analyzed into your message. Use a suitable CLI or adapter to read folders, attach files, run tools or run tests.

### Agent Client Protocol

Many agent CLIs speak the [Agent Client Protocol](https://agentclientprotocol.com) (ACP). NyxOS runs them like its built-in agents: in chats, the 3D office, teams and workflows, with approvals in the app.

1. Install the CLI and sign in with its own command in a terminal.
2. Open **Ctrl+J → AI connections → Agents on this machine** and click **Add**. NyxOS does not start the CLI until you send a message.
3. Choose it under **New session** or **AI team**. The model list fills in after the first message.

NyxOS looks for Gemini, Copilot, Cursor, OpenCode, Grok, Qwen Code, Goose, Kimi, Droid, Kilo Code, Kiro, Cline, Auggie, Junie, Devin, Mistral Vibe, Qoder, CodeBuddy, Autohand, Hermes, Bob, Stakpak and Poolside. The start commands come from the public ACP registry and each vendor's package. The protocol is covered by an automated test with a simulated agent. The individual CLIs have not been tried one by one, so [report](https://github.com/30MUNH/nyxos-rust/issues) any that fails.

For another ACP program, use **Add another program**, turn on **Uses the Agent Client Protocol** and enter its start arguments.

- **Permissions.** The agent runs with your account's permissions and decides when to ask. NyxOS shows each request and answers with "allow once" when the agent offers it. There is no sandbox around the agent.
- **Read-only roles.** NyxOS selects the agent's plan or read-only mode when it has one, and rejects requests to edit files or run commands. It cannot block an action that the agent performs without asking.
- **Required tests.** A test counts only when the agent reports its exit code. Otherwise the step stays **Not verified**. **Commit and pull request** can run the test itself.
- **Cost.** NyxOS shows context use and the price when the agent reports them. It does not count tokens for these agents.
- **History.** A conversation continues after a restart if the agent can reopen it. If it cannot, NyxOS says so in the chat.

### Local adapters

Under **Ctrl+J → AI connections**, each adapter has its own ID, the absolute path of an executable and a comma-separated list of models. IDs are 1–32 characters from `a–z`, `0–9`, `_` and `-`. The names `codex`, `claude`, `lead` and `deputy-lead` are reserved. Choose **Add and turn on**. Then select the AI under **New session**, or assign it to a role under **AI team** to use it in workflows. You can turn each adapter off under **AI connections**.

**Use a model server on this machine**

1. Have `curl` and a server that accepts `POST http://127.0.0.1:11434/v1/chat/completions` ready. You can change the port with `NYX_LOCAL_PORT` in the app's environment.
2. Choose **Fill in local server template**, enter the exact ID of a model installed on the server, then choose **Add and turn on**. The template button appears when the sample adapter is present: `examples/nyx_local` beside the built app, `examples/nyx_local.exe` on Windows, or `Contents/Helpers/nyx_local` in the macOS package.
3. Open **New session → local-ai** and send a message. The sample supports read-only text chat. Each turn sends up to four earlier exchanges again, within 32,000 bytes of history. The adapter stores data in `~/.local/share/nyxos/adapter/<id>/` on Linux, and in `adapter/<id>/` inside the default NyxOS folder on Windows and macOS. `NYX_LOCAL_STATE` lets you choose another folder.

**Write a NYX JSONL v1 adapter**

Every turn starts a new process in the session folder. The adapter receives one line of JSON on stdin, then EOF. A CLI with its own protocol needs an adapter that translates it. Adapters run with the permissions of your operating system account and must enforce `permission` themselves, so only turn on programs you trust. To allow writing, turn on **Allow writing roles** and choose a role with write permission. Use the CLI's or adapter's own authentication. [Rust SDK](../sdk/adapter.rs) · [Complete example](../examples/nyx_local.rs)

```json
{"version":1,"type":"turn","provider":"local-ai","thread":null,"model":"demo","effort":"","permission":"read-only","instructions":"","prompt":"Hello","images":[]}
```

The adapter writes each JSON event on its own stdout line. Send `ready` within 90 seconds, and return the same `thread` when continuing a session. It can also emit `delta`, `log`, `check` or `diff`. To finish successfully, send `done`, close stdout and exit with code 0. If you have no token counts, omit `usage` or use `null`. When the service reports an actual price, the Rust SDK has `send_with_cost(usd)` for the final event.

```jsonl
{"type":"ready","thread":"demo-1","model":"demo"}
{"type":"delta","text":"Hello there"}
{"type":"done","text":"Hello there","usage":{"input_tokens":9,"cached_input_tokens":0,"output_tokens":3}}
```

- `permission` is `read-only` or `workspace-write`.
- `images` contains image paths.
- A `check` event needs the `command` and the `exit` code of a command that really ran.
- `log` takes `id` and `text`, and `diff` takes `text`.
- On failure, send `{"type":"error","code":"429","message":"Rate limited"}` and finish. You can add `reset_at` as Unix seconds or milliseconds.
- The adapter is responsible for linking history through `thread`. V1 can continue sessions that the adapter itself created.

## Commit and pull request

1. Open **Layout → Chat + Diff**, click **Load Git diff** and review the files. Then open **Commit and pull request**.
2. Enter a test command and click **Run test**. NyxOS runs it itself in the session folder with your user permissions, for up to 10 minutes. If the test changes files, the result does not count.
3. Check the title and branch, then click **Commit**. NyxOS commits exactly the diff you reviewed. It leaves out new `.env*`, `.pem` and `.key` files, refuses the default branch, and stops if the files changed after your review. Git hooks do not run.
4. **Push and open pull request** uploads the branch with your own Git sign-in. For GitHub and GitLab it then opens the new pull request page with the title and description filled in. Nothing is submitted until you confirm there.

The description lists the test result for that code, the number of turns and the AI cost. Turn the cost off under **Evidence added to the pull request**. A test the agent ran is not counted here, only the one NyxOS ran.

## Terminal, Git and phone

**Ctrl+J → Git and remote** opens PowerShell on Windows, Bash on Linux and macOS, or SSH beside the chat. It runs full-screen programs, so an agent CLI without an adapter or ACP support works there too. NyxOS shows a button for each one it finds, and does not track its cost or status. Click the terminal to type. While it has focus, it receives every key except **F11** and **Ctrl+Shift** combinations. **Ctrl+Shift+C** copies the selected text. SSH uses your system configuration. The target must already be a known host that accepts a batch-mode sign-in. Click **End** to stop the shell. The GitHub PR, Actions, GitLab MR and Pipelines buttons read up to 15 items on request through a signed-in `gh` or `glab`.

**Turn on status view on localhost** creates a read-only page on `127.0.0.1` with a random path. On your phone, create an SSH tunnel with the command shown, replacing `user@host` with the address of the machine running NyxOS, then open the URL from the panel. The page shows the ID, state and number of waiting messages for up to 40 sessions. Click **Stop sharing** when finished.

## Everyday use

![The office and a sample chat side by side while an agent runs tests](images/split.png)

### Window and sessions

- The **red** button closes the window, **yellow** minimizes it, and **green** maximizes or restores it. Double-clicking an empty part of the title bar also maximizes or restores. Drag an empty part to move the window. **F11** turns full screen on or off, and the green button also leaves full screen.
- Choose **New session** or press **Ctrl+Shift+O**, then choose a folder and role. You can send a request to an empty folder. The Direct role uses the configuration you chose. The ↻ button gets the model list from Codex.
- **Enter** sends, **Shift+Enter** adds a line, and **Esc** closes a dialog, leaves search or returns to the office. The square **Stop** button interrupts the turn. You can queue up to 10 messages while an agent works. **Stop all** in the command bar applies to the selected session and its child tasks.
- Type `@` to find a path, or use the paperclip or drag and drop to attach files. Codex receives images as localImage and Claude receives them through its JSON stream. Short text goes into the prompt. Large and other binary files are sent as paths.
- **Ctrl+K** searches session names, projects and agents, and matches Vietnamese typed without accents. **Enter** opens the first result. The funnel icon filters by provider and the folder icon groups by project. Press **F2** to rename a session, or use the **…** menu to pin it.
- The top bar highlights the current mode. **Split** puts chat beside the office, with a divider you can drag. **Chat** expands the conversation. **Close chat** or **Office** returns to the 3D view. Your session, draft and running tasks are kept.
- **Ctrl+B** opens or closes the sidebar. In a narrow window, **Split** temporarily closes it, and reopening it without enough room expands the chat. **Activity** opens tool details and timings.

### The office

- **Click an agent** to see its session, model, effort, task, last two steps, time and net tokens, when the CLI provides them. The card has **Open chat**, **Log** and **Stop**. For an idle agent without a session, choose **Assign new work**. **×**, **Esc** or clicking the background closes the card.
- **Double-click a character**, or press **Space** when it is selected, to view it up close. Automatic following is off by default. Turn it on with the target icon in the camera bar. Drag, scroll or choose a room to take back control. Right-click a character for its menu.
- **Move the camera:** left-drag to rotate, drag with the right or middle button or **Shift** to pan, and scroll to zoom. Click a room's sign or double-click its floor to go there. **WASD** moves, **Q/E** rotates, **1–9** chooses a room, and **Home** or **0** returns to the overview. If you were typing, click the floor before using these keys.
- **Read the signs:** in the overview, an amber clock means a limit or queue, an exclamation mark means something needs attention, and a tick appears briefly on completion. Hover over a character to see its name. Up close, the label adds its task and time. Step names such as **Running tests** only appear when the CLI's action is recognized. A short connecting line shows work being delegated through NyxOS.

### Team and approvals

- **AI team** manages active roles. Choose **Set up team** to revisit suggestions or configure several roles. You can view and edit an agent's instructions, room, provider, model, effort and permissions. Team changes apply to new sessions. Use the model button in the command bar to change an existing session.
- Choose `lead` or `deputy-lead` to coordinate through `nyx_delegate` and `nyx_propose`. Under **Needs approval**, **Delegate** opens a child session, **Handle it yourself** asks the main session to do the work with its current permissions, and **Reject** declines. If a separate worktree is selected, clear it before choosing **Handle it yourself**.
- Separate sessions can run at the same time. The approval dialog shows requests for more permissions that Codex passes to the app. In workspace-write mode, Codex can write inside the project according to the CLI's policy. Requests expire after 10 minutes.
- **Activity** shows session state, commands and file changes. For a review in a Git repository with enough data, **Compare Git** checks HEAD, the branch, the staged diff and the working diff again. Untracked files make the result undetermined. The result only tells you whether the input has changed.
- **Metrics** shows the time to ready, time to first text, total time and tokens after cache. **Export metrics.json** saves to `data/`. The file contains measurements, local session IDs, roles, models, states, recorded costs, context percentages and any workflow run IDs.

## Scope and data

In this guide, `data/` means the NyxOS profile folder. [The default folder](START.md#open-the-app) depends on your operating system. A build run from a source tree with an older profile keeps using the `data/` folder there. To use a separate profile, set `NYX_DATA_DIR` to the absolute path of a new or empty folder, or of a NyxOS data folder that already has `sessions/`. When testing the sample adapter with a separate profile, also set `NYX_LOCAL_STATE` to keep the adapter's history apart.

**CLIs and profile.** The desktop code consists of Rust, egui, OpenGL and GLSL shaders. Codex CLI and Claude Code are external processes. The app prefers a native Codex binary already on the machine, then looks for `codex` in PATH. `NYX_CODEX_BIN` and `NYX_CLAUDE_BIN` select a specific CLI. The Rust version's history, instructions, configuration, files and scratch space are in `data/`. The CLI keeps using its own sign-in, configuration and thread storage.

**Experience reminders** are off by default. When on, NyxOS counts up to 80 turns from the last 30 days in the same folder and role, and adds the counts and error groups to the prompt.

**Imported history.** If you have a copy of older history with an index at `data/imported/index.json`, NyxOS loads that index at startup and each history when you open its session. The setup scan only creates temporary statistics. Control lines, internal reasoning and long tool results stay in the copied source file, and the trace lists the older tool names. New turns are saved separately in `data/sessions/`. The first message uses Codex `thread/fork` or Claude `--resume ID --fork-session`, so the CLI must be able to find the source ID on this machine. Later messages use the new ID. Both apps can work in projects that still exist.

**Session folders.** Sessions whose folder is missing are skipped. Sessions pointing at your home folder or a temporary workspace use a separate area. Sessions pointing at the older NyxOS source work in a copy at `data/scratch/van-phong-AI/`. Hover over the folder label in a conversation to see the old and current paths.

**Office assets.** `assets/office.bin` contains the geometry and the day and night palettes. `assets/seats.json` stores seats and paths through the corridors. The desktop app draws directly with Rust and OpenGL. The WebGL 2 build in `target/web/` shares the Rust renderer, with browser bindings generated by wasm-bindgen.
