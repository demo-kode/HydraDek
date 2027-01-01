//! Verification is controlled by local user settings, never by a model or checkout.
use super::{verdict::Verdict, *};
use std::{
    sync::{
        LazyLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Off,
    Report,
    Required,
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub command: String,
    pub excluded: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    pub mode: Mode,
    pub timeout_secs: u64,
    pub profiles: BTreeMap<PathBuf, Profile>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub parallel_repos: BTreeSet<PathBuf>,
    pub secret_paths: Vec<String>,
    pub protected_paths: Vec<String>,
    pub continuity: bool,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            mode: Mode::Off,
            timeout_secs: 300,
            profiles: BTreeMap::new(),
            parallel_repos: BTreeSet::new(),
            secret_paths: vec![],
            protected_paths: vec![],
            continuity: false,
        }
    }
}
impl Settings {
    pub fn policy(&self, root: &Path) -> &Policy {
        static DEFAULT: LazyLock<Policy> = LazyLock::new(Policy::default);
        self.verification.get(root).unwrap_or(&DEFAULT)
    }
}
impl Policy {
    pub fn active(&self) -> bool {
        self.mode != Mode::Off
    }
    pub fn required(&self) -> bool {
        self.mode == Mode::Required
    }
    pub(crate) fn secrets(&self) -> &[String] {
        if self.active() {
            &self.secret_paths
        } else {
            &[]
        }
    }
    // Match whole components, including nested folders and either slash convention.
    pub(crate) fn matches(patterns: &[String], path: &str) -> bool {
        if patterns.is_empty() {
            return false;
        }
        let path = format!("/{}/", path.replace('\\', "/").to_lowercase());
        patterns.iter().any(|p| {
            let p = p.trim().replace('\\', "/").to_lowercase();
            let p = p.trim_matches('/');
            !p.is_empty() && path.contains(&format!("/{p}/"))
        })
    }
    pub(crate) fn denied(&self, action: &str, writing: bool) -> Option<&'static str> {
        if !self.active() {
            return None;
        }
        let text = action
            .replace("\\\\", "/")
            .replace('\\', "/")
            .to_lowercase();
        let words: Vec<_> = text
            .split(|c: char| c.is_whitespace() || r#""',[]{};|&()="#.contains(c))
            .collect();
        if words.contains(&"push")
            && words
                .iter()
                .any(|w| w.starts_with("--force") || *w == "-f" || w.starts_with('+'))
        {
            return Some("Force push denied. Publish the task branch through PrePR.");
        }
        if words.iter().any(|w| Self::matches(&self.secret_paths, w)) {
            return Some("Secret path denied. Use a sanitized fixture.");
        }
        if writing
            && words
                .iter()
                .any(|w| Self::matches(&self.protected_paths, w))
        {
            return Some("Protected output. Change its source and use the approved generator.");
        }
        None
    }
}

pub(crate) fn serial() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
enum OutcomeCode {
    Passed,
    Failed,
    Gap,
    Excluded,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct ResultRecord {
    repo: String,
    check: String,
    status: OutcomeCode,
    exit: Option<i32>,
    elapsed_ms: u64,
    diagnostic: String,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Evidence {
    input: Vec<u8>,
    spec: Vec<u8>,
    trees: BTreeMap<String, String>,
    results: Vec<ResultRecord>,
    outdated: bool,
    pub(super) report: String,
}

pub(crate) fn snapshot(dir: &Path, policy: &Policy) -> Result<(Vec<vcs::Repo>, Vec<Change>)> {
    let repos = vcs::manifest(dir)?;
    let changes = capture::filtered(&repos, true, policy.secrets())?;
    Ok((repos, changes))
}
pub(super) fn identity(dir: &Path, repos: &[vcs::Repo], changes: &[Change]) -> Result<Vec<u8>> {
    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&(dir, repos))?);
    for repo in repos {
        hash.update(vcs::git(&repo.path, &["rev-parse", "HEAD"])?)
    }
    hash.update(capture::digest(changes));
    Ok(hash.finalize().to_vec())
}
pub(crate) fn stamp(dir: &Path, policy: &Policy) -> Result<Vec<u8>> {
    let (repos, changes) = snapshot(dir, policy)?;
    identity(dir, &repos, &changes)
}
fn touches(repo: &vcs::Repo, f: &Change) -> bool {
    f.repo == repo.name
        || (f.status == "R"
            && f.old_path
                .split_once('/')
                .is_some_and(|(name, _)| name == repo.name))
}
fn trees(repos: &[vcs::Repo], changes: &[Change]) -> Result<BTreeMap<String, String>> {
    repos
        .iter()
        .filter(|r| changes.iter().any(|f| touches(r, f)))
        .map(|r| Ok((r.name.clone(), crate::submission::git::tree(r, "HEAD")?)))
        .collect()
}
fn diagnostic(text: &str) -> String {
    let Some(first) = text.lines().map(str::trim).find(|l| !l.is_empty()) else {
        return String::new();
    };
    let lower = first.to_ascii_lowercase();
    if [
        "token",
        "password",
        "secret",
        "api_key",
        "bearer ",
        "private key",
        "ghp_",
        "authorization",
    ]
    .iter()
    .any(|s| lower.contains(s))
        || lower
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .any(|word| word.starts_with("sk-"))
    {
        return "Sensitive diagnostic omitted".into();
    }
    first
        .chars()
        .filter(|c| !c.is_control())
        .take(240)
        .collect()
}
impl Evidence {
    fn spec_digest(dir: &Path) -> Vec<u8> {
        crate::workflow::spec(&dir.join("work"))
            .ok()
            .and_then(|p| std::fs::read(p).ok())
            .map(|b| Sha256::digest(b).to_vec())
            .unwrap_or_default()
    }
    pub(super) fn pending_for(&self, dir: &Path, repos: &[vcs::Repo], changes: &[Change]) -> bool {
        !self.outdated
            && self.results.is_empty()
            && self.spec == Self::spec_digest(dir)
            && identity(dir, repos, changes).is_ok_and(|id| self.input == id)
    }
    pub(super) fn begin(
        dir: &Path,
        repos: &[vcs::Repo],
        changes: &[Change],
        trusted: bool,
    ) -> Self {
        let input = identity(dir, repos, changes).unwrap_or_default();
        let trees = if trusted {
            trees(repos, changes).unwrap_or_default()
        } else {
            BTreeMap::new()
        };
        let spec = Self::spec_digest(dir);
        Self {
            input,
            trees,
            spec,
            ..Default::default()
        }
    }
    fn add(&mut self, repo: &str, check: &str, status: OutcomeCode, detail: &str) {
        self.results.push(ResultRecord {
            repo: repo.into(),
            check: check.into(),
            status,
            exit: None,
            elapsed_ms: 0,
            diagnostic: detail.into(),
        })
    }
    fn run_profile(
        r: &vcs::Repo,
        profile: &Profile,
        policy: &Policy,
        trusted: bool,
        cancel: &mut impl FnMut() -> bool,
    ) -> Option<ResultRecord> {
        let start = Instant::now();
        let result = external::timed(
            &r.path,
            &profile.command,
            trusted,
            Duration::from_secs(policy.timeout_secs.clamp(1, 7200)),
            cancel,
        )?;
        let status = match result.status {
            Outcome::Pass => OutcomeCode::Passed,
            Outcome::Flag if result.exit.is_some() => OutcomeCode::Failed,
            _ => OutcomeCode::Gap,
        };
        let mut detail = if result.label.ends_with("timed out or stopped") {
            format!(
                "Test command timed out after {} seconds",
                policy.timeout_secs.clamp(1, 7200)
            )
        } else {
            diagnostic(&result.label)
        };
        if status == OutcomeCode::Failed {
            if policy.secrets().is_empty() {
                detail.push_str(&format!("   {}", diagnostic(&result.detail)))
            }
            detail.push_str("   Fix the failure and rerun the configured tests.");
        } else if status == OutcomeCode::Gap {
            detail.push_str("   Check trust, tool path and timeout.");
        }
        Some(ResultRecord {
            repo: r.name.clone(),
            check: "tests".into(),
            status,
            exit: result.exit,
            elapsed_ms: start.elapsed().as_millis() as u64,
            diagnostic: detail,
        })
    }
    pub(super) fn collect(
        &mut self,
        dir: &Path,
        policy: &Policy,
        repos: &[vcs::Repo],
        changes: &[Change],
        trusted: bool,
        cancel: &mut impl FnMut() -> bool,
    ) -> Option<()> {
        let mut tasks = vec![];
        for r in repos {
            if cancel() {
                return None;
            }
            let mut files = changes.iter().filter(|f| touches(r, f)).peekable();
            if files.peek().is_none() {
                continue;
            }
            if let Some(f) = files.find(|f| {
                Policy::matches(&policy.protected_paths, &f.path)
                    || Policy::matches(&policy.protected_paths, &f.old_path)
            }) {
                self.add(
                    &r.name,
                    "protected",
                    OutcomeCode::Failed,
                    &format!(
                        "{} changed a protected path. Edit the source instead.",
                        diagnostic(&f.path)
                    ),
                );
            }
            let profile = policy.profiles.get(&r.origin);
            if profile.is_some_and(|v| v.excluded) {
                self.add(&r.name, "tests", OutcomeCode::Excluded, "Excluded by user");
                continue;
            }
            let Some(profile) = profile.filter(|p| !p.command.trim().is_empty()) else {
                self.add(
                    &r.name,
                    "tests",
                    OutcomeCode::Gap,
                    "Set a test command in Settings > Static checks.",
                );
                continue;
            };
            if trusted && !self.trees.contains_key(&r.name) {
                self.add(
                    &r.name,
                    "tests",
                    OutcomeCode::Gap,
                    "Cannot identify the candidate tree. Check Git status.",
                );
                continue;
            }
            tasks.push((r, profile));
        }
        // Only explicitly independent adjacent profiles share a wave. A
        // serial entry is a barrier and no repository can opt itself in.
        let mut pending = tasks.into_iter().peekable();
        while let Some((r, p)) = pending.next() {
            if cancel() {
                return None;
            }
            if trusted
                && policy.parallel_repos.contains(&r.origin)
                && let Some((other, q)) =
                    pending.next_if(|(repo, _)| policy.parallel_repos.contains(&repo.origin))
            {
                use std::sync::atomic::AtomicBool;
                let stopped = AtomicBool::new(false);
                let (one, two) = std::thread::scope(|scope| {
                    let first = scope.spawn(|| {
                        Self::run_profile(r, p, policy, true, &mut || {
                            stopped.load(Ordering::Relaxed)
                        })
                    });
                    let second = scope.spawn(|| {
                        Self::run_profile(other, q, policy, true, &mut || {
                            stopped.load(Ordering::Relaxed)
                        })
                    });
                    while !first.is_finished() || !second.is_finished() {
                        if cancel() {
                            stopped.store(true, Ordering::Relaxed);
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(30));
                    }
                    (first.join().ok().flatten(), second.join().ok().flatten())
                });
                if stopped.load(Ordering::Relaxed) {
                    return None;
                }
                self.results.extend([one?, two?]);
            } else {
                self.results
                    .push(Self::run_profile(r, p, policy, trusted, cancel)?);
            }
        }
        if cancel() {
            return None;
        }
        self.outdated = snapshot(dir, policy)
            .and_then(|(repos, changes)| {
                Ok(self.input != identity(dir, &repos, &changes)?
                    || (trusted
                        && !self.trees.is_empty()
                        && self.trees != trees(&repos, &changes)?))
            })
            .unwrap_or(true);
        Some(())
    }
    fn verdict(&self) -> Verdict {
        if self.outdated {
            return Verdict::Stale;
        }
        if self.input.is_empty()
            || self.results.is_empty()
            || self.results.iter().any(|r| r.status == OutcomeCode::Gap)
        {
            return Verdict::Gap;
        }
        if self.results.iter().any(|r| r.status == OutcomeCode::Failed) {
            return Verdict::Failed;
        }
        if self.results.iter().any(|r| r.status == OutcomeCode::Passed) {
            Verdict::Passed
        } else {
            Verdict::Exempt
        }
    }
    pub(super) fn rows(&self) -> Vec<String> {
        self.results
            .iter()
            .map(|r| {
                format!(
                    "{} / {}   {:?}   {} ms   {}",
                    r.repo, r.check, r.status, r.elapsed_ms, r.diagnostic
                )
            })
            .collect()
    }
}
impl Summary {
    pub(crate) fn verdict(&self) -> Verdict {
        if let Some(e) = &self.evidence {
            e.verdict()
        } else if self.fingerprint.is_empty() {
            Verdict::Empty
        } else {
            Verdict::Off
        }
    }
    pub(crate) fn label(&self) -> String {
        if self.evidence.is_none() {
            String::new()
        } else {
            format!("\nVerification   {}", self.verdict().label())
        }
    }
    pub(crate) fn failure(&self) -> String {
        let Some(e) = &self.evidence else {
            return "No verification evidence".into();
        };
        let first = e
            .results
            .iter()
            .find(|r| matches!(r.status, OutcomeCode::Gap | OutcomeCode::Failed));
        let reason = first
            .map(|r| format!("{} / {}   {}", r.repo, r.check, r.diagnostic))
            .unwrap_or_else(|| "Refresh the worktrees and rerun checks.".into());
        format!(
            "Verification   {}   {reason} {}",
            e.verdict().label(),
            e.report
        )
    }
    pub(super) fn unavailable(&mut self, cfg: &Settings, root: &Path, why: &str) {
        if cfg.policy(root).active() {
            let mut e = Evidence::default();
            e.add("workspace", "capture", OutcomeCode::Gap, why);
            self.evidence = Some(Box::new(e));
            self.config = cfg.signature(root);
        }
    }
    pub(crate) fn configured(&self, cfg: &Settings, root: &Path) -> bool {
        self.config == cfg.signature(root)
    }
    pub(crate) fn invalidate(&mut self) {
        if let Some(release) = &mut self.release {
            release.passed.clear();
        }
        if let Some(e) = &mut self.evidence {
            e.outdated = true
        }
    }
    pub(crate) fn current(&self, dir: &Path, root: &Path, cfg: &Settings) -> bool {
        self.config == cfg.signature(root)
            && self.evidence.as_ref().is_some_and(|e| {
                !e.outdated && stamp(dir, cfg.policy(root)).is_ok_and(|s| s == e.input)
            })
    }
    pub(crate) fn progress(&self) -> Vec<u8> {
        if let Some(e) = &self.evidence {
            let state = e
                .results
                .iter()
                .map(|r| (&r.repo, &r.check, &r.status, r.exit))
                .collect::<Vec<_>>();
            serde_json::to_vec(&state).unwrap_or_default()
        } else {
            self.rows.as_bytes().to_vec()
        }
    }
    pub(crate) fn covers(&self, name: &str, tree: &str) -> bool {
        self.verdict() == Verdict::Passed
            && self.evidence.as_ref().is_some_and(|e| {
                e.trees.get(name).is_some_and(|id| id == tree)
                    && e.results.iter().any(|r| {
                        r.repo == name && r.check == "tests" && r.status == OutcomeCode::Passed
                    })
            })
    }
    pub(crate) fn input_stamp(&self) -> Option<Vec<u8>> {
        self.evidence.as_ref().map(|e| e.input.clone())
    }
    pub(crate) fn report(&self) -> &str {
        self.evidence.as_ref().map_or("", |e| e.report.as_str())
    }
    pub(crate) fn matches_spec(&self, spec: &[u8]) -> bool {
        self.evidence.as_ref().is_some_and(|e| e.spec == spec)
    }
    pub(crate) fn scope(&self) -> usize {
        self.evidence.as_ref().map_or(0, |e| e.trees.len())
    }
}
