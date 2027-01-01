//! Group sign-in interruptions by connection identity. The CLI owns credentials.
//! A successful login releases only the waiting turns for that exact connection.
use super::*;

enum Retry {
    Live {
        reply: Sender<bool>,
        can_defer: bool,
    },
    Saved {
        job: Box<engine::RetryJob>,
        history_len: usize,
    },
}
struct Ticket {
    key: String,
    ready: bool,
    retry: Retry,
}
#[derive(Default)]
pub(super) struct SignIns {
    tickets: HashMap<String, Ticket>,
    // Agents retried after the foreground batch has already returned.
    parents: HashMap<String, String>,
    pub(super) checking: Option<String>,
}

impl SignIns {
    pub(super) fn pending(&self, id: &str) -> bool {
        self.tickets.contains_key(id)
    }

    pub(super) fn verified(&mut self, key: &str) {
        for ticket in self.tickets.values_mut().filter(|t| t.key == key) {
            ticket.ready = true;
        }
    }
}
impl App {
    pub(super) fn restore_reviews(&mut self) {
        for task in self.b.projects.iter().flat_map(|p| &p.tasks) {
            if task.paused || task.finished() || task.effective_override(&self.cfg).is_some() {
                continue;
            }
            let Some(lead) = task.lead_index() else {
                continue;
            };
            for agent in &task.agents {
                let Some(provider) = self.cfg.providers.get(agent.model.provider) else {
                    continue;
                };
                let key = secrets::key_id(provider);
                if !provider.url.is_empty() || !task.approved.contains(&key) {
                    continue;
                }
                let job = if agent.deferred_assignment.is_some() {
                    engine::RetryJob::restore(agent, &key)
                } else if provider.claude
                    && !agent.thread.is_empty()
                    && agent.thread_provider == key
                {
                    engine::RetryJob::saved_review(agent, &task.agents[lead].name)
                } else {
                    None
                };
                let Some(job) = job else { continue };
                self.signins.tickets.insert(
                    agent.id.clone(),
                    Ticket {
                        key,
                        ready: false,
                        retry: Retry::Saved {
                            job: Box::new(job),
                            history_len: agent.history.len(),
                        },
                    },
                );
            }
        }
        let keys: HashSet<_> = self
            .signins
            .tickets
            .values()
            .map(|t| t.key.clone())
            .collect();
        for key in keys {
            self.prompt_signin(&key, "");
        }
    }

    pub(super) fn require_signin(
        &mut self,
        id: String,
        key: String,
        reply: Sender<bool>,
        can_defer: bool,
    ) {
        self.signins.tickets.insert(
            id,
            Ticket {
                key: key.clone(),
                ready: false,
                retry: Retry::Live { reply, can_defer },
            },
        );
        self.prompt_signin(&key, "");
    }

    pub(super) fn deferred(
        &mut self,
        id: String,
        key: String,
        job: Box<engine::RetryJob>,
        len: usize,
    ) {
        // The next Finished update appends one system message.
        self.signins.tickets.insert(
            id,
            Ticket {
                key,
                ready: false,
                retry: Retry::Saved {
                    job,
                    history_len: len + 1,
                },
            },
        );
    }

    fn provider_for(&self, key: &str) -> Option<&Provider> {
        self.cfg
            .providers
            .iter()
            .find(|p| p.url.is_empty() && secrets::key_id(p) == key)
    }

    pub(crate) fn signin_name(&self, key: &str) -> &str {
        self.provider_for(key)
            .map_or("Connection", |p| p.name.as_str())
    }

    pub(super) fn reopen_signin(&mut self, id: &str) -> bool {
        let Some(ticket) = self.signins.tickets.get(id) else {
            return false;
        };
        if ticket.ready {
            self.message = "Signed in. Waiting for a subtask slot.".into();
            return true;
        }
        self.prompt_signin(&ticket.key.clone(), "");
        true
    }

    fn prompt_signin(&mut self, key: &str, notice: &str) {
        let Some(provider) = self.provider_for(key) else {
            return;
        };
        let mut names: Vec<_> = self
            .signins
            .tickets
            .iter()
            .filter(|(_, t)| t.key == key && !t.ready)
            .filter_map(|(id, _)| self.b.locate(id))
            .map(|(p, t, i)| {
                let task = &self.b.projects[p].tasks[t];
                let a = &task.agents[i];
                format!("{}   {}   {}", task.title, a.name, a.model.model_name())
            })
            .collect();
        if names.is_empty() {
            return;
        }
        names.sort();
        let message = if notice.is_empty() {
            "Session expired."
        } else {
            notice
        };
        let prompt = format!(
            "{message}\n\n{}\n\nSign in to {}. HydraDek will retry the interrupted work automatically.",
            names.join("\n"),
            provider.name
        );
        if let Some(choice) = self
            .questions
            .iter_mut()
            .find(|q| matches!(&q.kind,Decision::SignIn(k) if k==key))
        {
            choice.request.prompt = prompt;
        } else {
            self.questions.push_back(Choice {
                request: Request::question(prompt, vec![]),
                kind: Decision::SignIn(key.into()),
            });
        }
        self.dirty = true;
    }

    pub(super) fn signin_key(&mut self, name: &str) -> bool {
        let Some(Decision::SignIn(key)) = self.questions.front().map(|q| &q.kind) else {
            return false;
        };
        if !matches!(name, "Enter" | "Esc") {
            return true;
        }
        let key = key.clone();
        self.questions.pop_front();
        if name == "Esc" {
            // Release the Leader when a foreground assignment has not started.
            // Other paused turns keep their precise in-memory continuation.
            self.signins.tickets.retain(|_, ticket| {
                if ticket.key == key
                    && let Retry::Live {
                        reply,
                        can_defer: true,
                    } = &ticket.retry
                {
                    let _ = reply.send(false);
                    return false;
                }
                true
            });
            self.message =
                "Sign in later from Subscriptions or press Enter on the affected agent.".into();
        } else if let Some(p) = self.provider_for(&key) {
            self.external = Some(External::Login(
                p.cli.clone(),
                p.claude,
                self.ws.home.clone(),
            ));
            self.signins.checking = Some(key);
        }
        true
    }

    pub(super) fn recheck_signin(&mut self, key: String, result: Result<()>) {
        if result.is_err() {
            self.prompt_signin(&key, "Sign-in did not finish. Try again.");
            return;
        }
        let Some(p) = self.provider_for(&key).cloned() else {
            return;
        };
        self.message = format!("Checking {} sign-in…", p.name);
        self.background += 1;
        let home = self.ws.home.clone();
        let tx = self.events.clone();
        thread::spawn(move || {
            let ok = setup::signed_in(&home, &p).unwrap_or(false);
            let _ = tx.send(Background::SignedIn(key, ok));
        });
    }

    pub(super) fn verified(&mut self, key: &str, ok: bool) {
        if !ok {
            self.prompt_signin(key, "The CLI could not verify sign-in. Try again.");
            return;
        }
        self.signins.verified(key);
        self.questions
            .retain(|q| !matches!(&q.kind,Decision::SignIn(k) if k==key));
    }

    pub(super) fn retry_signins(&mut self) {
        if self.signins.tickets.is_empty()
            && !self
                .questions
                .iter()
                .any(|q| matches!(q.kind, Decision::SignIn(_)))
        {
            return;
        }
        for id in self.signins.tickets.keys().cloned().collect::<Vec<_>>() {
            let ticket = &self.signins.tickets[&id];
            let Some((p, t, i)) = self.b.locate(&id) else {
                self.signins.tickets.remove(&id);
                continue;
            };
            let task = &self.b.projects[p].tasks[t];
            let agent = &task.agents[i];
            let valid = self
                .cfg
                .providers
                .get(agent.model.provider)
                .is_some_and(|c| c.url.is_empty() && secrets::key_id(c) == ticket.key);
            if !valid || task.finished() || task.paused {
                self.signins.tickets.remove(&id);
                continue;
            }
            match &ticket.retry {
                Retry::Live { reply, .. } => {
                    if !self.live.contains_key(&id) {
                        self.signins.tickets.remove(&id);
                        continue;
                    }
                    if ticket.ready {
                        let _ = reply.send(true);
                        self.signins.tickets.remove(&id);
                    }
                }
                Retry::Saved { history_len, .. } => {
                    if self.live.contains_key(&id) && agent.history.len() < *history_len {
                        continue;
                    }
                    if agent.history.len() != *history_len
                        || agent.status != State::Blocked
                        || !task.approved.contains(&ticket.key)
                        || task.effective_override(&self.cfg).is_some()
                        || !self.cfg.providers[agent.model.provider]
                            .harness_allows(&agent.model.name)
                    {
                        self.signins.tickets.remove(&id);
                        continue;
                    }
                    if !ticket.ready
                        || self.reviews.contains(&task.uid)
                        || task
                            .agents
                            .iter()
                            .filter(|a| a.automatic() && self.live.contains_key(&a.id))
                            .count()
                            >= self.cfg.max_helpers
                    {
                        continue;
                    }
                    let Some(leader) = task.lead_index() else {
                        continue;
                    };
                    if task.research() {
                        continue;
                    }
                    let parent = task.agents[leader].id.clone();
                    let Retry::Saved { job, .. } = self.signins.tickets.remove(&id).unwrap().retry
                    else {
                        unreachable!()
                    };
                    let task = &mut self.b.projects[p].tasks[t];
                    let agent = &mut task.agents[i];
                    agent.status = State::Running;
                    agent.deferred_assignment = None;
                    agent.post("system", "Signed in. Retrying the interrupted assignment.");
                    let (tx, input) = mpsc::channel();
                    self.live.insert(id.clone(), tx);
                    self.signins.parents.insert(id, parent);
                    let settings = Settings {
                        agent_override: Some(agent.model.clone()),
                        max_helpers: 0,
                        ..self.cfg.clone()
                    };
                    engine::Run {
                        agent: agent.session(),
                        research: false,
                        verification: None,
                        resume_check: false,
                        delegated: true,
                        settings,
                        dir: self.ws.task_dir(&task.uid),
                        home: self.ws.home.clone(),
                        root: self.ws.root.clone(),
                        task_context: Some(crate::task_context::Snapshot::capture(task)),
                        grants: task.approved.clone(),
                        tx: self.tx.clone(),
                        input,
                        #[cfg(any(test, feature = "fixtures"))]
                        fixture: self.ws.is_fixture(),
                    }
                    .start_retry(*job);
                    self.mark();
                }
            }
        }
        self.questions.retain(|q| match &q.kind {
            Decision::SignIn(key) => self
                .signins
                .tickets
                .values()
                .any(|t| t.key == *key && !t.ready),
            _ => true,
        });
    }

    pub(super) fn retry_finished(&mut self, id: &str, note: &str) {
        let Some(lead) = self.signins.parents.remove(id) else {
            return;
        };
        let Some((p, t, i)) = self.b.locate(id) else {
            return;
        };
        let task = &mut self.b.projects[p].tasks[t];
        if task.finished() || task.paused {
            return;
        }
        let agent = &task.agents[i];
        let name = agent.name.clone();
        let summary = match agent.status {
            State::Done => crate::reports::handoff(
                &self.ws.task_dir(&task.uid),
                &name,
                agent
                    .history
                    .iter()
                    .rev()
                    .take_while(|m| m.role != "system")
                    .find(|m| m.role == "agent")
                    .map_or("Completed.", |m| m.text.as_str()),
            ),
            State::Blocked => format!("Blocked. {note}"),
            _ => return,
        };
        if let Some(parent) = task.agents.iter_mut().find(|a| a.id == lead) {
            parent.post(&name, &summary);
            self.wakeups
                .entry(lead)
                .or_default()
                .retried
                .push(format!("{name}  {summary}"));
        }
    }
}
