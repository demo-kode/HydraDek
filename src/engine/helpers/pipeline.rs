use super::*;
use crate::checks::{self, Summary};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) fn surface(spec: &str, paths: &[String]) -> Option<String> {
    // Only the spec selects an explicit scenario. File names can only
    // suggest a generic local interaction, never a command or destination.
    if let Some(value) = spec
        .lines()
        .filter_map(|s| s.trim().trim_start_matches("- ").strip_prefix("Verify:"))
        .map(str::trim)
        .find(|s| !s.is_empty())
    {
        let kind = value
            .split_whitespace()
            .next()?
            .trim_end_matches(':')
            .to_ascii_lowercase();
        if kind == "none" {
            return None;
        }
        if matches!(
            kind.as_str(),
            "ui" | "api" | "cli" | "desktop" | "browser" | "app"
        ) {
            return Some(value.chars().take(300).collect());
        }
    }
    for path in paths {
        let s = path.to_lowercase();
        if s.contains("/tests/")
            || s.contains("/test/")
            || s.contains(".test.")
            || s.contains(".spec.")
        {
            continue;
        }
        if [
            ".tsx", ".jsx", ".svelte", ".vue", ".html", ".css", ".xaml", ".ui",
        ]
        .iter()
        .any(|ext| s.ends_with(ext))
            || ["/ui/", "/screens/", "/views/", "/ui.rs", "/ui.py"]
                .iter()
                .any(|tag| s.contains(tag))
        {
            return Some("UI".into());
        }
        if ["/cli/", "/cli.rs", "/cli.py", "/cmd/"]
            .iter()
            .any(|tag| s.contains(tag))
        {
            return Some("CLI".into());
        }
        if ["/api/", "/routes/", "/controllers/"]
            .iter()
            .any(|tag| s.contains(tag))
        {
            return Some("API".into());
        }
    }
    None
}

pub(super) fn job(operation: Specialty, goal: String) -> Job {
    Job {
        operation,
        goal,
        phase: Phase::Normal,
        draft: None,
        risk: Risk::Normal,
        reason: String::new(),
        audit: operation == Specialty::Reviewer,
        target: SubtaskTarget::named(operation.label()),
        wait: false,
        check: Value::Null,
        evidence: Value::Null,
    }
}

pub(super) fn decision(batch: &Value, role: Specialty) -> Outcome {
    let mut status = Outcome::Missing;
    for row in flow::results(batch).filter(|r| r["operation"] == role.label()) {
        if row["status"] != "Done" {
            return Outcome::Missing;
        }
        match flow::verdict(row["report"].as_str().unwrap_or_default()) {
            flow::Verdict::Block => return Outcome::Blocked,
            flow::Verdict::Ready => status = Outcome::Passed,
            flow::Verdict::Optional if role == Specialty::Reviewer => status = Outcome::Passed,
            _ => return Outcome::Missing,
        }
    }
    status
}

type ParallelResult = (Value, bool, Option<(Summary, String)>);
impl Run {
    pub(in crate::engine) fn candidate(&self) -> Result<(Vec<u8>, Vec<u8>)> {
        checks::release_stamp(&self.dir, &self.root, &self.settings.checks)
    }
    pub(super) fn recheck(
        &mut self,
        catalog: &Path,
        steering: &mut Vec<Message>,
        mut prior: Receipt,
    ) -> Result<()> {
        let limit = self.helper_limit();
        ensure!(
            limit > 0,
            "Independent recheck needed. Enable delegation before release."
        );
        self.say(
            "system",
            "Rechecking tests, behavior and independent review on the current candidate.",
        );
        let (input, files) = self.candidate()?;
        let (_, changes) = checks::snapshot(&self.dir, self.settings.checks.policy(&self.root))?;
        let paths = changes
            .iter()
            .map(|f| format!("{}/{}", f.repo, f.path))
            .collect::<Vec<_>>();
        let spec = std::fs::read_to_string(crate::workflow::spec(&self.dir.join("work"))?)
            .unwrap_or_default();
        prior.surface = pipeline::surface(&spec, &paths).or(prior.surface);
        // Mark in progress before the first command. A stopped, interrupted or
        // failed recheck must never leave the previous green receipt in place.
        let started = Instant::now();
        prior.input = input.clone();
        prior.files = files;
        prior.run = uuid::Uuid::new_v4().to_string();
        prior.finished = false;
        prior.stale = false;
        prior.regression = Outcome::Skipped;
        prior.tester = Outcome::Missing;
        prior.reviewer = Outcome::Missing;
        prior.verifier = if prior.surface.is_some() {
            Outcome::Missing
        } else {
            Outcome::Skipped
        };
        prior.scope = format!("Independent recheck · {} affected paths", paths.len());
        prior.elapsed_ms = 0;
        prior.timings_ms.clear();
        prior.write(&self.dir)?;
        let (mut checked, report) = self
            .stage_checks(steering, true)?
            .context("Static recheck interrupted")?;
        self.say("system", &report);
        let mut evidence = json!({"static_checks":report});
        prior
            .timings_ms
            .insert("static".into(), started.elapsed().as_millis() as u64);
        for role in [Specialty::Tester, Specialty::Verifier, Specialty::Reviewer] {
            if role == Specialty::Verifier && prior.surface.is_none() {
                continue;
            }
            let mut check = job(
                role,
                format!(
                    "Recheck changed files and affected behavior against spec.md. Role {}. Return Verdict: READY or Verdict: BLOCK and evidence.",
                    role.label()
                ),
            );
            check.phase = Phase::Recheck;
            check.risk = Risk::High;
            check.evidence = json!({"previous_stage":evidence,"surface":prior.surface});
            let stage_start = Instant::now();
            let (batch, ok) = self.delegate(catalog, vec![check], limit, steering)?;
            if !steering.is_empty() {
                anyhow::bail!("Recheck interrupted by new instructions")
            }
            let status = decision(&batch, role);
            match role {
                Specialty::Tester => prior.tester = status,
                Specialty::Reviewer => prior.reviewer = status,
                Specialty::Verifier => prior.verifier = status,
                _ => unreachable!(),
            }
            prior.timings_ms.insert(
                role.label().to_lowercase(),
                stage_start.elapsed().as_millis() as u64,
            );
            prior.elapsed_ms = started.elapsed().as_millis() as u64;
            prior.write(&self.dir)?;
            if !ok || status != Outcome::Passed {
                prior.stale = true;
                prior.write(&self.dir)?;
                anyhow::bail!(
                    "{} recheck incomplete. Resolve before release.",
                    role.label()
                )
            }
            ensure!(
                self.candidate()?.0 == input,
                "Changes during independent recheck. Retry on a stable candidate."
            );
            evidence = json!({"checks":evidence,"latest":batch});
        }
        if self.settings.checks.policy(&self.root).required() {
            let (summary, report) = self
                .final_checks(steering, checked)?
                .context("Required checks interrupted")?;
            self.say("system", &report);
            ensure!(
                matches!(
                    summary.verdict(),
                    checks::verdict::Verdict::Passed | checks::verdict::Verdict::Exempt
                ),
                "Required checks did not pass"
            );
            checked = summary;
            ensure!(
                self.candidate()?.0 == prior.input,
                "Candidate changed during required checks."
            );
        }
        checked.release = Some(checks::ReleaseCheck {
            tester: self
                .verification
                .as_ref()
                .and_then(|s| s.release.as_ref())
                .map(|r| r.tester.clone())
                .unwrap_or_default(),
            passed: if self.settings.checks.policy(&self.root).required() {
                prior.input.clone()
            } else {
                vec![]
            },
        });
        checked.serial = checks::serial();
        prior.finished = true;
        prior.elapsed_ms = started.elapsed().as_millis() as u64;
        prior.write(&self.dir)?;
        self.verification = Some(Box::new(checked.clone()));
        self.emit(Update::Checked(Box::new(checked)));
        Ok(())
    }

    // One owner of worker approvals and steering. Only deterministic checks
    // use a separate thread. A changed fingerprint discards speculative work.
    pub(super) fn parallel_checks(
        &mut self,
        catalog: &Path,
        stage: Vec<Job>,
        limit: usize,
        steering: &mut Vec<Message>,
        defer: bool,
    ) -> Result<ParallelResult> {
        let (dir, root, cfg) = (
            self.dir.clone(),
            self.root.clone(),
            self.settings.checks.clone(),
        );
        let stop = AtomicBool::new(false);
        thread::scope(|s| {
            let scan = s
                .spawn(|| checks::stage(&dir, &root, &cfg, defer, || stop.load(Ordering::Relaxed)));
            let result = self.delegate(catalog, stage, limit, steering);
            if !matches!(result, Ok((_, true))) {
                stop.store(true, Ordering::Relaxed);
            }
            let (batch, complete) = result?;
            while !scan.is_finished() {
                match self.input.recv_timeout(Duration::from_millis(50)) {
                    Ok(Control::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                        stop.store(true, Ordering::Relaxed);
                        return Err(anyhow::anyhow!(Stopped("Stopped")));
                    }
                    Ok(Control::Steer(note)) => {
                        steering.push(note);
                        stop.store(true, Ordering::Relaxed);
                    }
                    _ => {}
                }
            }
            let checks = scan
                .join()
                .map_err(|_| anyhow::anyhow!("Static checker stopped unexpectedly"))?;
            Ok((batch, complete && steering.is_empty(), checks))
        })
    }

    pub(super) fn validate_reply(
        &mut self,
        result: String,
        job: &Job,
        m: &Model,
        p: &Provider,
        catalog: &Path,
    ) -> Result<String> {
        if !(job.audit
            || job.operation == Specialty::Verifier
            || (job.operation == Specialty::Tester
                && matches!(
                    job.phase,
                    Phase::Focus | Phase::Full | Phase::Final | Phase::Recheck
                )))
        {
            return Ok(result);
        }
        let mut answer = result;
        for attempt in 0..2 {
            ensure!(
                !answer.trim_start().starts_with(PREFIX),
                "Helpers cannot delegate"
            );
            let brief = crate::reports::summary(&answer).unwrap_or(&answer);
            // A block anywhere wins, including in the linked full report.
            let blocked = flow::verdict(&answer) == flow::Verdict::Block;
            let lines = brief
                .lines()
                .filter(|l| l.trim().to_ascii_lowercase().starts_with("verdict:"))
                .count();
            let verdict = flow::verdict(brief);
            let assessed = !job.audit
                || brief
                    .to_ascii_lowercase()
                    .split_once("blast radius")
                    .is_some_and(|(_, s)| s.chars().any(char::is_alphanumeric));
            if blocked {
                if verdict == flow::Verdict::Block {
                    return Ok(answer);
                }
                if let Some((_, body)) = answer.trim_start().split_once('\n')
                    && crate::reports::summary(&answer).is_some()
                {
                    return Ok(format!("## Summary\nVerdict: BLOCK\n{body}"));
                }
                return Ok(format!("Verdict: BLOCK\n{answer}"));
            }
            let observed = job.operation != Specialty::Verifier
                || brief.lines().any(|s| {
                    let s = s.trim().to_lowercase();
                    (s.starts_with("observed ") || s.starts_with("observed:")) && s.len() > 12
                });
            if assessed
                && observed
                && lines == 1
                && (verdict == flow::Verdict::Ready
                    || (job.audit && verdict == flow::Verdict::Optional))
            {
                return Ok(answer);
            }
            if attempt == 0 {
                let ask = if job.audit {
                    "Complete the same read-only review. Restate only the findings, a standalone Verdict: BLOCK, Verdict: READY or Verdict: OPTIONAL line and Blast radius with actual vs planned impact in the summary. No edits, tools, delegation or approvals."
                } else if job.operation == Specialty::Verifier {
                    "Without using tools or repeating work, report the actual interaction on an Observed: line and Verdict: READY in the summary. If you did not exercise the behavior, return Verdict: BLOCK."
                } else {
                    "Restate the outcome of this same check only. No tools, repeats or edits. Include the observed evidence and a standalone Verdict: READY or Verdict: BLOCK line in the summary. If unavailable or incomplete, return Verdict: BLOCK."
                };
                answer = self.turn(m, p, catalog, ask, &[])?;
            }
        }
        anyhow::bail!(
            "{} incomplete. Missing an unambiguous verdict or blast radius.",
            job.operation.label()
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_observable_changes_need_an_exercise() {
        assert_eq!(surface("", &["src/page.tsx".into()]).as_deref(), Some("UI"));
        assert_eq!(
            surface("Verify: CLI run help", &[]).as_deref(),
            Some("CLI run help")
        );
        assert!(surface("Verify: none", &["src/page.tsx".into()]).is_none());
        assert!(surface("", &["src/util.rs".into(), "src/card.test.tsx".into()]).is_none());
    }
}
