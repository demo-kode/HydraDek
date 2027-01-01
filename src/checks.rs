//! Deterministic, task-local checks. The model never supplies executables or verdicts.
mod builtin;
mod external;
pub(crate) mod feedback;
pub(crate) mod independent;
pub(crate) mod verdict;
mod verification;
use verification::Evidence;
pub(crate) use verification::serial;
pub use verification::{Mode, Policy, Profile};
pub(crate) use verification::{snapshot, stamp};
#[cfg(test)]
mod tests;

use crate::{
    capture::{self, Change},
    vcs,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    Types,
    Lint,
    Complexity,
    Duplication,
    DeadCode,
    Dependencies,
}
use Check::*;
pub const ALL: [Check; 6] = [Types, Lint, Complexity, Duplication, DeadCode, Dependencies];

impl Check {
    pub fn name(self) -> &'static str {
        match self {
            Types => "Type checker",
            Lint => "Lint",
            Complexity => "Cyclomatic complexity",
            Duplication => "Code duplication",
            DeadCode => "Dead code",
            Dependencies => "Dependencies",
        }
    }
    fn description(self) -> &'static str {
        match self {
            Types => {
                "Installed tools by project. Cargo check, tsc, mypy, Go vet or dotnet build. Requires workspace trust."
            }
            Lint => {
                "Built in. Conflict markers, trailing spaces and mixed indentation in changed source files."
            }
            Complexity => {
                "Built in. Estimate per function from branch points. Flag scores above 10."
            }
            Duplication => {
                "Built in. Find repeated blocks of 8 significant lines in changed source files."
            }
            DeadCode => {
                "Built in. Flag statements after unconditional exits. Does not infer unused symbols."
            }
            Dependencies => {
                "Built in. Inspect Cargo and npm lockfile metadata. Optional OSV-Scanner uses a local advisory database in trusted workspaces."
            }
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Tool {
    pub enabled: bool,
    pub command: String,
}
impl Default for Tool {
    fn default() -> Self {
        Self {
            enabled: true,
            command: String::new(),
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub tools: BTreeMap<Check, Tool>,
    pub verification: BTreeMap<PathBuf, Policy>,
    pub trusted_roots: BTreeSet<PathBuf>,
}
impl Settings {
    pub fn tool(&self, i: usize) -> Tool {
        self.tools.get(&ALL[i]).cloned().unwrap_or_default()
    }
    pub fn tool_mut(&mut self, i: usize) -> &mut Tool {
        self.tools.entry(ALL[i]).or_default()
    }
    pub fn reset(&mut self, i: usize) {
        self.tools.remove(&ALL[i]);
    }
    pub fn detail(&self, i: usize, root: &Path) -> Vec<String> {
        let trusted = self.trusted_roots.contains(root);
        let Some(check) = ALL.get(i) else {
            return vec![root.display().to_string(),
                "Allow installed and custom tools to run automatically in every task worktree in this workspace.".into(),
                "These tools can run project scripts and plugins with your permissions. Only enable this for code you trust.".into(),
                "Bundled scans run either way. Changes apply on the next run.".into()];
        };
        let tool = self.tool(i);
        let mut lines = vec![
            check.name().into(),
            if tool.command.is_empty() {
                check.description().into()
            } else {
                format!("Custom tool\n{}", tool.command)
            },
        ];
        if !tool.enabled {
            lines.push("Disabled".into());
        } else if !trusted && (*check == Types || !tool.command.is_empty()) {
            lines.push("Select Trust workspace to allow external commands.".into());
        }
        lines.push("Enter a program and arguments to replace this check. Runs once per changed repository, without a shell.".into());
        lines
    }
    fn signature(&self, root: &Path) -> Vec<u8> {
        let tools = std::array::from_fn::<_, 6, _>(|i| self.tool(i));
        let legacy = (tools, self.trusted_roots.contains(root));
        let bytes = if self.policy(root).active() {
            serde_json::to_vec(&(legacy, self.policy(root)))
        } else {
            serde_json::to_vec(&legacy)
        };
        Sha256::digest(bytes.unwrap()).to_vec()
    }
}

pub(crate) fn parse(text: &str) -> Result<Vec<String>> {
    ensure!(
        text.len() <= 4096 && !text.chars().any(char::is_control),
        "Enter one command line"
    );
    let mut words = Vec::new();
    let mut part = String::new();
    let mut quote = None;
    for ch in text.chars() {
        match quote {
            Some(end) if end == ch => quote = None,
            Some(_) => part.push(ch),
            None if matches!(ch, '"' | '\'') => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !part.is_empty() {
                    words.push(std::mem::take(&mut part))
                }
            }
            None => part.push(ch),
        }
    }
    ensure!(quote.is_none(), "Close the quoted argument");
    if !part.is_empty() {
        words.push(part)
    }
    ensure!(!words.is_empty(), "Choose a program");
    let exe = Path::new(&words[0]);
    ensure!(
        exe.is_absolute() || !words[0].contains(['/', '\\']),
        "Use a program name or absolute path"
    );
    Ok(words)
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Summary {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) release: Option<ReleaseCheck>,
    pub(crate) evidence: Option<Box<Evidence>>,
    #[serde(skip)]
    pub(crate) serial: u64,
    pub(crate) rows: String,
    pub(crate) fingerprint: Vec<u8>,
    config: Vec<u8>,
    passed: usize,
    flagged: usize,
    gaps: usize,
    disabled: usize,
}
// A Tester report never counts as evidence for a required workspace command.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ReleaseCheck {
    pub tester: String,
    pub passed: Vec<u8>,
}
pub(crate) fn release_stamp(
    dir: &Path,
    root: &Path,
    settings: &Settings,
) -> Result<(Vec<u8>, Vec<u8>)> {
    let (repos, changes) = snapshot(dir, settings.policy(root))?;
    let mut hash = Sha256::new();
    hash.update(verification::identity(dir, &repos, &changes)?);
    hash.update(settings.signature(root));
    // Evidence must follow the runner as well as the files. Only the digest
    // is kept. Never serialize environment variables into user-visible logs.
    for key in [
        "PATH",
        "RUSTUP_TOOLCHAIN",
        "RUSTFLAGS",
        "CARGO_BUILD_TARGET",
        "GOFLAGS",
        "GOTOOLCHAIN",
        "NODE_ENV",
        "VIRTUAL_ENV",
        "DOTNET_ROOT",
    ] {
        hash.update(key);
        if let Some(value) = std::env::var_os(key) {
            hash.update(value.as_encoded_bytes());
        }
        hash.update([0]);
    }
    if settings.policy(root).active() {
        for profile in settings
            .policy(root)
            .profiles
            .values()
            .filter(|p| !p.excluded)
        {
            if let Ok(args) = parse(&profile.command)
                && let Some(exe) = args.first().and_then(|p| crate::setup::locate(p))
                && let Ok(meta) = exe.metadata()
            {
                hash.update(exe.as_os_str().as_encoded_bytes());
                hash.update(meta.len().to_le_bytes());
                if let Some(since) = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                {
                    hash.update(since.as_nanos().to_le_bytes());
                }
            }
        }
    }
    let spec = crate::workflow::spec(&dir.join("work"))?;
    if spec.try_exists()? {
        hash.update(std::fs::read(spec)?);
    }
    Ok((hash.finalize().to_vec(), capture::digest(&changes)))
}
impl Summary {
    fn counts(&self) -> String {
        format!(
            "{} passed   {} flagged   {} gaps   {} off",
            self.passed, self.flagged, self.gaps, self.disabled
        )
    }
}
pub(crate) fn notice(
    previous: Option<&Summary>,
    fingerprint: &[u8],
    cfg: &Settings,
    root: &Path,
) -> String {
    match previous {
        None => "Static checks   No results for this task".into(),
        Some(s) if s.fingerprint.is_empty() && s.evidence.is_some() => {
            format!(
                "Verification   {}   Capture unavailable",
                s.verdict().label()
            )
        }
        Some(s) if s.fingerprint.is_empty() => {
            "Static checks   No verified changes to check".into()
        }
        Some(s) if s.fingerprint != fingerprint || s.config != cfg.signature(root) => {
            "Static checks   Outdated for this diff or configuration".into()
        }
        Some(s) if let Some(release) = &s.release => format!(
            "Full regression   {}   ·   Static checks   {}",
            if release.passed.is_empty() {
                "Unverified"
            } else {
                "Passed"
            },
            s.counts()
        ),
        Some(s) if s.evidence.is_some() => format!(
            "Verification   {}   ·   Static checks   {}",
            s.verdict().label(),
            s.counts()
        ),
        Some(s) => format!("Static checks   {}", s.counts()),
    }
}

#[derive(Debug)]
enum Outcome {
    Pass,
    Flag,
    Gap,
    Off,
}
struct ResultLine {
    exit: Option<i32>,
    status: Outcome,
    label: String,
    detail: String,
}
impl ResultLine {
    fn gap(label: impl Into<String>) -> Self {
        Self {
            exit: None,
            status: Outcome::Gap,
            label: label.into(),
            detail: String::new(),
        }
    }
}
#[derive(Default)]
struct Report {
    summary: Summary,
    rows: Vec<String>,
    details: String,
}
impl Report {
    fn record(&mut self, repo: &str, check: Check, result: ResultLine) {
        let label = match result.status {
            Outcome::Pass => {
                self.summary.passed += 1;
                "OK"
            }
            Outcome::Flag => {
                self.summary.flagged += 1;
                "Flag"
            }
            Outcome::Gap => {
                self.summary.gaps += 1;
                "Gap"
            }
            Outcome::Off => {
                self.summary.disabled += 1;
                "Off"
            }
        };
        let line = format!("{repo} / {}   {label}   {}", check.name(), result.label);
        self.rows.push(line.clone());
        if self.details.len() < 128 * 1024 {
            self.details
                .push_str(&format!("### {line}\n\n{}\n\n", result.detail));
        }
    }
    fn finish(mut self, dir: &Path, pending: bool) -> (Summary, String) {
        let mut brief = format!("Static checks   {}", self.summary.counts());
        if pending {
            brief.push_str("\nFinal regression pending independent review.");
        } else {
            brief.push_str(&self.summary.label());
        }
        for row in self.rows.iter().take(12) {
            brief.push_str("\n- ");
            brief.push_str(row);
        }
        if self.rows.len() > 12 {
            brief.push_str(&format!(
                "\n- {} more results in the report",
                self.rows.len() - 12
            ));
        }
        let body = self.rows.join("\n");
        let report = format!(
            "## Summary\n{brief}\n\n## Full report\n{body}\n\n{}",
            self.details
        );
        let handoff = crate::reports::handoff(dir, "Checks", &report);
        if let Some(e) = &mut self.summary.evidence
            && handoff != report
        {
            e.report = handoff
                .lines()
                .find(|l| l.starts_with("[Full report]"))
                .unwrap_or_default()
                .to_string();
        }
        self.summary.rows = self
            .rows
            .iter()
            .take(100)
            .map(|r| format!("- {r}\n"))
            .collect();
        if self.rows.len() > 100 {
            self.summary
                .rows
                .push_str("See the full report in the lead conversation for remaining rows.")
        }
        (
            self.summary,
            if handoff == report {
                format!("{brief}\nDetailed report could not be saved.")
            } else {
                handoff
            },
        )
    }
}

pub(crate) fn run(
    dir: &Path,
    root: &Path,
    settings: &Settings,
    cancel: impl FnMut() -> bool,
) -> Option<(Summary, String)> {
    stage(dir, root, settings, false, cancel)
}

pub(crate) fn stage(
    dir: &Path,
    root: &Path,
    settings: &Settings,
    defer: bool,
    mut cancel: impl FnMut() -> bool,
) -> Option<(Summary, String)> {
    if cancel() {
        return None;
    }
    let mut report = Report::default();
    report.summary.serial = verification::serial();
    let Ok((repos, changes)) = vcs::manifest(dir).and_then(|repos| {
        let changes = capture::filtered(&repos, true, settings.policy(root).secrets())?;
        Ok((repos, changes))
    }) else {
        report.summary.unavailable(
            settings,
            root,
            "Could not capture worktrees. Check protected paths and Git status.",
        );
        let msg = format!(
            "Static checks   Gap   Could not read the worktrees. Check protected paths and Git status.{}",
            report.summary.label()
        );
        return Some((report.summary, msg));
    };
    report.summary.fingerprint = capture::digest(&changes);
    if changes.is_empty() {
        report.summary.config = settings.signature(root);
        let msg = format!(
            "Static checks   No changed worktree files{}",
            report.summary.label()
        );
        return Some((report.summary, msg));
    }
    let policy = settings.policy(root);
    if policy.active() {
        report.summary.evidence = Some(Box::new(Evidence::begin(
            dir,
            &repos,
            &changes,
            settings.trusted_roots.contains(root),
        )));
    }
    report.summary.config = settings.signature(root);
    let trusted = settings.trusted_roots.contains(root);
    for repo in &repos {
        if cancel() {
            return None;
        }
        let files: Vec<&Change> = changes
            .iter()
            .filter(|c| {
                c.repo == repo.name
                    || c.status == "R"
                        && c.old_path
                            .split_once('/')
                            .is_some_and(|(from, _)| from == repo.name)
            })
            .collect();
        if files.is_empty() {
            continue;
        }
        let mut builtin = builtin::scan(repo, &files, settings, &mut cancel)?;
        for (index, check) in ALL.iter().copied().enumerate() {
            if cancel() {
                return None;
            }
            let tool = settings.tool(index);
            let record = |report: &mut Report, mut outcome: ResultLine| {
                if !policy.secrets().is_empty() && outcome.exit.is_some() {
                    outcome.detail.clear();
                }
                report.record(&repo.name, check, outcome)
            };
            if !tool.enabled {
                record(
                    &mut report,
                    ResultLine {
                        exit: None,
                        status: Outcome::Off,
                        label: String::new(),
                        detail: String::new(),
                    },
                );
            } else if !tool.command.is_empty() {
                record(
                    &mut report,
                    external::run(&repo.path, &tool.command, trusted, &mut cancel)?,
                );
            } else if check == Types {
                if !trusted {
                    record(
                        &mut report,
                        ResultLine::gap("Trust workspace to run external tools"),
                    );
                    continue;
                }
                let projects = external::projects(repo, &files);
                if projects.is_empty() {
                    record(&mut report, ResultLine::gap("No supported project found"));
                }
                if projects.len() > 12 {
                    record(
                        &mut report,
                        ResultLine::gap("Only the first 12 projects checked"),
                    );
                }
                for (path, command) in projects.into_iter().take(12) {
                    let mut result = external::run(&path, command, trusted, &mut cancel)?;
                    if path != repo.path {
                        result.label = format!(
                            "{}   {}",
                            path.strip_prefix(&repo.path).unwrap_or(&path).display(),
                            result.label
                        );
                    }
                    record(&mut report, result);
                }
            } else {
                record(
                    &mut report,
                    builtin
                        .remove(&check)
                        .unwrap_or_else(|| ResultLine::gap("No applicable files")),
                );
                if check == Dependencies {
                    let result = if trusted && crate::setup::locate("osv-scanner").is_some() {
                        external::run(
                            &repo.path,
                            "osv-scanner scan source --offline --recursive .",
                            true,
                            &mut cancel,
                        )?
                    } else {
                        ResultLine::gap("Advisories not scanned (needs trust and OSV-Scanner)")
                    };
                    record(&mut report, result);
                }
            }
        }
    }
    if !defer && let Some(evidence) = &mut report.summary.evidence {
        evidence.collect(dir, policy, &repos, &changes, trusted, &mut cancel)?;
        report.rows.splice(0..0, evidence.rows());
    }
    if cancel() {
        return None;
    }
    Some(report.finish(dir, defer))
}

// Reuse the static scan. Never let a test run on a different candidate
// certify the snapshot that was reviewed.
pub(crate) fn regression(
    dir: &Path,
    root: &Path,
    settings: &Settings,
    mut summary: Summary,
    mut cancel: impl FnMut() -> bool,
) -> Option<(Summary, String)> {
    let policy = settings.policy(root);
    summary.serial = serial();
    if summary.evidence.is_none() {
        return Some((summary, "No candidate for regression.".into()));
    }
    let snapshot = snapshot(dir, policy).ok();
    if let Some((repos, changes)) = snapshot
        && summary.configured(settings, root)
        && let Some(evidence) = summary.evidence.as_mut()
        && evidence.pending_for(dir, &repos, &changes)
    {
        evidence.collect(
            dir,
            policy,
            &repos,
            &changes,
            settings.trusted_roots.contains(root),
            &mut cancel,
        )?;
        let mut rows = evidence.rows();
        rows.extend(
            summary
                .rows
                .lines()
                .map(|s| s.trim_start_matches("- ").to_owned()),
        );
        let details = summary.report().to_string();
        Some(
            Report {
                summary,
                rows,
                details,
            }
            .finish(dir, false),
        )
    } else {
        summary.invalidate();
        Some((
            summary,
            "Verification outdated. The reviewed candidate changed.".into(),
        ))
    }
}
