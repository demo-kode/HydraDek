use super::*;
use crate::commands::{self as slash, Action, Entry, Invocation};
use std::sync::mpsc::TryRecvError;

#[derive(Default)]
pub(super) struct Catalog {
    key: Option<(usize, String, PathBuf)>,
    since: Option<Instant>,
    pending: Option<Receiver<(Vec<Entry>, bool)>>,
    entries: Vec<Entry>,
    failed: bool,
}

pub(crate) struct Matches {
    pub items: Vec<Entry>,
    pub at: usize,
    pub provider: String,
    pub hint: &'static str,
}

fn compact_action(claude: bool) -> Action {
    if claude {
        Action::Claude
    } else {
        Action::Compact
    }
}

impl FormKind {
    fn review_prompt(self) -> bool {
        matches!(
            self,
            Self::Comment | Self::Reply | Self::Feedback | Self::FileNote
        )
    }
}

impl App {
    fn command_agent(&self) -> Option<(&Task, &Agent)> {
        if self.form.as_ref()?.kind == FormKind::Other {
            let Decision::Reply(id) = &self.questions.front()?.kind else {
                return None;
            };
            let (pi, ti, ai) = self.b.locate(id)?;
            let task = &self.b.projects[pi].tasks[ti];
            return Some((task, &task.agents[ai]));
        }
        Some((self.b.task()?, self.b.agent()?))
    }
    pub(super) fn open_context(&mut self) -> Result<()> {
        self.agent_id()?;
        self.back = self.screen;
        self.context_max.set(0);
        self.go(Screen::Context);
        Ok(())
    }

    pub fn scroll_context(&mut self, delta: isize) {
        let max = self.context_max.get();
        self.scroll = self.scroll.min(max).saturating_add_signed(delta).min(max);
        self.dirty = true;
    }

    // Only an explicit action can resume a conversation. Viewing it is local,
    // including while a helper is running or its task is in history.
    pub(crate) fn compact_provider(&self) -> Result<&Provider, &'static str> {
        let task = self.b.task().ok_or("Select a task")?;
        let agent = self.b.agent().ok_or("Select a conversation")?;
        if task.finished() || task.paused {
            return Err("Resume or reopen this task first");
        }
        if self.signins.pending(&agent.id) {
            return Err("Sign in to resume this conversation");
        }
        if self.live.contains_key(&agent.id)
            || matches!(agent.status, State::Running | State::Waiting)
        {
            return Err("Wait for this turn to finish");
        }
        if self.reviews.contains(&task.uid) {
            return Err("Worktree operation in progress");
        }
        if agent.thread.is_empty() {
            return Err("No saved session to compact");
        }
        let index = self.agent_provider(task, agent);
        self.cfg
            .providers
            .get(index)
            .filter(|p| secrets::key_id(p) == agent.thread_provider)
            .ok_or("Restore the original connection first")
    }

    pub(crate) fn compact_context(&mut self) -> Result<()> {
        ensure!(
            self.screen == Screen::Context
                && self.form.is_none()
                && self.questions.is_empty()
                && self.shipping.is_none()
                && self.file_view.is_none(),
            "Return to Context first"
        );
        let provider = self.compact_provider().map_err(anyhow::Error::msg)?;
        let command = Invocation {
            provider: secrets::key_id(provider),
            entry: Entry::new(
                "compact",
                "Summarize this conversation",
                compact_action(provider.claude),
            ),
            args: String::new(),
        };
        let id = self.agent_id()?;
        self.start_agent(&id, "/compact".into(), None, false, Some(command))?;
        self.go(Screen::Home);
        Ok(())
    }

    fn agent_provider(&self, task: &Task, agent: &Agent) -> usize {
        if self.live.contains_key(&agent.id) {
            return agent.model.provider;
        }
        let fixed = task
            .effective_override(&self.cfg)
            .or_else(|| agent.reviewer.then_some(&self.cfg.routes[3]));
        self.route_provider(agent.route(), fixed)
    }

    fn route_provider(&self, role: usize, fixed: Option<&Model>) -> usize {
        fixed
            .map(|m| m.provider)
            .or_else(|| {
                self.cfg
                    .harness_candidates(role)
                    .first()
                    .map(|m| m.provider)
            })
            .unwrap_or(self.cfg.routes[role].provider)
    }

    // The next run uses the route or override. An older conversation may have
    // run on a different model before the user changed settings.
    fn command_provider(&self) -> Option<usize> {
        let form = self.form.as_ref()?;
        let (role, fixed) = match form.kind {
            FormKind::Task => (
                0,
                form.model_override
                    .as_ref()
                    .or(self.cfg.agent_override.as_ref()),
            ),
            kind if kind.review_prompt() => (
                3,
                Some(
                    self.b
                        .task()?
                        .effective_override(&self.cfg)
                        .unwrap_or(&self.cfg.routes[3]),
                ),
            ),
            FormKind::Send | FormKind::Other => {
                let (task, a) = self.command_agent()?;
                return Some(self.agent_provider(task, a));
            }
            _ => return None,
        };
        Some(self.route_provider(role, fixed))
    }

    fn command_key(&self) -> Option<(usize, String, PathBuf)> {
        let index = self.command_provider()?;
        let provider = self.cfg.providers.get(index)?;
        let dir = if self.form.as_ref()?.kind == FormKind::Task {
            self.ws.home.clone()
        } else {
            self.ws.task_dir(&self.command_agent()?.0.uid).join("work")
        };
        Some((index, secrets::key_id(provider), dir))
    }

    pub(super) fn poll_commands(&mut self) {
        if let Some(rx) = &self.commands.pending {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                reply => {
                    let (entries, failed) = reply.unwrap_or((vec![], true));
                    self.commands.entries = entries;
                    self.commands.failed = failed;
                    self.commands.pending = None;
                    self.dirty = true;
                }
            }
        }
        let Some(form) = &self.form else { return };
        if slash::split(&form.input.text).is_none()
            || self.picking_new_task_model()
            || form.dismissed
        {
            return;
        }
        let Some(key) = self.command_key() else {
            return;
        };
        if self.commands.key.as_ref() == Some(&key)
            && self
                .commands
                .since
                .is_some_and(|t| t.elapsed() < Duration::from_secs(90))
        {
            return;
        }
        let provider = self.cfg.providers[key.0].clone();
        let mut work = key.2.clone();
        self.commands = Catalog {
            key: Some(key.clone()),
            since: Some(Instant::now()),
            ..Catalog::default()
        };
        if self.ws.is_fixture() {
            return;
        }
        let standard = provider.builtin_codex()
            || provider.claude && matches!(provider.cli.as_str(), "claude" | "claude.exe");
        let trusted = form.kind != FormKind::Task
            && self
                .command_agent()
                .is_some_and(|(t, _)| t.approved.contains(&key.1));
        if !standard && !trusted {
            self.commands.failed = true;
            return;
        }
        let home = self.ws.home.clone();
        let key_envs: Vec<_> = self
            .cfg
            .providers
            .iter()
            .map(|p| p.key_env.clone())
            .collect();
        let (tx, rx) = mpsc::channel();
        self.commands.pending = Some(rx);
        thread::spawn(move || {
            if !work.is_dir() {
                work.clone_from(&home)
            }
            let _ = tx.send(engine::commands::catalog(
                &home, &work, &provider, &key_envs,
            ));
        });
    }

    fn commands_for_field(&self) -> Option<Matches> {
        let form = self.form.as_ref()?;
        let key = self.command_key()?;
        let p = &self.cfg.providers[key.0];
        let same = self.commands.key.as_ref() == Some(&key);
        let (chat, busy, session) = if form.kind == FormKind::Task || form.kind.review_prompt() {
            (false, false, false)
        } else {
            let (_, agent) = self.command_agent()?;
            (
                form.kind == FormKind::Send,
                self.live.contains_key(&agent.id),
                !agent.thread.is_empty() && agent.thread_provider == key.1,
            )
        };
        let mut items = Vec::new();
        let mut add = |name: &str, description: &str, action: Action| {
            items.push(Entry::new(name, description, action))
        };
        if chat {
            add("model", "Choose the task model and effort", Action::Local);
            add("status", "Show model and context usage", Action::Local);
            add("diff", "Open the task diff in PrePR", Action::Local);
            add(
                "effort",
                "Open reasoning effort for this role",
                Action::Local,
            );
            add("notes", "Send this agent its saved notes", Action::Local);
        }
        if form.kind.review_prompt() {
            // PrePR must keep its thread id, evidence, and reply contract. Offer
            // explicit skill references here, never standalone session actions.
            if same {
                items.extend(
                    self.commands
                        .entries
                        .iter()
                        .filter(|item| item.skill)
                        .cloned(),
                )
            }
        } else if !busy {
            if session {
                add(
                    "compact",
                    "Summarize this conversation",
                    compact_action(p.claude),
                );
                add(
                    "clear",
                    "Alias for /compact. Keep local history.",
                    compact_action(p.claude),
                );
            }
            if chat && !p.claude {
                add(
                    "review",
                    "Review task changes or a specific concern",
                    Action::Review,
                );
            }
            if chat || form.kind == FormKind::Task {
                add(
                    "plan",
                    "Plan a change without implementing it",
                    Action::Plan,
                );
            }
            if chat && !p.claude {
                add("context", "Show the current context window", Action::Local);
                add("usage", "Show token and weekly usage", Action::Local);
            }
            add(
                "skills",
                "Browse installed skills and commands",
                Action::Local,
            );
            add("help", "Browse all commands", Action::Local);
            if same {
                let reserved: HashSet<_> = items.iter().map(|i| i.name.clone()).collect();
                for entry in &self.commands.entries {
                    // Never expose Claude's destructive /clear, even before a
                    // resumable session exists or via a namespaced alias.
                    if p.claude && matches!(entry.name.as_str(), "compact" | "clear") {
                        continue;
                    }
                    let mut item = entry.clone();
                    if reserved.contains(&item.name)
                        || matches!(item.name.as_str(), "compact" | "clear")
                    {
                        let alias = if p.claude { "claude" } else { "skill" };
                        item.original = Some(item.name.clone());
                        item.name = format!("{alias}:{}", item.name);
                    }
                    items.push(item);
                }
            }
        }
        let hint = if busy && !form.kind.review_prompt() {
            "Agent active"
        } else if !same || self.commands.pending.is_some() {
            "Loading…"
        } else if self.commands.failed {
            "CLI list unavailable"
        } else if form.kind.review_prompt() {
            "Tab  Insert skill reference"
        } else {
            ""
        };
        Some(Matches {
            items,
            at: 0,
            provider: p.name.clone(),
            hint,
        })
    }

    pub(crate) fn command_matches(&self) -> Option<Matches> {
        let f = self.form.as_ref()?;
        let (query, _) = slash::split(&f.input.text)?;
        if f.dismissed
            || f.input.selection().is_some()
            || f.input.cursor == 0
            || f.input.cursor > query.len() + 1
            || self.picking_new_task_model()
            || f.input.pasting()
        {
            return None;
        }
        let mut menu = self.commands_for_field()?;
        let prefix = f.input.text[1..f.input.cursor].to_lowercase();
        menu.items.retain(|item| {
            item.name.to_lowercase().starts_with(&prefix)
                && (!f.installed_only
                    || matches!(
                        item.action,
                        Action::Claude | Action::Skill(_) | Action::Template(_)
                    ))
        });
        menu.at = f.completion.min(menu.items.len().saturating_sub(1));
        Some(menu)
    }

    pub(super) fn command_keypress(&mut self, key: &str) -> bool {
        if self.picking_new_task_model() {
            return false;
        }
        if matches!(key, "Up" | "Down" | "Tab" | "Enter" | "Esc")
            && let Some(menu) = self.command_matches()
        {
            let f = self.form.as_mut().unwrap();
            let count = menu.items.len();
            match key {
                "Esc" => f.dismissed = true,
                "Up" | "Down" if count > 0 => {
                    f.completion = (menu.at + if key == "Up" { count - 1 } else { 1 }) % count
                }
                "Enter" | "Tab" if count > 0 => {
                    let name = &menu.items[menu.at].name;
                    let end = 1 + slash::split(&f.input.text).unwrap().0.len();
                    let space = if end == f.input.text.len() { " " } else { "" };
                    f.input.select(0, end);
                    if f.kind.review_prompt() {
                        let prefix = if matches!(menu.items[menu.at].action, Action::Skill(_)) {
                            "$"
                        } else {
                            "/"
                        };
                        f.input
                            .insert(&format!("Use the {prefix}{name} skill.{space}"));
                    } else {
                        f.input.insert(&format!("/{name}{space}"));
                    }
                    if space.is_empty()
                        && let Some(c) = f.input.text[f.input.cursor..].chars().next()
                    {
                        f.input.cursor += c.len_utf8();
                    }
                    f.completion = 0;
                    f.installed_only = false;
                }
                _ => return false,
            }
            return true;
        }
        if let Some(f) = self.form.as_mut()
            && !matches!(key, "Alt+Enter" | "Ctrl+Alt+Enter")
        {
            f.completion = 0;
            f.dismissed = false;
            if !f.input.text.starts_with('/') || f.input.text == "/" && key == "Backspace" {
                f.installed_only = false
            }
        }
        false
    }

    pub(super) fn submit_command(&mut self) -> Result<bool> {
        let Some(f) = &self.form else {
            return Ok(false);
        };
        if f.kind.review_prompt() {
            return Ok(false);
        }
        let Some((name, args)) = slash::split(&f.input.text) else {
            return Ok(false);
        };
        let Some(menu) = self.commands_for_field() else {
            return Ok(false);
        };
        let Some(mut entry) = menu.items.into_iter().find(|e| e.name == name) else {
            let hint = if menu.hint.is_empty() {
                "Unknown command"
            } else {
                menu.hint
            };
            anyhow::bail!("{hint}   Add a space before / to send as text");
        };
        ensure!(!f.input.pasting(), "Wait for the paste to finish");
        if entry.action == Action::Local {
            if name == "notes" {
                return Ok(false);
            }
            ensure!(
                args.is_empty() && f.input.images.is_empty(),
                "This command takes no arguments or attachments"
            );
            match name {
                "help" | "skills" => {
                    let skills = name == "skills";
                    let f = self.form.as_mut().unwrap();
                    f.input = TextInput::new(InputMode::Area, "/");
                    f.installed_only = skills;
                    f.completion = 0;
                    f.dismissed = false;
                    return Ok(true);
                }
                "model" => {
                    self.stage_task_model();
                    self.picker();
                }
                "diff" => self.capture(false)?,
                "effort" => {
                    let (t, a) = self.command_agent().unwrap();
                    if t.effective_override(&self.cfg).is_some() {
                        self.stage_task_model();
                        self.picker();
                    } else {
                        let row = model_row(a.route());
                        self.models();
                        self.menu = row;
                        self.stage();
                    }
                }
                "context" => self.open_context()?,
                "status" | "usage" => {
                    let (task, agent) = self.command_agent().unwrap();
                    let m = self.shown_model(task, agent);
                    let count =
                        |n: Option<u64>| n.map(|n| n.to_string()).unwrap_or_else(|| "—".into());
                    self.message = format!(
                        "{}   {}   Context {} / {}   Weekly {}",
                        menu.provider,
                        m.label(),
                        count(agent.context.used),
                        count(agent.context.limit),
                        self.weekly_percent()
                            .map_or_else(|| "—".into(), |n| format!("{n}%"))
                    );
                }
                _ => unreachable!(),
            }
            self.form = None;
            return Ok(true);
        }
        if name == "clear" {
            entry.name = "compact".into();
        }
        if matches!(entry.action, Action::Compact | Action::Review) || entry.name == "compact" {
            ensure!(
                f.input.images.is_empty(),
                "This command cannot take attachments"
            );
        }
        if entry.action == Action::Compact {
            ensure!(args.is_empty(), "Codex /compact takes no arguments")
        }
        let args = match &entry.action {
            Action::Template(path) => slash::expand(path, args)?,
            Action::Plan => {
                ensure!(!args.is_empty(), "Add a goal after /plan");
                args.to_owned()
            }
            _ => args.to_owned(),
        };
        if let Some(original) = entry.original.take() {
            entry.name = original
        }
        let provider = self.command_key().unwrap().1;
        self.form.as_mut().unwrap().invocation = Some(Invocation {
            provider,
            entry,
            args,
        });
        Ok(false)
    }
}
