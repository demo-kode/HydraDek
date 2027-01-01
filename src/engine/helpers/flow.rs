//! Per-request scheduling. Only HydraDek assigns phases and assessment scope.
use super::*;
use crate::checks::{Mode, feedback::Boundary};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Phase {
    #[default]
    Normal,
    Draft,
    Read,
    Recheck,
    Focus,
    Full,
    Final,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(in crate::engine) enum Risk {
    Low,
    Normal,
    #[default]
    High,
}
impl Risk {
    fn planned(spec: &str) -> Self {
        let spec = spec.to_lowercase();
        let mut risk = None;
        for line in spec.lines().map(str::trim) {
            if let Some(value) = line.trim_start_matches("- ").strip_prefix("risk:") {
                let next = match value.trim() {
                    "low" => Self::Low,
                    "normal" | "medium" => Self::Normal,
                    _ => Self::High,
                };
                risk = Some(next.max(risk.unwrap_or(Self::Low)));
            }
        }
        if spec.split(['\n', '.', ';']).any(sensitive_statement) {
            Self::High
        } else {
            risk.unwrap_or_default()
        }
    }

    // The route's effort is the user's ceiling. Never change the provider,
    // select a level the CLI excludes, or raise a low fixed budget.
    pub(in crate::engine) fn adapt(self, model: &mut Model, provider: &Provider, role: usize) {
        let levels = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];
        let Some(configured) = levels.iter().position(|e| *e == model.effort) else {
            return;
        };
        let ceiling = match (self, role) {
            (Self::High, _) | (_, 5) => return,
            (Self::Low, 1 | 4) => 2,
            (Self::Low, _) | (Self::Normal, 0 | 1 | 4) => 3,
            _ => 4,
        };
        if configured <= ceiling {
            return;
        }
        let supported = provider.efforts.get(&model.name).filter(|s| !s.is_empty());
        // Use the same common levels as the Models picker for built-in CLIs.
        if supported.is_none() && !provider.builtin_codex() && !provider.builtin_claude() {
            return;
        }
        for level in &levels[ceiling..configured] {
            if supported.is_none_or(|s| s.iter().any(|v| v == level)) {
                model.effort = (*level).into();
                break;
            }
        }
    }
}

// Only interpret exclusions in plan prose. Changed paths always go through
// sensitive() directly, regardless of the Leader's estimate.
fn sensitive_statement(text: &str) -> bool {
    let statement = text.trim().trim_start_matches(['-', '*']).trim_start();
    if !sensitive(statement) {
        return false;
    }
    // Bound headings to one statement. A following sentence can add risk.
    if statement
        .split(|c: char| !c.is_ascii_alphabetic())
        .any(|word| {
            matches!(
                word,
                "but" | "except" | "unless" | "however" | "instead" | "excluding" | "apart"
            )
        })
    {
        return true;
    }
    if statement.starts_with("excludes:") || statement.starts_with("out of scope:") {
        return false;
    }
    // Accept only unambiguous lists such as "No UI, auth or installer changes".
    // "No testing required for installer changes" must still widen testing.
    let Some(topics) = statement.strip_prefix("no ").and_then(|rest| {
        rest.strip_prefix("changes to ")
            .or_else(|| rest.strip_suffix(" changes"))
    }) else {
        return true;
    };
    topics
        .split(',')
        .flat_map(|s| s.split(" or "))
        .flat_map(|s| s.split(" and "))
        .any(|topic| {
            let topic = topic.trim();
            let item = topic.strip_prefix("the ").unwrap_or(topic);
            sensitive(item) && !item.chars().all(|c| c.is_ascii_alphanumeric())
        })
}

fn sensitive(s: &str) -> bool {
    s.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| {
        matches!(
            w,
            "security"
                | "auth"
                | "authentication"
                | "authorization"
                | "credentials"
                | "permissions"
                | "crypto"
                | "encryption"
                | "migration"
                | "migrations"
                | "payments"
                | "concurrency"
                | "unsafe"
                | "installer"
                | "firmware"
                | "schema"
                | "protocol"
                | "destructive"
        )
    })
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Block,
    Optional,
    Ready,
    #[default]
    Unknown,
}
pub(super) fn verdict(report: &str) -> Verdict {
    let mut result = Verdict::Unknown;
    for line in report.lines() {
        match line.trim().to_ascii_lowercase().as_str() {
            "verdict: block" | "verdict: blocked" => return Verdict::Block,
            "verdict: optional" => result = Verdict::Optional,
            "verdict: ready" if result == Verdict::Unknown => result = Verdict::Ready,
            _ => {}
        }
    }
    result
}
pub(super) fn passed(text: &str) -> bool {
    verdict(text) == Verdict::Ready
}

#[derive(Default)]
struct Baseline {
    files: BTreeMap<String, Vec<u8>>,
    bases: BTreeMap<String, String>,
    findings: Vec<String>,
}
impl Baseline {
    fn capture(snapshot: &Boundary) -> Self {
        Self {
            files: snapshot.keys(),
            bases: snapshot.bases().clone(),
            findings: vec![],
        }
    }
    fn changed(&self, previous: Option<&Self>) -> Vec<String> {
        let old = previous.filter(|p| p.bases == self.bases);
        self.files
            .keys()
            .chain(old.into_iter().flat_map(|p| p.files.keys()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|k| self.files.get(*k) != old.and_then(|p| p.files.get(*k)))
            .cloned()
            .collect()
    }
}

#[derive(Default)]
pub(super) struct Flow {
    // The task branch can contain weeks of unrelated work. Keep this
    // baseline for a single user request, including its correction rounds.
    start: Option<Baseline>,
    started: bool,
    paths: Vec<String>,
    pub(super) reason: &'static str,
    expand: bool,
    previous: Option<Baseline>,
    candidate: Option<Baseline>,
    pub(super) risk: Risk,
    verdict: Verdict,
    pub(super) configured: bool,
    pub(super) deferred: bool,
    failing: bool,
    pub(super) incomplete: bool,
    pub(super) tester: Option<String>,
}

impl Flow {
    pub(super) fn begin(&mut self, run: &Run) {
        self.verdict = Verdict::Unknown;
        self.failing = false;
        self.incomplete = false;
        self.tester = None;
        self.candidate = None;
        self.configured = run.settings.checks.policy(&run.root).mode != Mode::Off;
        self.risk = crate::workflow::spec(&run.dir.join("work"))
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|s| Risk::planned(&s))
            .unwrap_or_default();
        self.deferred = false;
    }
    pub(super) fn start(&mut self, snapshot: Option<&Boundary>) {
        if self.started {
            return;
        }
        self.started = true;
        self.start = snapshot.map(Baseline::capture);
    }
    pub(super) fn scope(&mut self, snapshot: Option<&Boundary>) {
        self.assess(snapshot.map(Baseline::capture));
    }
    fn assess(&mut self, candidate: Option<Baseline>) {
        self.candidate = candidate;
        self.paths.clear();
        self.reason = "No reliable snapshot";
        let Some(now) = self.candidate.as_ref() else {
            self.risk = Risk::High;
            return;
        };
        let prior = self.start.as_ref().filter(|b| b.bases == now.bases);
        self.paths = now.changed(prior);
        let touched = self
            .paths
            .iter()
            .filter_map(|s| s.split_once('/').map(|p| p.0))
            .collect::<BTreeSet<_>>();
        let comparable = prior.is_some()
            || self
                .start
                .as_ref()
                .is_some_and(|b| b.bases.is_empty() && now.bases.len() == 1);
        self.reason = if !comparable {
            "Baseline changed"
        } else if touched.is_empty() {
            "No changed files identified"
        } else if touched.len() > 1 {
            "Multiple repositories"
        } else if self.paths.len() > 12 {
            "Broad change"
        } else if self.paths.iter().any(|p| sensitive(&p.to_lowercase())) {
            "Sensitive path"
        } else {
            if self.expand {
                self.risk = Risk::High;
                self.reason = "Expanded by an independent check";
            } else if self.paths.len() > 3 && self.risk == Risk::Low {
                self.risk = Risk::Normal;
                self.reason = "More than three files";
            } else {
                self.reason = match self.risk {
                    Risk::High => "High or unspecified risk in spec",
                    Risk::Normal => "Normal risk in spec",
                    Risk::Low => "Bounded change in one repository",
                };
            }
            return;
        };
        self.risk = Risk::High;
    }
    pub(super) fn paths(&self) -> &[String] {
        &self.paths
    }
    pub(super) fn focused(&self) -> bool {
        self.risk == Risk::Low && !self.paths.is_empty() && !self.expand
    }
    pub(super) fn scope_jobs(&self, jobs: &mut [Job]) {
        if !self.focused() {
            return;
        }
        for job in jobs {
            job.evidence = json!({"assigned":job.evidence,"request_paths":self.paths,
                "scope":"Small change. Focus on these paths and affected behavior, including changed or removed tests. Inspect relevant hunks and callers. Earlier unrelated task changes are outside this request. If evidence shows wider impact or the relevant tests cannot be isolated, include Regression: FULL on its own line in the summary and explain why. HydraDek will schedule it."});
        }
    }
    fn expansion(&mut self, text: &str) {
        if text
            .lines()
            .any(|s| s.trim().eq_ignore_ascii_case("Regression: FULL"))
        {
            self.expand = true;
            self.risk = Risk::High;
        }
    }
    pub(super) fn prepare_review(&mut self, jobs: &mut [Job]) {
        let Some(now) = self.candidate.as_ref() else {
            return;
        };
        let Some(previous) = self
            .previous
            .as_ref()
            .filter(|p| p.bases == now.bases && !p.findings.is_empty())
        else {
            return;
        };
        let paths = now.changed(Some(previous));
        let incremental = !paths.is_empty() && paths.len() <= 12 && self.risk != Risk::High;
        for job in jobs {
            job.evidence = json!({"assigned":job.evidence,"prior_findings":previous.findings,
                "scope":if incremental {"Incremental review. Recheck changed paths, affected callers, prior findings and any new risk. Expand if uncertain."} else {"Full review. Reconcile all prior findings."},
                "changed_since_review": if incremental {Some(&paths)} else {None}});
        }
    }
    pub(super) fn record_review(&mut self, batch: &Value) {
        let mut findings = vec![];
        let mut decision = Verdict::Ready;
        for row in results(batch) {
            let text = row["report"].as_str().unwrap_or_default();
            self.expansion(text);
            let v = verdict(text);
            decision = match (decision, v) {
                (Verdict::Block, _) | (_, Verdict::Block) => Verdict::Block,
                (Verdict::Unknown, _) | (_, Verdict::Unknown) => Verdict::Unknown,
                (Verdict::Optional, _) | (_, Verdict::Optional) => Verdict::Optional,
                _ => Verdict::Ready,
            };
            findings.push(text.to_string());
        }
        if findings.is_empty() {
            return;
        }
        self.verdict = decision;
        if let Some(mut checkpoint) = self.candidate.take() {
            checkpoint.findings = findings;
            self.previous = Some(checkpoint);
        }
    }
    pub(super) fn may_continue(&self, jobs: &[Job]) -> bool {
        !matches!(self.verdict, Verdict::Optional | Verdict::Ready)
            || self.failing
            || jobs
                .iter()
                .filter(|j| j.operation == Specialty::Coder)
                .all(|j| {
                    ["blocker:", "acceptance:"].iter().any(|prefix| {
                        j.reason
                            .trim()
                            .to_lowercase()
                            .strip_prefix(prefix)
                            .is_some_and(|detail| !detail.trim().is_empty())
                    })
                })
    }
    pub(super) fn record_tests(&mut self, batch: &Value) {
        for row in results(batch) {
            if self.tester.is_none() {
                self.tester = row["name"].as_str().map(str::to_owned);
            }
            let text = row["report"].as_str().unwrap_or_default();
            self.expansion(text);
            self.failing |= verdict(text) != Verdict::Ready;
        }
    }
    pub(super) fn blocked(&self) -> bool {
        self.incomplete || self.failing || self.verdict == Verdict::Block
    }
    pub(super) fn release_job(tester: &str) -> Job {
        let mut job = Self::default().regression();
        if !tester.is_empty() {
            job.target.resume(tester);
        }
        job.goal = "Run the complete regression suite for this release candidate. Use isolated test outputs. Leave the user's running app, data and settings untouched. Report commands, test counts, failures and gaps. Include exactly one standalone line in the summary, Verdict: READY only if the full suite ran and passed, otherwise Verdict: BLOCK. No repository edits, installation, publishing or deployment.".into();
        job
    }
    pub(super) fn regression(&self) -> Job {
        let mut target = SubtaskTarget::named("Tester");
        if let Some(tester) = &self.tester {
            target.resume(tester);
        }
        Job {
            operation: Specialty::Tester,
            target,
            phase: Phase::Final,
            draft: None,
            risk: self.risk,
            goal: "Run final regression on the reviewed candidate. Report failures and gaps without editing.".into(),
            audit: false,
            reason: String::new(),
            wait: false,
            check: Value::Null,
            evidence: Value::Null,
        }
    }
}

pub(super) fn results(batch: &Value) -> impl Iterator<Item = &Value> {
    batch["results"].as_array().into_iter().flatten()
}
impl Job {
    pub(super) fn instruction(&self, configured: bool) -> &'static str {
        match self.phase {
            Phase::Read => {
                "EARLY REVIEW. Read only the stable production and test diff. No commands that change files. Identify concrete defects and compare the spec. A short follow-up with test evidence will request your final decision. Return observations only."
            }
            Phase::Recheck => {
                "Revalidate the changed candidate against spec.md. Read only. Check affected behavior and earlier findings. The harness runs full regression separately. Reviewer must reconcile all previous blockers and include Blast radius with planned vs actual scope. Never install, publish or change files."
            }
            Phase::Draft => {
                "PARALLEL TEST DESIGN. Coder is working concurrently. Prepare independent tests and fixtures in separate test files from the spec. Prefer existing focused cases and shared fixtures. Cover observable behavior, boundaries and regressions without duplicating tests or mirroring implementation details. No production files, inline tests, builds, execution or packaging in this phase. If tests must be inline, plan them and defer editing until validation. Return your test paths and assumptions. Include Validation: READY on its own line only if test authoring is complete and validation needs no further edits."
            }
            Phase::Focus => {
                "FOCUSED VALIDATION. Production editing finished. Use the independent tests already prepared if present. Complete missing tests. Run the most relevant test first, then affected cases and directly related regressions. Use test filters, cached builds and isolated outputs. After corrections rerun failing and affected cases. Keep assertions meaningful. Report commands, results and gaps. No full suite, unrelated checks, packaging or release builds now unless the focused tests inherently require them. Give a standalone Verdict: READY for verified success or Verdict: BLOCK for a failure or missing evidence."
            }
            Phase::Full if configured => {
                "HIGH RISK. Complete independent tests and exercise affected behavior now. HydraDek runs configured full regression before review. Never duplicate the configured command."
            }
            Phase::Full => {
                "HIGH OR UNKNOWN RISK. Complete independent tests and run the full relevant regression now, before review. Report exact results and gaps. Include Coverage: release on its own line only if the entire release suite ran and passed with no gaps."
            }
            Phase::Final => {
                "FINAL REGRESSION. Execution only, no edits. Reuse fresh evidence for identical inputs. Run the complete relevant suite once, report evidence and gaps. Include Coverage: release on its own line only if the entire release suite ran and passed with no gaps. Include Verdict: READY or Verdict: BLOCK on its own line."
            }
            Phase::Normal if self.audit => {
                "Return exactly one standalone line in the summary before Blast radius: Verdict: BLOCK for a concrete acceptance, safety, correctness or verification blocker, Verdict: OPTIONAL for suggestions only, or Verdict: READY for no issues. Label optional ideas separately. Reconcile prior findings. Respect incremental scope in the evidence when provided. Final regression may still be pending by design."
            }
            Phase::Normal if self.operation == Specialty::Coder => {
                "Only edit production files. Tester owns test files and fixtures and may be writing them now. Share paths to useful artifacts. Avoid duplicate builds, packaging, shared build outputs and full suite runs."
            }
            _ => "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn risk_follows_current_change_even_on_fresh_projects() {
        fn baseline(paths: &[&str]) -> Baseline {
            Baseline {
                bases: BTreeMap::from([("repo".into(), "base".into())]),
                files: paths.iter().map(|p| (p.to_string(), vec![1])).collect(),
                ..Default::default()
            }
        }
        for (paths, risk) in [
            (vec!["repo/message.txt"], Risk::Low),
            (vec!["repo/ui.ts", "repo/ui.test.ts"], Risk::Low),
            (
                vec!["repo/one", "repo/two", "repo/three", "repo/four"],
                Risk::Normal,
            ),
            (vec!["repo/permissions.rs"], Risk::High),
            (vec!["repo/installer/setup.wxs"], Risk::High),
            (vec!["repo/one", "other/two"], Risk::High),
        ] {
            let mut flow = Flow {
                risk: Risk::Low,
                start: Some(baseline(&[])),
                ..Default::default()
            };
            flow.assess(Some(baseline(&paths)));
            assert_eq!(flow.risk, risk);
            assert_eq!(flow.focused(), risk == Risk::Low);
        }
        let mut flow = Flow {
            risk: Risk::Low,
            start: Some(Baseline::default()),
            ..Default::default()
        };
        flow.assess(Some(baseline(&["repo/theme.css"])));
        assert!(flow.focused());
        flow.record_tests(
            &json!({"results":[{"report":"Regression: FULL\nShared rendering library."}]}),
        );
        assert!(!flow.focused());
        assert_eq!(flow.risk, Risk::High);
        let mut flow = Flow {
            risk: Risk::Low,
            ..Default::default()
        };
        flow.assess(Some(baseline(&["repo/theme.css"])));
        assert_eq!(flow.risk, Risk::High);
    }
    #[test]
    fn explicit_exclusions_preserve_declared_risk() {
        let plan = "Risk: normal\nOne repository. No public interface, settings, data, dependency, audio, capture, installer or other platform changes. Check the timer.";
        assert_eq!(Risk::planned(plan), Risk::Normal);
        for line in [
            "No auth changes.",
            "- No changes to the installer.",
            "Rename widget. No security, migration, or installer changes.",
            "No changes to auth or permissions.",
            "Excludes: database migration, auth",
            "Out of scope: installer.",
        ] {
            assert_eq!(
                Risk::planned(&format!("Risk: low\n{line}")),
                Risk::Low,
                "{line}"
            );
        }
        // An exclusion does not supply a missing risk or downgrade a high one.
        assert_eq!(Risk::planned("No installer changes."), Risk::High);
        assert_eq!(
            Risk::planned("Risk: high\nNo installer changes."),
            Risk::High
        );
    }

    #[test]
    fn exclusions_never_hide_in_scope_or_ambiguous_sensitive_work() {
        for line in [
            "No installer changes. Update auth.",
            "No UI changes, but update permissions.",
            "No installer changes; database migration required.",
            "Excludes: installer. Update permissions.",
            "Out of scope: installer; change auth",
            "Update installer. No auth changes.",
            "No testing required for installer changes.",
            "No installer changes except for a new service.",
            "No changes to auth, except for login.",
            "Excludes: migration, but update permissions.",
            "No installer changes?",
            "Check installer behavior.",
        ] {
            assert_eq!(
                Risk::planned(&format!("Risk: normal\n{line}")),
                Risk::High,
                "{line}"
            );
        }
    }

    #[test]
    fn unknown_or_sensitive_plans_keep_full_verification() {
        assert_eq!(Risk::planned("Risk: low\nRename widget"), Risk::Low);
        assert_eq!(Risk::planned("- Risk: normal"), Risk::Normal);
        for plan in [
            "",
            "Low risk",
            "Risk: maybe",
            "Risk: low\nDatabase migration",
            "Risk: high\nRisk: low",
        ] {
            assert_eq!(Risk::planned(plan), Risk::High);
        }
    }

    #[test]
    fn effort_stays_within_the_route_and_model_capabilities() {
        let mut p = Settings::default().providers.remove(0);
        p.efforts.insert(
            "widget".into(),
            ["low", "medium", "high", "xhigh"]
                .map(String::from)
                .to_vec(),
        );
        let run = |p: &Provider, risk: Risk, role, level: &str| {
            let mut model = Model {
                name: "widget".into(),
                effort: level.into(),
                ..Default::default()
            };
            risk.adapt(&mut model, p, role);
            assert_eq!(model.name, "widget");
            model.effort
        };
        assert_eq!(run(&p, Risk::Low, 1, "xhigh"), "low");
        assert_eq!(run(&p, Risk::Normal, 4, "high"), "medium");
        assert_eq!(run(&p, Risk::Normal, 3, "xhigh"), "high");
        assert_eq!(run(&p, Risk::Low, 3, "low"), "low");
        assert_eq!(run(&p, Risk::High, 1, "xhigh"), "xhigh");
        assert_eq!(run(&p, Risk::Low, 5, "high"), "high");
        p.efforts
            .insert("widget".into(), vec!["high".into(), "xhigh".into()]);
        assert_eq!(run(&p, Risk::Low, 1, "xhigh"), "high");
        assert_eq!(run(&p, Risk::Low, 1, "custom"), "custom");
    }

    #[test]
    fn incremental_review_includes_removed_and_changed_paths_and_prior_findings() {
        let old = Baseline {
            files: BTreeMap::from([
                ("same".into(), vec![1]),
                ("gone".into(), vec![1]),
                ("widget".into(), vec![1]),
            ]),
            findings: vec!["Earlier issue".into()],
            ..Default::default()
        };
        let new = Baseline {
            files: BTreeMap::from([
                ("same".into(), vec![1]),
                ("widget".into(), vec![2]),
                ("new".into(), vec![2]),
            ]),
            ..Default::default()
        };
        let mut flow = Flow {
            risk: Risk::Low,
            previous: Some(old),
            candidate: Some(new),
            ..Default::default()
        };
        let mut review = jobs(r#"{"operation":"Reviewer","goal":"verify"}"#, 1).unwrap();
        flow.prepare_review(&mut review);
        let context = &review[0].evidence;
        assert_eq!(context["prior_findings"][0], "Earlier issue");
        assert_eq!(
            context["changed_since_review"],
            json!(["gone", "new", "widget"])
        );
        flow.risk = Risk::High;
        flow.prepare_review(&mut review);
        assert!(review[0].evidence["changed_since_review"].is_null());
        assert!(
            review[0].evidence["scope"]
                .as_str()
                .unwrap()
                .starts_with("Full review")
        );
    }

    #[test]
    fn independent_blockers_outweigh_optional_suggestions() {
        let mut flow = Flow::default();
        let mut edits = jobs(r#"{"operation":"Coder","goal":"polish"}"#, 1).unwrap();
        flow.record_review(
            &json!({"results":[{"report":"Verdict: READY"},{"report":"Verdict: OPTIONAL"}]}),
        );
        assert!(!flow.blocked() && !flow.may_continue(&edits));
        edits[0].reason = "blocker: ".into();
        assert!(!flow.may_continue(&edits));
        edits[0].reason = "acceptance: missing empty state".into();
        assert!(flow.may_continue(&edits));
        edits[0].reason.clear();
        flow.record_review(
            &json!({"results":[{"report":"Verdict: BLOCK"},{"report":"Verdict: OPTIONAL"}]}),
        );
        assert!(flow.blocked() && flow.may_continue(&edits));
        flow.record_review(&json!({"results":[{"report":"Verdict: READY"}]}));
        flow.record_tests(&json!({"results":[{"report":"Verdict: BLOCK\nRegression failed"}]}));
        assert!(flow.blocked() && flow.may_continue(&edits));
    }
}
