//! The existing check settings pane owns both static tools and test profiles.
use super::*;
use crate::checks::{ALL, Mode, Policy};
const FIRST: usize = ALL.len();
const PROFILES: usize = FIRST + 5;

impl App {
    // Explicit recovery only. Never replay old messages on an ordinary launch.
    pub fn resume_deploy(&mut self, uid: &str) -> Result<()> {
        let project = self.b.current().context("No project selected")?;
        let task = self.b.task().context("No task selected")?;
        let lead = task.lead_index().context("No Leader")?;
        let agent = &task.agents[lead];
        ensure!(
            task.uid == uid && task.selected == lead && self.screen == Screen::Home,
            "Select the original task and Leader."
        );
        ensure!(
            agent.status == State::Done
                && self.questions.is_empty()
                && !self.queued.contains_key(uid)
                && !task.agents.iter().any(|a| self.live.contains_key(&a.id)),
            "Wait for an idle task."
        );
        ensure!(
            agent.history.last().is_some_and(|m| m.role == "you"
                && m.images.is_empty()
                && m.text.trim().eq_ignore_ascii_case("deploy")),
            "No unanswered deploy request."
        );
        let id = agent.id.clone();
        let message = Message {
            role: "resume-deploy".into(),
            text: format!("{} / {}", project.name, task.title),
            images: vec![],
        };
        self.start_agent(&id, message, None, false, None)
    }

    pub(super) fn open_checks(&mut self) {
        let mut paths = vcs::discover(&self.ws.root, &self.ws.home)
            .into_values()
            .collect::<Vec<_>>();
        paths.extend(
            self.cfg
                .checks
                .policy(&self.ws.root)
                .profiles
                .keys()
                .cloned(),
        );
        if let Ok(dir) = self.dir()
            && let Ok(repos) = vcs::manifest(&dir)
        {
            paths.extend(repos.into_iter().map(|r| r.origin));
        }
        paths.sort();
        paths.dedup();
        self.check_repos = paths;
        self.go(Screen::Checks)
    }
    pub(crate) fn trust_row(&self) -> usize {
        PROFILES + self.check_repos.len()
    }
    pub(crate) fn verification_rows(&self) -> Vec<String> {
        let p = self.cfg.checks.policy(&self.ws.root);
        let mut rows = vec![
            format!("Verification   {:?}", p.mode),
            format!("Test timeout   {} s", p.timeout_secs),
            format!("Secret paths   {}", p.secret_paths.len()),
            format!("Protected outputs   {}", p.protected_paths.len()),
            format!(
                "[{}] Resume acceptance items",
                if p.continuity { "x" } else { " " }
            ),
        ];
        for repo in &self.check_repos {
            let mark = match p.profiles.get(repo) {
                Some(v) if v.excluded => "skip",
                Some(v) if !v.command.is_empty() && p.parallel_repos.contains(repo) => "pair",
                Some(v) if !v.command.is_empty() => "test",
                _ => "    ",
            };
            rows.push(format!(
                "[{mark}] {}",
                repo.strip_prefix(&self.ws.root)
                    .ok()
                    .filter(|s| !s.as_os_str().is_empty())
                    .unwrap_or(repo)
                    .display()
            ));
        }
        rows
    }
    pub(crate) fn check_detail(&self) -> Vec<String> {
        let cfg = &self.cfg.checks;
        if self.menu < FIRST || self.menu == self.trust_row() {
            return cfg.detail(self.menu, &self.ws.root);
        }
        let p = cfg.policy(&self.ws.root);
        let help=match self.menu-FIRST{
            0=>"Space cycles Off, Report and Required. Report runs tests. Required also gates implementation and agent pushes. Manual Submit remains available. Configure each repository below. Trust is separate.".into(),
            1=>"Enter sets the time limit per repository in seconds (1 to 7200).".into(),
            2=>format!("Enter comma-separated names or relative paths. Changed secrets prevent capture. CLI access depends on provider or OS controls.\n{}",p.secret_paths.join(", ")),
            3=>format!("Enter comma-separated file or directory names. Changes fail verification. Direct shell writes cannot always be prevented.\n{}",p.protected_paths.join(", ")),
            4=>"Resume one named acceptance item at a time from spec.md. Use list entries with [id] and an optional @tests marker. Requires verification.".into(),
            _=>{
                let repo=&self.check_repos[self.menu-PROFILES];
                let cmd=p.profiles.get(repo).map_or("",|v|&v.command);
                let mode=if p.parallel_repos.contains(repo){"Independent"}else{"Serial"};
                format!("{}\n{mode}   P toggles running alongside one other independent suite. Only use for isolated resources.\nEnter sets the command. Space toggles inclusion. R clears. Commands run with your permissions.\n{cmd}",repo.display())
            }
        };
        vec![self.ws.root.display().to_string(), help]
    }
    pub(super) fn configure_check(&mut self, name: &str, confirm: bool, toggle: bool) {
        let row = self.menu;
        let p = self
            .cfg
            .checks
            .verification
            .entry(self.ws.root.clone())
            .or_default();
        let edit = match row - FIRST {
            0 if confirm || toggle => {
                p.mode = match (p.mode, name == "Left") {
                    (Mode::Off, false) | (Mode::Required, true) => Mode::Report,
                    (Mode::Report, false) | (Mode::Off, true) => Mode::Required,
                    _ => Mode::Off,
                };
                None
            }
            1 if confirm => Some(("Timeout in seconds", p.timeout_secs.to_string())),
            2 if confirm => Some((
                "Secret paths   Separate with commas",
                p.secret_paths.join(", "),
            )),
            3 if confirm => Some((
                "Protected outputs   Separate with commas",
                p.protected_paths.join(", "),
            )),
            4 if confirm || toggle => {
                p.continuity = !p.continuity;
                None
            }
            5.. => {
                let path = &self.check_repos[row - PROFILES];
                if confirm {
                    Some((
                        "Test command   Empty removes the command",
                        p.profiles
                            .get(path)
                            .map(|v| v.command.clone())
                            .unwrap_or_default(),
                    ))
                } else if toggle {
                    let profile = p.profiles.entry(path.clone()).or_default();
                    profile.excluded = !profile.excluded;
                    None
                } else if name.eq_ignore_ascii_case("r") {
                    p.profiles.remove(path);
                    p.parallel_repos.remove(path);
                    None
                } else if name.eq_ignore_ascii_case("p") {
                    if !p.parallel_repos.remove(path) {
                        p.parallel_repos.insert(path.clone());
                    }
                    None
                } else {
                    return;
                }
            }
            _ => return,
        };
        if let Some((title, value)) = edit {
            self.open(FormKind::CheckCommand, title, &value)
        } else {
            self.configs_dirty = true;
            self.mark();
        }
    }
    pub(super) fn save_check(&mut self, msg: String) -> Result<()> {
        let row = self.menu;
        if row < FIRST {
            if !msg.is_empty() {
                crate::checks::parse(&msg)?;
            }
            self.cfg.checks.tool_mut(row).command = msg;
        } else {
            let p: &mut Policy = self
                .cfg
                .checks
                .verification
                .entry(self.ws.root.clone())
                .or_default();
            match row - FIRST {
                1 => {
                    let n = msg.parse::<u64>().context("Enter a timeout in seconds")?;
                    ensure!((1..=7200).contains(&n), "Use 1 to 7200 seconds");
                    p.timeout_secs = n;
                }
                2 | 3 => {
                    let paths = msg
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.replace('\\', "/"))
                        .collect::<Vec<_>>();
                    ensure!(
                        paths.iter().all(|s| !s.contains(['*', '?', ':'])
                            && s.split('/').all(|c| !matches!(c, "." | ".." | ""))),
                        "Use relative paths without wildcards or trailing slashes"
                    );
                    if row - FIRST == 2 {
                        p.secret_paths = paths
                    } else {
                        p.protected_paths = paths
                    }
                }
                _ => {
                    if !msg.is_empty() {
                        crate::checks::parse(&msg)?;
                    }
                    let profile = p
                        .profiles
                        .entry(self.check_repos[row - PROFILES].clone())
                        .or_default();
                    profile.command = msg;
                    profile.excluded = false;
                }
            }
        }
        self.configs_dirty = true;
        Ok(())
    }
}
