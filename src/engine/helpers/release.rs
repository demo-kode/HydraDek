//! Full regression for previously focused work. The board stores only the
//! Tester name and a digest of inputs that actually passed.
use super::*;
use crate::checks::{self, verdict::Verdict};

// Unwind the release path (including a push inside a provider turn) without
// replaying its command. The outer Leader loop consumes these messages once.
#[derive(Debug)]
pub(super) struct Steered(pub(super) Vec<Message>);

impl std::fmt::Display for Steered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Release on hold for new instructions")
    }
}

impl Run {
    pub(super) fn confirm_local_deploy(&mut self, catalog: &Path, task: &str) -> Result<bool> {
        self.requested_regression(catalog)?;
        if !self.approve(format!(
            "{task}\nFull regression passed. Install this build locally and restart the app?\nNo push or publication."
        ))? {
            self.say("system", "Deployment cancelled. No installation started.");
            return Ok(false);
        }
        let (current, _) = checks::release_stamp(&self.dir, &self.root, &self.settings.checks)?;
        ensure!(
            self.verification
                .as_ref()
                .and_then(|s| s.release.as_ref())
                .is_some_and(|release| release.passed == current),
            "The candidate changed while waiting for approval. Deployment cancelled. Run regression again."
        );
        self.say(
            "system",
            "Local installation approved. Resuming the Leader.",
        );
        Ok(true)
    }

    // A resumed Leader can remember the protocol after the deferred record
    // has been replaced by a new scan. An explicit request still needs proof.
    pub(super) fn requested_regression(&mut self, catalog: &Path) -> Result<()> {
        self.say("system", "Checking the current build before deployment.");
        self.verification
            .get_or_insert_default()
            .release
            .get_or_insert_default();
        self.release_check(catalog).map_err(|e| {
            if e.is::<Stopped>() {
                e
            } else {
                e.context(PublicationBlocked)
            }
        })
    }

    pub(in crate::engine) fn has_release_check(&self) -> bool {
        self.verification
            .as_ref()
            .is_some_and(|s| s.release.is_some())
    }

    pub(in crate::engine) fn release_check(&mut self, catalog: &Path) -> Result<()> {
        let mut steering = vec![];
        let result = self.verify_release(catalog, &mut steering);
        // Include messages sent during the final worktree scan or a cache hit.
        self.collect_directions(&mut steering)?;
        if !steering.is_empty() && !result.as_ref().is_err_and(|e| e.is::<Stopped>()) {
            bail!(Steered(steering));
        }
        result
    }

    fn verify_release(&mut self, catalog: &Path, steering: &mut Vec<Message>) -> Result<()> {
        if let Some(r) = Receipt::load(&self.dir)? {
            if let Some(reason) = r.gap() {
                anyhow::bail!(
                    "Independent verification incomplete. {reason}. Resolve and recheck before release."
                )
            }
            if self.candidate()?.0 != r.input {
                self.recheck(catalog, steering, r)?;
            }
            // A later scan may replace the summary, but never waives regression.
            self.verification
                .get_or_insert_default()
                .release
                .get_or_insert_default();
        }
        let Some(original) = self.verification.as_deref() else {
            return Ok(());
        };
        let Some(release) = original.release.clone() else {
            return Ok(());
        };
        let (input, files) = checks::release_stamp(&self.dir, &self.root, &self.settings.checks)?;
        if let Some(current) = Receipt::load(&self.dir)? {
            ensure!(
                current.input == input && current.gap().is_none(),
                "Independent checks changed while preparing release. Retry verification."
            );
        }
        ensure!(!files.is_empty(), "No changes to verify. Refresh PrePR.");
        if release.passed == input {
            self.say(
                "system",
                "Full regression already passed on this candidate.",
            );
            let mut current = original.clone();
            current.serial = checks::serial();
            self.emit(Update::Checked(Box::new(current)));
            return Ok(());
        }
        let mut summary = original.clone();
        if (summary.fingerprint != files || !summary.configured(&self.settings.checks, &self.root))
            && !self.settings.checks.policy(&self.root).active()
        {
            // Refresh the static report too, so an old scan cannot be relabelled.
            let (fresh, report) = self
                .run_checks(steering)?
                .context("Static checks interrupted.")?;
            self.say("system", &report);
            summary = fresh;
        }
        self.say("system", "Running full regression before release.");
        let passed = if self.settings.checks.policy(&self.root).active() {
            let checked = if summary.current(&self.dir, &self.root, &self.settings.checks)
                && summary.verdict() == Verdict::Gap
            {
                self.final_checks(steering, summary)?
            } else {
                self.run_checks(steering)?
            };
            let (result, text) =
                checked.context("Regression interrupted. Retry before release.")?;
            self.say("system", &text);
            summary = result;
            matches!(summary.verdict(), Verdict::Passed | Verdict::Exempt)
        } else {
            let limit = self.helper_limit();
            ensure!(
                limit > 0,
                "Independent Tester unavailable. Enable the harness before release."
            );
            let job = Flow::release_job(&release.tester);
            let (batch, complete) = self.delegate(catalog, vec![job], limit, steering)?;
            let outcome = flow::results(&batch)
                .next()
                .and_then(|r| r["report"].as_str())
                .unwrap_or_default();
            complete && flow::passed(outcome)
        };
        let same = checks::release_stamp(&self.dir, &self.root, &self.settings.checks)
            .is_ok_and(|(now, _)| now == input);
        let ok = passed && same && steering.is_empty();
        if !same {
            summary.invalidate();
        }
        summary.release = Some(checks::ReleaseCheck {
            tester: release.tester,
            passed: if ok { input } else { vec![] },
        });
        summary.serial = checks::serial();
        self.verification = Some(Box::new(summary.clone()));
        self.emit(Update::Checked(Box::new(summary)));
        ensure!(
            same,
            "Candidate changed during regression. Refresh PrePR and rerun."
        );
        ensure!(
            ok,
            "Full regression did not pass. Check the Tester report and verification results."
        );
        self.say(
            "system",
            "Full regression passed for the current candidate.",
        );
        Ok(())
    }
}
