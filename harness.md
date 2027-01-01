# HydraDek harness

The board maintains one conversation per agent. The configured CLI discovers repositories through HydraDek’s local MCP server. Tasks get separate Git worktrees. The harness gives Coder and Tester isolated branches and checks their combined changes.

## Routing

The Leader handles research, writes the spec and proposes merge resolutions. Planner provides optional planning assistance. Coder implements, Tester writes and runs independent tests, Verifier exercises the integrated result and Reviewer examines the diff and blast radius. PrePR uses the Reviewer choice for feedback and submission drafts. Watcher monitors background operations. Git and static tools run without a model.

Press **m** on a worker to jump to its row. Model and effort settings are stored by role, independent of screen order.

- **n → F3** sets a task override before the first run. **Enter** selects a model and returns to the draft. **F4** cycles effort. **Alt+Enter** creates the task with the override already applied to the initial request.
- **v → Model override** applies to every agent in the task, including PrePR. Choose **Use Settings** to inherit the global choice again.
- **Esc → Models** or **m** opens Models. Set **Agent Override** for all tasks without a task override, including their reviews. Choose **Disabled** to return to the saved routes.
- Press **Enter** to browse models grouped by provider. **Up/Down** moves through the list. **Tab** and **Shift+Tab** jump between groups. **Enter** chooses a model and **Esc** cancels browsing. On the menu row **Left / Right** changes effort. Changes save automatically and apply to the next run.
- An override runs the chosen model directly without lead routing, specialist calls or fallback. An unavailable model stops the run. Existing runs keep their model until they finish.
- In **Esc → Subscriptions & API keys**, **A** enables or disables the selected provider for the harness. Only the CLI chosen at first setup starts enabled. **Right** opens the provider’s model list. Move with **Up/Down**, **Page Up/Down**, **Home** or **End**, then press **Space** or **Enter** to toggle a model. **Left** or **Esc** returns to the provider list.
- Every model picker shows only checked models. **A** controls whether the harness can choose the provider automatically. A provider with the harness disabled still offers checked models for Agent Override, task overrides and PrePR Reviewer. Unchecking a model leaves existing explicit assignments in place. Recheck it in Subscriptions to select it again.
- Unchecked model names are saved separately for each connection, even when a model disappears from the catalog. New models start checked. **R** refreshes the catalog. Harness changes apply to the next run.
- With automatic routing, the Leader can ask for several helpers in parallel or request them in sequence. The harness selects the model and effort for each assignment. The Leader verifies results and finishes the task.
- Automatic operations try the preferred model, then other configured roles and enabled CLI logins. If the preferred model is excluded, remaining checked models on that connection can serve as fallbacks. A paid API connection still needs a configured role. Selection checks the executable, credentials, tool support, effort, estimated prompt size and any recent quota reset signal.
- A new connection requires approval per task. A fallback requires confirmation even for an already approved connection. Failed requests are never retried on another provider automatically.
- For an unconfigured Codex login, HydraDek can read the CLI configuration and model catalog before asking for permission. No task contents are sent during that lookup. If the provider supplies a preferred model and effort, the prompt names them and HydraDek requests those values. Missing information stays visible as “Provider decides” or “Not specified”. Select explicit values under **m** to control the next run.
- Approval and input dialogs identify the task, agent, model and effort. **Y** approves and **N** declines. A custom reply to an approval also declines it. For questions with choices, press the displayed letter, or press **O** for Other and send with **Alt+Enter**. **Enter** opens a free-form reply when no choices were offered. Press **Esc** in the reply box to return to the question.
- A new run uses the latest saved settings. An active run retains its original settings. A change of connection starts a new provider thread. Worktrees and plans stay in place.
- **Enter** on a line in PrePR opens the composer below the diff. **Alt+Enter** sends a comment, file note or follow-up directly to the task’s review agent. It uses the task override first, then Agent Override, then the Reviewer model. **Shift+A** opens its conversation.

## Research and integration

Start with Research, Investigate, or an explicit research-only instruction. Codex uses a read-only sandbox and Claude uses a restricted set of reading and web tools. Repository discovery returns existing local paths. A proposal opens an approval dialog. Only an explicit Yes enables implementation for this task. The choice persists on the board. A stop sent to the Leader interrupts the active group. An ordinary change of direction can still wait for the next handoff.

Each repository gets a local `hydradek/feature-<project ID>-dev` branch. Its ID is anchored to the first task. New task branches start there. On migration, a single existing implementation checkout can supply the initial working files. Divergent old checkouts need reconciliation. Research worktrees never seed the branch.

Coder and Tester use temporary Git worktrees with copies of the task spec and attachments. A successful worker group is merged into the task working files without staging or committing the user's index. Failed or interrupted branches remain available for recovery. HydraDek prepares the combined candidate against the latest feature tip before testing. A conflict goes to the Leader on a separate resolution branch. Only user approval permits applying its proposed patch.

The independent Tester, applicable Verifier and Reviewer check the combined candidate. If another task lands in the meantime, HydraDek combines again and rechecks a changed result. It advances the local feature ref only if the expected tip still matches. Each repository has its own Git transaction. The task checkout stays available for PrePR. Remote pushes and deployment have separate approvals.

## Delegation

For implementation tasks, the Leader coordinates the following handoffs. Questions, monitoring, research and standalone reviews can run without starting an implementation.

1. **Leader.** The Leader writes the shared `spec.md` outside the worktrees. It records scope, acceptance criteria, checks and a `## Planned blast radius` section. A Coder request without that estimate goes back to the Leader once. **p** opens the spec. Both `HYDRADEK_PLAN` and `HYDRADEK_SPEC` point to it. A legacy `PLAN.md` is preserved and copied when no spec exists.
2. **Coder.** This subtask writes production code for new features, refactors and bug fixes. Independent implementers can work on disjoint files.
3. **Tester.** When a slot is free, a separate Tester drafts tests from the spec while Coder edits production files. The Tester waits for production edits to finish before executing tests. Corrections reuse the test work.
4. **Static checks.** HydraDek runs [deterministic tools](GUIDE.md#static-checks) on the task worktrees without spending a model turn or subtask slot. Reviewer and the Leader receive a compact summary with a local report link. Tool failures, missing programs, disabled checks and skipped coverage stay visible. They never block review or Submit.
5. **Verifier.** For an observable change, the Leader writes `Verify: UI`, `Verify: desktop`, `Verify: browser`, `Verify: CLI` or `Verify: API` followed by one concrete scenario. An explicit Verifier assignment takes priority. Without a scenario, HydraDek recognizes common UI, API and CLI paths. Internal work can use `Verify: none` with an explanation. A verification gap stays visible when the model lacks a suitable local environment.
6. **Reviewer.** A read-only reviewer inspects the finished work, test evidence and tool results. Its summary compares expected and actual blast radius, including unexpected scope and remaining risk. If the summary omits the assessment, HydraDek requests it once more and flags an incomplete response.

The Leader writes `Risk: low`, `Risk: normal` or `Risk: high` in the spec. For bounded changes the harness may lower reasoning effort within the selected route. Fixed overrides keep their effort. Missing risk, sensitive changes or broad diffs use configured effort. List exclusions on a separate `Excludes:` line or in a short sentence like “No settings, installer or platform changes.” A sensitive path in the actual diff still triggers broader checks. HydraDek compares file contents at the start of implementation with the candidate, including files that were already edited on this branch. A correction within the same request goes back to independent review with changed paths, affected callers and prior findings. Optional polish stays in the report unless a specific blocker or unmet criterion justifies another edit.

With at least two slots, one independent test draft marked `Validation: READY`, one Reviewer and a focused change, HydraDek overlaps validation, static checks and a first read of the diff. A changed candidate discards speculative results. The Reviewer reconciles test, tool and applicable Verifier results before the final decision. With limited capacity or broader risk, stages run in order.

Each task keeps one `independent.json` receipt outside its worktrees. It records stage outcomes, candidate and scope fingerprints, the current exercise and elapsed times. HydraDek examines blockers in the original answer before reducing it to a summary. A missing verdict gets one clarification. Unresolved evidence blocks automated release even after restart. A Leader can request `HYDRADEK_REVERIFY` to repeat the independent checks without making another edit. This never grants release approval.

A Coder assignment schedules Tester, static checks, applicable Verifier work and Reviewer even when the Leader omits them. Each agent uses its configured route and a separate CLI conversation. A blocked, skipped or stopped agent assignment pauses dependent stages. New user directions also return control to the Leader. Worker branches isolate edits. CLI permissions still determine what each agent can access. HydraDek checks the handoff order and required sections. The reviewer evaluates their substance. PrePR and publishing remain user decisions.

**Settings → Harness subtasks** sets zero to eight concurrent automatic subtasks per task, initially five. Monitors count toward this limit. The Leader can reuse a specialist across any number of assignments. Extra foreground assignments wait in a cancellable queue. A waiting Leader shows its dependency and elapsed time. Send `Status?` during a worker run for an immediate local list of active subtasks. Longer questions still go to the Leader. A mixed assignment reserves room for foreground work before starting extra Watchers. With one slot the required roles run in sequence. Completed rows move into History as needed. Each model call still uses your configured connection and approvals. Zero or a model override runs directly. The Leader, manual subtasks added with **u** and PrePR have separate rows.

The Leader can send a failure back for correction and rerun the verification stages. HydraDek compares the worktree snapshot and static check results with the last eight rounds. For work without a snapshot it compares assignments and returned evidence. Two consecutive repeats stop automatic delegation for the current turn, including when two prior states alternate. The Leader gets one final turn to summarize the result or explain a blocker. New user messages can start another run. The workflow tells the Leader to ask separately before deploying verified changes.

The Leader returns `HYDRADEK_SPECIALIST` followed by a JSON array of assignments. Each has a short one-word name, operation, goal and optional check or evidence. A single object also works. The available routes are Coder, Planner, Reviewer, Tester, Watcher and Verifier. Model IDs in assignments have no effect. Review subtasks use the Reviewer model subject to the harness permissions. They inspect changes independently of PrePR discussions.

Before each turn that can delegate, the Leader gets a compact list of existing subtasks, their operations, availability and up to 96 bytes of their last assignment or public update. The board refreshes it between batches. Manual subtasks appear for coordination only. PrePR stays separate.

For related work the Leader can select an available specialist by adding `"reuse":"Audit"` to an assignment. Its operation must match. The existing sidebar name and conversation stay together, even if the proposed name differs. Without a preference, HydraDek favors an exact name within the operation, then the most recently active available specialist for that operation. A change of provider starts a new provider conversation.

For unrelated work or an independent second opinion the Leader can request `"fresh":true`. Successful Planner, Watcher and Verifier assignments from the Leader move to **z** History automatically. At capacity HydraDek retires a completed row before admitting another role. It keeps the conversation available for reuse. Working, blocked, paused and waiting subtasks stay visible.

### Verification boundary

[Workspace verification](GUIDE.md#verification-and-exit-paths) runs a user-configured command per changed source checkout. The six static tools remain advisory. The harness reads the command’s exit status, captures a bounded diagnostic and ties the report to the task, worktree changes, repository identities, base and head commits, trust and configuration. A second capture checks for edits while commands ran. Tester text never supplies the verdict.

For a low-risk change touching up to three paths in one repository, Tester runs affected cases and related regressions. Static checks and independent review still run. The same rule applies on a fresh task and on a branch with earlier edits. Changed or removed paths count. A missing baseline, sensitive paths, multiple repositories, an uncertain plan or broad changes trigger wider checks. Tester or Reviewer can request full regression with a standalone `Regression: FULL` line. Normal changes get full regression after review. High or unknown risk gets full checks earlier.

Required workspace commands still run during implementation. For small changes, HydraDek saves any deferred full suite with the task. **Ctrl+S** in PrePR runs it before Submit. The Leader requests it before installation or deployment and HydraDek checks it before an agent push. An enabled workspace profile supplies the command. Otherwise the independent Tester runs the suite. The harness reuses a pass only while the worktrees, commits, spec and verification settings match. Failed or outdated checks remain visible. A Tester report cannot satisfy a required workspace command. Reviewer receives the available findings even on failure. A missing required stage blocks successful completion. Direct and override runs compare the worktrees across a turn and verify changes without creating subtasks. Required failures allow up to two automatic repairs within a user turn. A new turn can resume. A blocked run, a human closing a task and a verified result remain separate.

In Required mode, an agent push needs a current pass covering its precise staged or committed tree, before and after approval. An excluded repository cannot inherit another repository’s pass. Manual Submit shows scope warnings and keeps the existing Git safeguards. PrePR fixes invalidate prior evidence.

Codex completed file-change events can trigger lightweight feedback on conflict markers, protected paths and six distinct edits to one file. When only stage boundaries are observable, HydraDek compares snapshots there. Ownership notices are advisory because writers can overlap and Rust tests can live beside production code. Configured path rules still apply to the resulting diff. Approval checks cover only requests reaching HydraDek. The Claude transport and independent shell commands can act without a HydraDek approval event. Use OS or provider restrictions for actual read and write isolation. A diff cannot prevent an earlier disclosure.

### Export the workflow

Run `hdek --export-skill FOLDER` to create `FOLDER/hydradek-workflow/` with [the embedded skill](skills/hydradek-workflow/SKILL.md) and its references. An existing copy is never overwritten. The export contains instructions only. It carries no settings, credentials or task data. HydraDek loads its bundled rules automatically. External tools need HydraDek's runtime for the delegation and approval protocol.

Each subtask writes its own handoff in the same response. The summary covers the conclusion, evidence, blockers, uncertainty and required next step. A detailed response uses `## Summary` and `## Full report` headings. The Leader receives the complete summary and a relative link to the original Markdown in the task’s `.hydradek-reports/` folder, outside repository checkouts. The user can Ctrl+click the link or open the subtask’s conversation. Short answers pass through in full. If either section is missing or saving fails, the Leader receives the complete reply.

On startup, HydraDek checks older clipped handoffs against saved public replies in the same task. It restores an exact, unambiguous match without a model call. The Leader can answer questions during foreground work using its approved CLI session in read-only mode. Direction changes take effect at the next handoff. If the session is unavailable, messages wait for that handoff. To steer a subtask directly, select its row and send a message.

### Background monitoring

A simple instruction such as **monitor the build** starts a Watcher subtask directly. For multi-step requests the Leader delegates a Watcher with a target and a stop condition. Its run owns a separate session and repository catalog. A `wait_group` on a dependent watch lets its continuation run when that group finishes. Omitted groups wait together. Select its row for a grouped log of public readings. New task context uses only the latest reading. The Leader stays available.

When the monitor finishes, HydraDek posts its handoff in the Leader’s conversation using the same summary and report format. With `"wait":true` the Leader also resumes for a dependent step once it is free. Successful results wait for other requested dependencies. A blocked monitor launched by the Leader reports back even without `"wait":true`. The Leader can address that blocker while other monitors continue. Active turns and pending questions take priority. Stopped monitors, cancelled work and declined approvals do not trigger a continuation.

## PrePR discussions

Each numbered thread keeps its own messages and authors. The agent sees the code line and the conversation, including follow-ups. Other answered threads provide context only. Replies appear below the matching code line. **d** opens the full history. An explicit reply to an outdated thread asks about the original code and cannot automatically resolve it.

Each task runs one reviewer at a time. Comments submitted during a turn queue for that task. The next turn includes only the latest unanswered messages you submitted, with their thread history. Resolving a queued thread removes it from consideration. HydraDek retries missing replies once. If you close HydraDek with pending messages, the comments stay saved. Use **Shift+F** to retry unanswered current threads after reopening.

The agent answers questions, asks for clarification or reports a blocker in the thread. These replies leave the decision to you. For a requested code change, the agent should run relevant checks and commit only its edits locally, one commit per repository for the round. It reports the checks and commit ID. HydraDek checks that the cited commit is a new branch tip that touched the reviewed file, that the file has no further tracked edits and that the published diff changed for that file. It records the reply, snapshot and resolution together. Results that cannot be verified, including fixes entirely in another file, stay open for manual review. HydraDek does not independently rerun the reported checks.

If you add a follow-up or resolve a thread during a run, its earlier response cannot change that thread. A concurrent snapshot refresh prevents automatic resolution against the older snapshot. Publishing here saves a local task snapshot. PrePR does not request a push.

## Shared task context

For a task with several agents, HydraDek maintains `tasks/<task-id>/context.json` in its local data directory, alongside the task’s `work` folder. The file holds the task title and up to 24 agents, most recently updated first. Each entry contains a name, status and up to 144 bytes from the most recent public message or monitoring reading. Agent notes, attachments, private reasoning and draft text stay out of this snapshot. Keep sensitive information out of titles and public updates.

On a new conversation, HydraDek includes the goal and recent teammate updates. When a conversation resumes, HydraDek sends only changes that agent has yet to receive. Each update has a 768-byte limit. Additional entries can follow on later turns. This also applies to the task’s PrePR agent. No background model runs are needed. The board supplies this context directly, so editing the snapshot file has no effect on prompts.

## Interaction

**Enter** opens the composer. **Alt+Enter** starts, replies or steers. The Codex transport addresses a steering request to the current turn. Public messages and designated monitoring readings enter the transcript. Tool chatter and reasoning events are excluded. **Shift+N** appends private agent notes. Ask the agent to read notes or start a message with `/notes` to send them.

Agents can finish a report with `NEEDS_INPUT` on its own line, followed by the question and one choice per line (`A)`, `B)`, `C)`). For the Leader and runs you start directly, HydraDek opens a dialog with those choices and **Other**. Earlier lists stay in the report.

An implementation proposal opens an approval dialog on both regular and research tasks. **Y** permits local edits and tests. Deployment and publication require separate approval.

Codex can acknowledge a message during an active turn. Claude follow-ups wait for the current turn to finish and resume the same session. If a message arrives as a conversation closes, HydraDek forwards it once when it knows it was never sent. If delivery is uncertain, check the conversation before resending. An incomplete or unsupported request leaves a visible explanation.

For a run started by the Leader, an unanswered question or runtime failure ends the assignment as **Blocked** and returns its partial findings, question, choices or error to the Leader. This includes native CLI requests for information. HydraDek supplies no invented answer. The Leader uses the existing context and permitted checks first, and can ask you about any remaining decision. You can still start a direct conversation on the same row. Provider, command, network and file permission requests continue to use the approval dialog.

The Codex transport uses workspace-write and on-request approvals. A permission request is limited to the turn. The Claude transport uses Claude Code’s acceptEdits mode and its own permission behavior. Commands and network access remain subject to the installed CLI and operating system. The task directory is a working convention and the app does not provide a separate operating-system sandbox.

When an agent requests a push, HydraDek shows the destination and task branch. For staged changes, the same dialog shows the file count and commit title. **Y** commits exactly the staged snapshot and pushes the task branch. Unstaged edits and untracked files stay local. An already committed branch needs only push approval. **N** or **Other** declines the request. Use **Ctrl+S** in PrePR to edit a draft before submission.

The agent ends its reply with `NEEDS_INPUT` and `HYDRADEK_PUSH <repo>` on separate lines, optionally followed by `HYDRADEK_COMMIT <title>`. HydraDek checks the approved snapshot again before acting. This flow does not intercept commands independently run in a shell.

**PrePR → Submit** opens with **Ctrl+S**. Drafting uses the task override, Agent Override or Reviewer model in that order. Choosing a model authorizes it to draft the message without a separate prompt. This permission applies only to drafting. If the provider chooses the model, PrePR still asks before using a connection the task has yet to approve.

One request sends the task title and selected diff excerpts from the saved snapshot, capped at 24 KB of patch text across repositories. Agent transcripts stay private. If you decline, the request times out or the response is invalid, the local draft stays editable. The editor preserves your changes when the model replies.

Drafting cannot approve submission. **Alt+Enter** previews the squash, branch, destination and message per repository. **Y** approves that proposal. HydraDek rechecks the snapshot, branch tip, index, working tree and destination before writing. Local commit, push, PR and draft PR are separate choices.

## Storage

HydraDek rescans the workspace when agents list or attach repositories. Agents can pass a GitHub owner/repo directly for a repository you requested or authorized them to create. HydraDek reuses a matching GitHub origin or clones it over HTTPS in the workspace, using Git or GitHub CLI credentials for private repositories. If the workspace is itself a Git checkout, additional clones live under .hydradek/repositories. Each repository needs a default commit. Worktree isolation and push approvals still apply. It writes a Git-ignored layout summary to `.hydradek/workspace.json` under that root. The local user data directory contains the task manifests, worktrees, conversations, templates, settings and review database. Linux uses Secret Service for saved keys and Windows uses user-scoped DPAPI. CLI subscriptions use the CLI’s own login. Treat the state directory and snapshot database as private source material.
