# HydraDek user guide

A native terminal workspace for running coding agents and reviewing changes across repositories. The Rust preview includes the terminal UI and SQLite. You can run it without Python or a terminal multiplexer.

**[Install HydraDek and connect your first agent](GETTING_STARTED.md)**

## Install

| Platform | Package | Terminal setup |
|---|---|---|
| Windows x64 | Run the MSI, then open a fresh Windows Terminal session | `hdek --setup-terminal` |
| Debian or Ubuntu amd64 | [Add the signed APT source](GETTING_STARTED.md#debian-or-ubuntu-amd64), then run `sudo apt-get update && sudo apt-get install hydradek` | `hdek-setup` |

Terminal setup is optional and can change **Ctrl+V** and **Alt+Enter** across profiles. Run it as your desktop user. Launch `hdek` from the folder containing your repositories.

### Color scheme and font

Open **Esc → Settings**. Use **Up / Down** to move between **Color scheme** and **Font**. **Left / Right** cycles through choices and **1–6** picks one directly. The screen updates as you choose. Both preferences save automatically across workspaces.

The default pairs **Phosphor** with **Departure Mono**, the pixel font from the Cobalt preview. Mix any scheme (Phosphor, Amber, Cobalt, Dusk, Newsprint or Midnight) with any font (Departure Mono, IBM Plex Mono, VT323, JetBrains Mono, Space Mono or Fira Mono). Midnight with Fira Mono restores the previous look.

Use `hdek.cmd` on Windows or `hdek-gnome` on GNOME Terminal for live font changes. APT installs the bundled fonts system-wide. On Windows the terminal setup registers fonts for your account. The package includes the font licenses. The terminal shares the font across tabs using the **HydraDek-contrast** profile. Other terminals, including GNOME Console, use their own font and show HydraDek color changes immediately.

### First launch from a work folder

Open a terminal in the folder containing your repositories and run `hdek`.

1. In **Agent setup**, select [Codex](https://developers.openai.com/codex/cli/) or [Claude Code](https://code.claude.com/docs/en/setup) with the arrow keys. HydraDek detects installed CLIs. If yours is missing, Ctrl+click the installation link, then press **Enter** to check again. Use **e** to enter a full executable path if needed.
2. Press **Enter** to check sign-in and read the model list. If you need to sign in, press **Enter** again to run the CLI’s own login in this terminal. HydraDek checks again when you return.
3. Review the model and press **Enter** to use the CLI for all seven roles, including the Reviewer used by PrePR. Only this connection is enabled for automatic routing. Press **n** for a task or **m** to choose different models and reasoning effort. Setup sends no test prompt.

**Esc** defers setup. Press **Enter** on the empty board to return. To verify or edit a CLI later, open **Esc → Subscriptions & API keys**, select a CLI and press **Enter**. Rechecking an existing connection keeps model assignments and routing preferences.

The executable path, model catalog, routing preferences and shortcuts are saved once per user in `settings.json` under `%LOCALAPPDATA%\hydradek` (Windows) or `${XDG_STATE_HOME:-~/.local/state}/hydradek` (Linux). `HYDRADEK_HOME` overrides that directory. Your CLI manages sign-in. The workspace’s `.hydradek/workspace.json` contains its layout, with no credentials or connection settings.

### Windows

The MSI installs per user under `%LOCALAPPDATA%\Programs\HydraDek`. To configure Windows Terminal, open it once and run `hdek --setup-terminal`.

Setup adds the HydraDek-contrast profile and [unbinds the two shortcuts](https://learn.microsoft.com/en-us/windows/terminal/customize-settings/key-bindings#unbind-keys-disable-keybindings) **across all profiles** in the selected Terminal edition. Other terminal apps will handle Ctrl+V and Alt+Enter themselves. Standard Windows Terminal paste remains on Ctrl+Shift+V. Setup prints the settings file it selects, preferring Stable when multiple editions have settings.

Before changing existing bindings, setup saves the original file next to it as `settings.json.hydradek-<id>.bak`. To undo, copy the original entries for those two keys from the backup into the current settings. This preserves unrelated edits made since installation.

### Linux

Run `hdek-setup` inside your GNOME desktop session. Clipboard support uses `wl-clipboard` on Wayland and `xclip` on X11. Use `hdek` in your current terminal or `hdek-gnome` to open a dedicated GNOME Terminal profile with a block cursor and live font switching. GNOME Console uses its built-in shortcuts and font.

GNOME Terminal shortcut changes apply across its profiles. Setup only changes actions occupying Ctrl+V or Alt+Enter. It moves paste to Ctrl+Shift+V and fullscreen to F11 when available. Other conflicting bindings are disabled. The installer prints the backup path if it changes any shortcuts. Use `hdek-setup --restore-keys PATH_TO_BACKUP` to restore them. The restore skips shortcuts you subsequently edited.

## Local voice input

Select an agent or open a text field and press **F8**. Wait for the microphone meter, speak, then press **F8** again. The transcript goes into the draft at the original cursor or selection. Edit it before sending with **Alt+Enter**. **Esc** discards the recording or cancels transcription and keeps the draft. API key fields disable dictation.

**Esc → Settings → Voice input → Enter** opens a scratch field for testing without sending anything. **Keyboard shortcuts → Dictate** changes the key across editors. Choose F5–F12, optionally with Shift.

On first use HydraDek downloads the 465 MiB multilingual [Whisper Small model](https://huggingface.co/ggerganov/whisper.cpp/blob/main/ggml-small.bin) and checks its SHA-256. Press **F8** again when ready. The model lives in `voice/ggml-small.bin` under the per-user HydraDek directory.

Each recording uses the system microphone for up to two minutes. The local CPU helper picks English or French from the opening speech and transcribes in that language. Start another recording to change languages. Audio stays in memory. The microphone closes before transcription and the model unloads after three idle minutes. Only draft text that you choose to send goes to the agent.

The packaged x86-64 helper requires AVX2. The Linux helper targets glibc 2.28 or newer with desktop audio. If the meter stays flat, check the default input device and microphone permissions.

## Reading the top bar

**CPU**, **MEM** and **GPU** show recent activity as solid columns. Taller columns mean higher usage. **TOK** and **WK** fill from left to right with a shaded edge and change color at 85% used.

**TOK** shows how much of the selected agent’s context window is full. The bar fills from left to right. **60k/80k** means about 20,000 tokens remain. The reading can fall when the provider compacts a conversation.

HydraDek uses the window reported by the CLI, then the selected model’s catalog entry if available. For Claude Code, TOK includes input and cache reads and writes for the latest request. On supported CLIs, HydraDek asks the running session for a local window summary. A resumed subtask keeps its reading while Claude resolves the model name.

**WK** shows the percentage of the selected agent’s provider-wide weekly allowance used. Codex and Claude Code can supply a seven-day reading during a run. When selected, the built-in Codex and Claude Code subscriptions refresh in the background if the last reading is missing or over five minutes old. Claude Code uses its built-in `/usage` report in a temporary directory with tools and session saving disabled. WK shows the all-models weekly allowance. The refresh sends no task content and starts no model turn. Missing and expired readings appear as **--**.

### Inspect a conversation

Select the Leader or a subtask and press **v → Context**. The Task heading names the task, and the Context row names the conversation. Opening the viewer is local and works during an active turn.

- Each cell in the ASCII map represents about 1% of the window. The CLI supplies the token count and any available breakdown by cached input, new input and output. Claude’s reading covers input only.
- **Observed text** compares the size of prompts and instructions, tool results and replies seen by HydraDek. These byte counts start when tracking begins and reset on detected compaction. HydraDek saves counts without storing tool output. Older sessions show saved text by author until a new reading arrives.
- **Local history** lists the five largest saved messages, including older turns the provider may have summarized.

Press **C** or click **Compact** to ask the original CLI to summarize just this conversation. The other agents and the full local history stay intact. The token count may show **--** until the next provider reading. **Esc** returns to Actions.

## Start a board

Open a terminal in the folder containing your repositories and run `hdek`.

Each launch folder has its own board. HydraDek searches that folder for repositories and creates `.hydradek/workspace.json` there on startup. Launch from the same folder again to resume its board.

To open a different board, launch HydraDek from that folder or use `hdek --workspace FOLDER`. **Esc → Workspaces** lets you save or apply a template. Settings, connections and templates are shared across folders.

Install Git and log into the CLI you want to use. Open **Esc → Subscriptions & API keys** and select a connection with **Up/Down**. **E** edits the executable and **R** refreshes the model list. For API connections, **K** stores a key and **U** edits the URL. **N** adds an OpenAI Responses-compatible endpoint.

Press **Right** to browse models, **Up/Down** to move and **Space** or **Enter** to toggle the selected model. If the list is empty, **Right** requests it from the provider. Press **Left** or **Esc** to return to the provider list, where **A** enables or disables the whole connection for the harness and **R** refreshes the models.

Only checked models appear in the model pickers, including Agent Override, task overrides and PrePR’s Reviewer model. **A** controls automatic routing separately. You can still choose checked models manually when the provider is disabled for the harness. Changes save automatically, preserve existing assignments and leave active runs alone. New models start checked.

The Anthropic connection uses Claude Code. Saved keys are bound to their connection. Linux key storage uses `secret-tool`. Alternatively, set `OPENAI_API_KEY` or `ANTHROPIC_API_KEY` for those API connections.

Create a project with **o** or start directly with **n**. Describe the task and send with **Alt+Enter**. A new provider asks for approval. The agent discovers local clones and attaches the worktrees it needs. For a GitHub repository that is missing locally, include its exact owner/repo or GitHub URL. HydraDek reuses a matching origin or downloads a clone and creates the task worktree automatically. No registration is required. Choose a trusted folder and verify the checks in **g** and **r**. See [the harness guide](harness.md) for model routing, tool permissions and review feedback.

| Board key | Action |
|---|---|
| Tab, Shift+Tab, 1–9, 0 | Select a project |
| Up, Down | Select an agent |
| o, Shift+O | Create or edit a project |
| n, u, Shift+F2 | New task, new subtask, edit the selected row |
| F2 in a task, project or agent form | Cycle colors, including None |
| F3, F4 in a new task | Choose a model, then cycle its effort before starting |
| F3 in an agent form | Cycle symbols, including None |
| v → Context | Inspect the selected conversation. Press C to compact it when idle |
| v → Task color | Press Enter to cycle the current task’s color |
| Enter, Alt+Enter | Type beneath the conversation, then send or steer. Enter adds a line while typing. Esc cancels |
| Ctrl+V | Paste text into any field, or attach images to a message |
| Page Up / Page Down while typing | Scroll the conversation without moving the caret |
| Shift+N | Inspect or append notes |
| m | Open Models, also available from the Esc menu. Agent Override sets one model for all tasks, including PrePR |
| Left / Right in Models | Change and save reasoning effort immediately |
| Enter in Models | Browse models. Tab and Shift+Tab jump between providers. Enter selects and saves. Esc goes back |
| p, g, t | Plan, Git history, foreground task shell |
| r | Snapshot the selected task in PrePR, even while its agents work |
| Alt+B, Alt+R | Return to Tasks or the selected task’s saved PrePR |
| v | Project and task actions |
| z | Show or hide completed and cancelled tasks alongside active work |
| Delete, Shift+U | Remove from board, restore last removal |
| ? | Open keyboard shortcuts |
| Esc | Go back or open the main menu |
| Ctrl+C | Copy selected text. With no selection, cancel the editor or exit the board |
| Ctrl+click | Open a web link, source location or attachment |

Project tabs show one dot per running agent. Zero is blank, one through eight use ⠁ ⠃ ⠇ ⠏ ⠟ ⠿ ⡿ ⣿ and nine or more use `*`. Change the display in **Esc → Settings → Project badges**. Use **Activity marker** in the same menu to select a spinner.

Use either **Left Alt+Enter** or **Right Alt+Enter** to send or save. Text fields also accept **Ctrl+Alt+Enter** for keyboards that report Right Alt as AltGr. In a multiline draft, **Enter** inserts a newline.

Use **Esc → Settings → Keyboard shortcuts** to remap actions. **Tab** switches between board and PrePR bindings. To restore a section, select its last row and confirm. Other sections keep their custom keys. Use **+** and **-** for font size in a foreground Windows Terminal titled HydraDek. On Linux use your terminal’s font shortcuts.

## Slash commands

Type **/** on the task board or at the start of a new task, agent message or free-form reply to an agent. The list follows the selected connection. Type to filter, use **Up/Down**, then press **Tab** or **Enter** to complete the name. Add arguments and press **Alt+Enter** to send. **Esc** hides the list and keeps your draft. Put a space before the slash to send a command as ordinary text.

| Command | Effect |
| --- | --- |
| `/help`, `/skills` | Browse commands or just the CLI entries. |
| `/model`, `/effort` | Open the task override picker or reasoning settings. |
| `/status`, `/diff` | Show the current model and usage or open the task snapshot in PrePR. |
| `/notes` | Send the selected agent its session notes. |
| `/plan <goal>` | Ask the agent to write a plan in `spec.md` without implementing it. |
| `/compact`, `/clear` | Summarize the selected conversation on the same connection. Both keep local history. Claude accepts extra instructions. |
| `/review [focus]` | Start an inline Codex review of the task worktrees. |
| `/context`, `/usage` | For Codex, open Context or show usage readings. Claude provides its own commands when available. |

**Codex** lists enabled skills and accepts them as structured skill inputs. Personal Markdown prompts in `$CODEX_HOME/prompts` or `~/.codex/prompts` appear as `/prompts:name`. Arguments support `$ARGUMENTS`, `$1` through `$9`, named values such as `FILE="src/main.rs"`, and `$$` for a literal dollar sign. Prompt text is sent to the selected model. HydraDek does not evaluate shell expressions in a prompt.

**Claude Code** lists commands, user skills and custom commands exposed by the CLI's noninteractive interface. HydraDek reserves `/clear` for compaction and never sends Claude’s native clear command. Other commands with the same name as a HydraDek shortcut appear under `/claude:name` or `/skill:name`. Interactive terminal menus may be unavailable.

Lists load in the background. A custom CLI needs approval on the task before discovery. Wait for the active turn to finish to run another CLI command. While the agent works, you can still steer it with an ordinary message. In PrePR comments, replies and feedback, completing a skill inserts an editable reference for the Reviewer. The discussion stays attached to the snapshot.

If a question arrives while you type, keep writing. **Alt+Enter** sends your message once. The agent considers it and asks again only if it still needs an answer. **Esc** discards your draft and shows the pending question. Messages never grant or deny permission. A new provider still needs your approval before it receives either message.

## Selecting text and opening links

Your messages have a blue **You** label and a shaded background. Agent replies start with the agent’s name in green. When a message extends above the conversation, the speaker stays visible at the top. Selecting text across messages copies the body text without the speaker labels.

Read messages and review replies with **bold**, *italic* or ***both*** using Markdown. Wrap words in `**double asterisks**` or `*single asterisks*`. Underscores work too. Drafts and code keep the literal markers. Selecting and copying a rendered phrase copies its visible text.

Markdown headings appear in bold light blue. The reader hides the heading markers and keeps the original Markdown in the editor.

Markdown tables align to the available space. Long cells wrap within their column. In a narrow pane, each record stacks its labels and values.

Drag over text and press **Ctrl+C** to copy it to the system clipboard. **Esc** clears the selection. In PrePR, start on the code to copy one side of the diff without its line numbers. A drag covers visible rows. Scroll to the section you want first.

In a text field, use **Shift+arrows**, **Shift+Home** or **Shift+End** to extend a selection. **Ctrl+A** selects the entire field, including text outside the viewport. Typing or pasting replaces the selection. Masked API keys cannot be copied.

**Ctrl+click** a light blue link to open it. Conversations and inline review replies show Markdown link titles. Hover to highlight a link and preview its destination in the footer. Terminals with pointer shape support also show a hand. Local HTML pages, images and PDFs open in their default desktop apps. This works for task files, workspace files and newly attached documents. Source code stays in the line-numbered preview. On Linux, HydraDek uses `xdg-open`.

On Windows, **Ctrl+click** an `.exe` link in a task to see the program name and full local path. Press **Y** to run it from its build folder, **F** to show it in Explorer or **Esc** to cancel. Only run programs you trust. Your draft stays open. Links to archives such as ZIP and TAR.GZ show the file in Explorer. On Linux, archive and Windows executable links open the containing folder. Attachments keep their preview behavior.

Use the arrow keys, Page Up, Page Down or the mouse wheel to read the file. **Esc** returns to the conversation and keeps your draft. The read-only viewer looks in the task’s worktrees first, then in the workspace. It supports UTF-8 text files up to 2 MiB.

## Dropping files and pasting text

Drop one or more files from your file manager onto the terminal. Select an agent first, or drop them into a task description, message or PrePR comment. Wait for the attachment labels, check the draft, then press **Alt+Enter** to send. Backspace after a label or Delete before it removes the staged copy.

Terminals can deliver drops as quoted paths, file URLs or a burst of keystrokes. A terminal paste containing only existing absolute file paths can look identical to a drop. Use HydraDek’s **Ctrl+V** to paste a plain-text path literally. If the terminal does not forward drops, copy the files in the file manager and use **Ctrl+V**.

**Ctrl+V** pastes at the block caret in every text field. Single-line fields scroll horizontally and turn embedded line breaks and tabs into spaces. Multiline fields keep line breaks, tabs and indentation. Pasting leaves the text in the editor for you to check.

For messages, you can also paste screenshots or copied files. Repeat to mix files and text in one draft. Pasting with an agent selected on the board opens the message editor.

Your terminal must pass **Ctrl+V** through to HydraDek for images. If only text arrives, run the [terminal check](#install) for your platform. Portable launches skip shortcut setup.

Images appear as compact local links such as **[Image #1]**. Other files have a numbered label with a shortened filename. Ctrl+click a text attachment to preview the staged copy. When you send, the CLI receives images as image inputs and other files as references to their local copies. Its permissions and available tools determine what it can read. In-turn tool questions and approval dialogs only accept text.

**Sharing within a task** starts when you send with **Alt+Enter**. The Leader, subtasks, monitors and PrePR can open sent files in `./.hydradek-attachments/` from the task’s working directory. You can paste into any of their conversations. These local copies sit outside the repository checkouts. Only the direct recipient gets the image automatically. Other agents can read relevant files on demand using their configured provider. Unsent drafts stay out of the folder. When you resume an older task, HydraDek restores available files from its sent messages.

Text keeps indentation, tabs, line breaks, Markdown and trailing spaces. Tabs display at four-column stops. Windows line endings become LF. Fonts, rich-text styling and HTML layout are not imported.

Submitted copies stay in the local HydraDek data folder under `attachments` for history. Templates exclude attachments. HydraDek recognizes PNG, JPEG, GIF and WebP images and converts Windows bitmap screenshots to PNG. One message can include up to 16 files totaling 32 MiB. Provider and model limits can be lower.

## Working with multiple agents

Press **u** to add a subtask beneath the Leader. Name it, press **Enter**, then type the assignment and send with **Alt+Enter**. Each subtask has its own agent. On its first turn it gets the task title and a short update from its teammates. On later turns it gets only changes since its last update. Each task has its own [shared context](harness.md#shared-task-context).

If an agent asks a question after a progress report, the report stays in the conversation. The question opens in the usual choice dialog. Press the letter beside an answer or **O** to write your own. After **Esc**, select the waiting agent and press **Enter** to reopen it.

## Static checks

Open **Esc → Settings → Static checks**. **Space** toggles a check. **Enter** replaces it with a program and arguments, for example `ruff check --no-cache .`. Save with **Alt+Enter**. **R** restores the selected check. Settings apply on the next run.

Five read-only checks ship in the HydraDek binary. They work offline and use no model. The source scans cover changed files in common C-family languages, Go, Python, Rust, JavaScript and TypeScript.

| Check | What it measures |
| --- | --- |
| Lint | Conflict markers, trailing whitespace and mixed indentation |
| Cyclomatic complexity | Estimated branch count per function, flagged above 10 |
| Code duplication | Repeated blocks of eight significant lines within a changed repository |
| Dead code | Potentially unreachable statements after unconditional exits |
| Dependencies | Missing Cargo registry checksum metadata, insecure npm URLs and missing npm registry integrity metadata in root and changed lockfiles |
| Type checker | Installed Cargo, tsc, mypy, Go vet or dotnet selected from project files |

Turn on **Trust workspace** once per workspace to run installed compilers and your custom commands automatically. These programs may execute project code or plugins with your permissions. Custom commands run from each changed task worktree. Quote paths with spaces. Use an executable on PATH or an absolute path. On Windows use a native executable. Keep credentials out of commands and diagnostics. A custom check reports success on exit code zero.

The bundled checks are narrow heuristics. They do not prove type safety, identify every unused symbol or check for known vulnerabilities. For advisory coverage, trusted workspaces also use an installed [OSV-Scanner with its offline database](https://google.github.io/osv-scanner/usage/offline-mode/). HydraDek downloads neither tools nor databases.

HydraDek posts the results and a detailed report link in the Leader conversation. Review continues even when checks fail. From **PrePR → Ctrl+S**, press **V** to inspect results or **R** to rerun checks on all changed task worktrees. This also works with a model override. **Esc** returns to Submit. Results are marked outdated if the reviewed diff or check settings differ. You decide whether to proceed.

### Verifying behavior

The Leader writes a `Verify:` line in `spec.md` when a change affects a user-facing flow. For example, `Verify: CLI export an empty folder`. The Verifier runs an isolated local exercise and reports expected and observed behavior. It should capture a screenshot for visual changes where supported. If it cannot run the scenario, the Leader sees a blocker. No automatic installation or deployment is authorized.

Choose the Verifier model and effort under **m → Verifier**. Existing six-role configurations inherit the Tester selection on upgrade. Change it independently at any time. The Verifier counts toward the existing subtask limit and moves to History on success.

A failed, missing or outdated independent check remains visible across restarts. Ask the Leader to reverify after addressing the cause. Full regression alone cannot clear a failed review. **PrePR → Ctrl+S** keeps the manual decision and warns about incomplete evidence.

### Verification and exit paths

In **Esc → Settings → Static checks**, select **Verification**. Press **Space** to cycle modes. On a repository row, **P** marks its test command independent. Adjacent marked commands may run in pairs. Leave repositories sharing ports, output folders, hardware or global state serial. Trust is still required. Start with **Report** and inspect a real result before enabling **Required**.

| Mode | When a test fails |
| --- | --- |
| Off (default) | The existing static analysis and agent workflow continue as before. |
| Report | HydraDek runs the configured tests and displays failures. The agent can finish. |
| Required | A failed implementation returns for repair or ends Blocked. Agent pushes need a matching pass. You retain manual Complete and Submit. |

1. Find each source repository below **Resume acceptance items**. Press **Enter**, enter one executable with arguments, and save with **Alt+Enter**. For this project use `cargo test --offline --locked --features fixtures` after fetching dependencies. Use native executables on Windows. No shell expansion takes place.
2. **Space** explicitly excludes or includes the repository. **R** clears its profile. Missing profiles show a gap. An excluded repository has no test pass. Profiles follow the source checkout across task worktrees.
3. **End** selects **Trust workspace**. Enable it only when you trust every project in this workspace. Test commands execute local code with your permissions. Trust and verification are separate. Keep secrets out of arguments, output and test fixtures. **Test timeout** accepts 1–7200 seconds per repository and defaults to 300.
4. **Secret paths** and **Protected outputs** take comma-separated relative paths or names, for example `.env, private/config.json` or `src/generated`. Matching uses whole path components, ignores case and accepts either slash. No wildcards. These checks operate in Report and Required. Changed secret files prevent capture. Remove the sensitive change before review. A protected output change fails verification. Use a project regeneration check when legitimate generated changes belong in Git.

The board shows the last recorded result. Check **PrePR → Ctrl+S → V** for details or **R** to rerun on the worktrees. Changes to inputs invalidate previous results. A partial selection or mismatched tree gets a warning on manual confirmation. Closing the task does not turn a failure into a pass.

**When blocked**, inspect the first failure and linked report. Fix the prerequisite or supply a new direction. A test failure allows at most two repair rounds per user turn. Identical results, missing tools, timeouts and unavailable trust can stop the turn sooner. Stop, pause and new directions interrupt checks. Switch to **Off** to disable verification on subsequent runs without removing profiles.

### Continuing a long task

Enable **Resume acceptance items** with verification. Under `## Acceptance criteria` in `spec.md`, use a unique short ID per item. For example

```md
- [parse] Parser regression passes @tests
- [preview] Inspect the rendered preview on a narrow terminal
```

Use `@tests` only for an item covered by the configured suite. A matching pass can advance the next such item. Press **p** to see the next item, then **V** and type its ID to record your own assessment. This never overrides required tests. Editing the spec starts a revision. Resume checks compare the current worktrees and previous evidence. For a trusted resumed task, the configured suite serves as its smoke check.

## Harness subtasks

Start a task with **Research** or **Investigate** to explore an idea without enabling edits. HydraDek gives agents read-only access to the listed repositories. When the Leader proposes implementation, press **Y** to allow local work on this task. **N** and **Other** keep it read-only. An explicit stop sent to the Leader interrupts delegated work. Sending “stop, research only” also restores the approval requirement.

Each project has a local feature development branch per repository. Coding tasks branch from it. HydraDek combines the Coder and Tester changes in the task checkout, checks the integrated result and advances the project branch locally. If the Leader needs to resolve a conflict, review the proposed patch before approving. Declining leaves the conflicting versions separate. Publishing still takes a separate action.

For coding tasks the Leader writes `spec.md` in the shared task folder. Press **p** to read it or **e** there to edit it. The spec lists acceptance criteria, the planned blast radius and how to check the change. An existing `PLAN.md` is copied forward once.

**Coder** and an independent **Tester** can work in parallel on separate files. Tester checks the finished code. Local static tools and a separate **Reviewer** assess the changes. For small, low-risk changes, HydraDek runs focused tests and independent review first. **Ctrl+S** in PrePR starts the deferred full suite before Submit. The Leader also requests it before deployment. Required checks still run during the task. Larger or higher-risk changes receive broader verification. Ask the Leader for progress at any time. New directions take effect at the next handoff. Each agent row shows its model, effort and status. Select it and press **Enter** to steer it. Open PrePR yourself when ready.

The Leader can send a failed check back for another fix without asking you to renew the assignment. If two retries repeat earlier results, HydraDek stops further delegation for that turn. The Leader can explain the blocker or summarize a verified result. Deployment requires its own decision after verification.

If an older build marked the Leader **Done** with `deploy` as the last unanswered message, select that Leader and close HydraDek. Run `hdek --resume-deploy TASK_ID` in the workspace. It checks the selected task once, even if you sent the request twice. After regression passes, HydraDek asks before a local install and restart. Changing the candidate invalidates approval. A normal launch never retries deployment.

Successful lead-assigned research and monitors move to **z** History after reporting back. An open conversation stays on screen until you leave it. Code, tests and review stay available for follow-ups while space permits. Blocked work and manually created subtasks stay visible.

The Leader sees which subtasks are available and what they last worked on. For example, a follow-up review called **Verify** can continue **Audit** under its original name, with its conversation intact on the same provider. Ask the Leader for an independent second opinion if you want a fresh conversation. Subtasks you created with **u** stay under your control.

For detailed findings, the subtask writes a short summary for the Leader and keeps the full answer in its own conversation. **Ctrl+click** **Full report** in the Leader’s conversation to open the saved Markdown. The Leader can read the same file when it needs evidence. If a summary or file is missing, HydraDek forwards the whole answer.

When a subtask started by the Leader fails or needs information, its row shows **Blocked**. The Leader receives the findings and missing details, tries to resolve them, and asks you only for decisions it still needs. A run you start directly can ask you questions. Requests for provider or command permissions still require your approval.

Ask the Leader to monitor a build. A separate subtask runs on the Watcher route. Select it to see readings together in a **Monitor log**. Keep talking to the Leader while it runs. The Leader receives a brief final result and can resume dependent work automatically.

Use **Esc → Settings → Harness subtasks** and **Left / Right** to set how many automatic subtasks can run at once per task. The default is five, including monitors. Finished subtasks free their slots immediately. The Leader can reuse them for further fixes, tests and review. Zero turns delegation off. Manually created subtasks and PrePR are separate.

Press **m** on an agent to open its model and effort settings. **/effort** opens the same role when no override is active. **Esc → Models** starts at Agent Override. Changes save automatically.

| Role | Handles |
| --- | --- |
| Leader | Research, implementation approval, spec.md, delegation and proposed conflict resolutions |
| Planner | Optional read-only planning support for the Leader |
| Coder | Production changes on a temporary branch |
| Tester | Independent tests on a separate branch, validation and regression |
| Verifier | Exercises observable behavior on the combined build |
| Reviewer | Code review, blast radius, PrePR discussions and commit or PR drafts |
| Watcher | Monitoring and long waits in the background |

Git combines branches and static tools run checks without a model. A task or global override runs directly.

## Choosing a model

While writing a new task with **n**, press **F3** to browse checked models grouped by provider. Use **Up/Down** to choose a model or **Tab** to jump to the next provider. Press **Enter** to return to the draft with your selection. **F4** cycles the selected model’s effort. The draft shows the model and effort that will handle your first message. Only **Alt+Enter** starts the task.

**Esc** in the picker keeps your previous choice. Select **Use Settings** to inherit the global override or automatic routing.

- **v → Model override** sets a model for the selected task. All its agents and PrePR use that model. Select **Use Settings** to clear the task choice.
- **Esc → Models → Agent Override** sets one model for all tasks without their own override. **m** opens the same Models page. Choose **Disabled** to clear the global override. The Effort column stays blank until you select a model.
- With neither override set, the harness selects models by operation and PrePR uses the Reviewer row.

Press **Enter** to open the grouped list. **Up/Down** moves through models across providers. **Tab** and **Shift+Tab** jump between groups, and **Ctrl+R** refreshes the highlighted provider. Press **Enter** to select a model. Back on its menu row, **Left / Right** changes effort. Both choices save automatically. Overrides take effect on the next run. Steering an existing run keeps its current model.

An override runs the selected model directly, without lead routing, specialist calls or automatic provider fallback. Connection approvals still apply. Old per-agent pins do not become task or global overrides automatically.

## Connection recovery

If a Codex or Claude Code session expires, the **Sign in required** dialog names the provider, task, agent and model. Press **Enter** to sign in with that CLI. Once the CLI confirms sign-in, HydraDek retries the interrupted work once on the same connection. One login can unblock several agents.

**Esc** defers sign-in. In the same HydraDek session, press **Enter** on the affected agent or verify the connection in **Subscriptions & API keys**. Pausing or cancelling a task clears its pending retries. If a tool was still running or delivery was uncertain, check the last action before resuming manually.

**Reconnecting** means the provider CLI is handling a dropped connection. **Retry 8s** shows the time before HydraDek tries again. You can send another message while waiting. Choose **v → Pause** to stop retries for the task. These indicators also appear in PrePR discussions.

HydraDek retries temporary network failures up to eight times with delays from two seconds to one minute, using the same provider and model selection. If the CLI rejected the request before starting, HydraDek keeps the original prompt and attachments. For accepted turns it reopens the same conversation and asks the agent to verify progress before continuing. Unconfirmed delivery, an outstanding tool call, or an approval in the turn stops automatic retries. Check the last action before sending a follow-up. Sign-in, billing and permission errors require attention.

**Quiet 1m** means the CLI has sent no progress for a minute. After ten minutes of silence HydraDek stops the turn and keeps its conversation. **Tool 1m** means a tool is still open. A quiet build or monitor can keep running.

## Project and task actions

Press **v** on the board and **Home** to jump to **New project**. **Edit project** changes the current tab’s name and color. **Remove project** asks for confirmation and leaves worktrees on disk. If the last removal was a project, **Restore project** brings it and its tasks back. The menu also works when the board is empty.

Press **v** on the Leader to manage its task. On another worker the menu opens on **Sub-task**. Context, editing, notes, stop and removal in that section target only the named worker. The **Project** and **Task** sections keep their wider scope. **Context** applies to the selected conversation alone. **Pause** stops active agents. **Resume** asks those agents to continue their conversations. **Complete** marks finished work done once agents stop. **Cancel** asks for confirmation before stopping agents and marking a task cancelled. Both outcomes keep the messages, branches and worktrees.

Press **z** to include completed and cancelled tasks in the sidebar. Select one with the arrow keys and choose **v → Reopen**. HydraDek automatically recreates missing worktrees from the saved local branches before returning the task to active work. Existing checkouts and local edits stay in place. Agents wait for your next message.

Use **v → Remove clean worktrees** on a finished task to free disk space while keeping its branches. If a branch or repository is unavailable when you reopen the task, HydraDek keeps the task in history and shows the error. Fix the issue and choose **Reopen** again. The retry only recreates worktrees that are still missing.

When opening an older board, HydraDek ignores the former archive flag. Unfinished tasks reappear on the board and finished tasks remain accessible with **z**. The previous shortcut for showing completed tasks now controls task history.

## Review

Press **r** on any agent to capture the changes currently on disk across that task’s worktrees. Agents keep working. PrePR stays on the saved files, including files you open later. **Shift+R** takes another snapshot, and **Alt+R** reopens the last saved one. If you open PrePR before the first edit, use **Shift+R** once there are changes.

Repositories are read in parallel. A snapshot covers a short interval, so edits across repositories may be captured at slightly different times. If a concurrent save or commit interrupts a read during a run, HydraDek retries that repository once. A failed capture leaves the previous review available.

PrePR starts with tests hidden. Press **Shift+T** for tests only or **t** for code only. Press the active filter again to see all files. Filters affect the view only. Submit still includes the full review.

**Right** moves from the file list into code and **Left** moves back. In split view, the arrows move through Files, Old and New in screen order, skipping empty sides. **Up / Down** moves through files or lines in the selected column. Use **[** and **]** to change files and **1**, **2**, **3** for side by side, unified or raw views. **Page Up / Page Down** expands up to 20 lines in the chosen direction. **v** marks a file viewed.

Press **Enter** on a line to start a discussion or continue the newest open thread on that side. The composer opens below the code. **Enter** adds a newline, **Ctrl+V** pastes text or images, **Esc** cancels and **Alt+Enter** sends directly to PrePR. The reply appears beneath the line. Use **c** for a separate thread on a line that already has one, or **Shift+C** for a whole-file note.

On refresh, unresolved comments and replies follow unchanged lines to their new positions on the same side of the diff. File notes follow the file. If a line changes, disappears or cannot be matched reliably, **d** shows the thread as **Outdated** with its original line. Removed files keep their threads there too. You can still reply or resolve the thread. **Enter** on a current thread jumps to its line. Resolved comments stay in history.

If the reviewer is busy, messages show **Queued** and send automatically on the next turn. You can switch projects while waiting. Open **d** for full threads, including older replies. Scroll with **Page Up / Page Down**, press **a** to reply, **Alt+Enter** to send or **x** to resolve or reopen. Answers, clarification requests and blockers stay open. **Shift+F** remains available for manually retrying unsent threads or sending general feedback.

The agent can request resolution for an edit it made. HydraDek checks the new local commit and the file against the reviewed snapshot, then publishes the updated task snapshot and closes just the verified threads. A new snapshot waits for an active draft before replacing the diff. Refreshing, marking viewed or finishing a run never resolves a thread by itself. Only unchanged files retain their viewed marks. **Shift+A** opens the review agent’s full conversation.

**e** opens the current worktree file in `VISUAL` or `EDITOR`, defaulting to nvim on Windows and vi on Linux. It may have changed since the snapshot. Use **Alt+B**, then **v → Complete** to finish a task.

## Submit from PrePR

Press **Ctrl+S** in the file list or code view to open Submit. All changed repositories start selected. Use **Up / Down** and **Space** to change the selection. The unviewed count includes hidden tests. Open discussions stay open. Review these counts before continuing.

| Key | What happens after confirmation |
|---|---|
| A | Make one local squash commit per selected repository |
| B | Commit and push the task branches to origin |
| C | Commit, push and open a GitHub pull request per repository |
| D | Commit, push and open a draft GitHub pull request per repository |

The editor opens immediately with a local draft. If you chose a Reviewer model or set an override, PrePR sends it the task title and excerpts of the selected diffs to refine untouched drafts without asking again. If the provider chooses the model and the task has yet to approve that connection, press **Y** to use it or **N** to keep the local draft.

Edit the first line and the short bullets below it. For a task named `#1234 Fix stale results`, a typical message might read

```text
[#1234] Fix stale results - cancel old queries

- Cancel pending requests
- Test rapid input
```

Without a ticket number, the title starts with the task name. Use **Tab / Shift+Tab** to switch repositories. The commit and its PR share the edited text. Press **Alt+Enter** to preview all selected messages and destinations, **N** to edit again or **Y** to submit. After success, **Esc** returns to PrePR. **C** completes the task if you submitted all repositories.

Wait for the task’s agents to finish before submitting. If files have changed, use **Shift+R** to review the latest snapshot. Submitting combines agent commits and the reviewed working changes into one commit on each selected task branch. The original checkout stays on its branch. HydraDek saves the previous tip under `refs/hydradek/before-submit/task-<id>/<old-commit>`. It uses Git’s `commit-tree` without running commit hooks.

Pushes use the configured origin and never force-push. PRs require a github.com origin and an authenticated GitHub CLI (`gh`). Check the result for commit IDs, pushes and PR links. If a later operation fails, earlier successful operations remain in place.

## Data and compatibility

Codex agents, specialists and PrePR use a separate session folder and index under `~/.codex/hydradek` (or the `hydradek` subfolder of your existing `CODEX_HOME`). New conversations stay out of desktop Recents. HydraDek applies these settings only to the Codex processes it launches.

Sign in once with your regular Codex CLI. For a file-based login, HydraDek links the existing login, its lock and your configuration file. Codex handles credential refresh. This requires file symlinks (Developer Mode on Windows). If sharing fails, HydraDek reports an error and keeps your histories separate. API endpoints and custom CLI wrappers get separate profiles under the HydraDek data directory without a link to your subscription.

When upgrading from a build that used desktop history, preserve each existing HydraDek session log in the same dated subdirectory under the private profile’s `sessions` folder. Verify that the private copy resumes before archiving the desktop entry. HydraDek leaves desktop chats alone at startup.

This release starts separately from the Python board. It does not migrate or overwrite its active agents, worktrees, credentials or reviews. Pick a new task when trying the real Rust board. Avoid assigning the same active work to both boards. The new user directory defaults to `%LOCALAPPDATA%\hydradek` on Windows and `$XDG_STATE_HOME/hydradek` or `~/.local/state/hydradek` on Linux. Override it with `HYDRADEK_HOME`. The Git-ignored workspace file contains a layout summary. The full state stays in the user directory and is keyed by the workspace’s absolute path. Copying the layout file alone does not transfer a board.

Task and PrePR views share a native terminal process. Opening a foreground shell or editor temporarily suspends interaction with the board. The review database is local. This preview does not provide the previous external PrePR server, watcher, phone preview or legacy tmux pane management. Model lists, reasoning effort and approval support depend on the CLI and endpoint. In-flight provider settings take effect on the next run. Historical cost reporting and price-based fallback ranking are outside this preview.

## Build and verify

Use a recent stable Rust toolchain with edition 2024, a C compiler and Git. No GUI toolkit or server is needed. For optional voice support also build the [native helper](PACKAGING.md#build-from-a-clean-release-commit).

```sh
cargo build --locked --release --bin hdek
cargo test --locked --release --features fixtures
cargo clippy --locked --release --all-targets --features fixtures -- -D warnings
bash tests/install-linux.sh
cargo run --locked --release --example benchmark
cargo run --locked --release --example benchmark -- --modified
cargo run --locked --release --features fixtures --example paint -- PATH_TO_REVIEWS_SQLITE SNAPSHOT_ID
```

The CLI fixtures run offline and only build with the fixtures feature. The synthetic benchmark uses a disposable Git repo with 1,855 files. The mixed case has 1,402 deletions, 305 additions and 148 moves. The alternate case modifies all 1,855 files. Capture, SQLite publication, metadata loading and file selection with histogram diff are timed separately. The paint example measures a 194×51 Ratatui test terminal including layout, highlighting and cell updates. Its timing excludes physical terminal latency.

## License

Copyright © 2026 demo-kode. HydraDek is free software under the [GNU General Public License, version 3 only](LICENSE). It comes without warranty. The [third-party notices](THIRD-PARTY.txt), [Prompt Terminal attribution](PROMPT-TERMINAL-LICENSE.txt) and bundled font licenses cover their respective components.

Each public binary release should include its matching source archive, build scripts and dependency sources. See [packaging](PACKAGING.md) for build and publication instructions.
