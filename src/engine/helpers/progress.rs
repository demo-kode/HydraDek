//! A per-turn repetition check, independent of the number of live subtasks.
//! Bound memory while also catching cycles longer than two stages.
use super::{Job, Value};
use crate::checks::Summary;
use sha2::{Digest, Sha256};

type Stamp = [u8; 32];

#[derive(Default)]
pub(super) struct Progress {
    recent: [Option<Stamp>; 8],
    repeats: u8,
}

impl Progress {
    pub(super) fn started(&self) -> bool {
        self.recent[0].is_some()
    }

    pub(super) fn stalled(&self) -> bool {
        self.repeats >= 2
    }

    pub(super) fn record(&mut self, stamp: Stamp) {
        if self.recent.contains(&Some(stamp)) {
            self.repeats += 1;
        } else {
            self.repeats = 0;
        }
        self.recent.rotate_right(1);
        self.recent[0] = Some(stamp);
    }

    // Reuse the existing capture. Changing an agent's prose, name or report
    // path doesn't count as a change to the implementation or the checks.
    pub(super) fn checked(summary: &Summary) -> Stamp {
        Sha256::new()
            .chain_update(b"checked")
            .chain_update(&summary.fingerprint)
            .chain_update(summary.progress())
            .finalize()
            .into()
    }

    pub(super) fn goals(jobs: &[Job]) -> Sha256 {
        let mut hash = Sha256::new();
        for job in jobs {
            hash.update([job.operation as u8]);
            hash.update(job.goal.trim());
            hash.update([0]);
        }
        hash
    }

    // Research and interrupted stages may have no diff. Compare goals and
    // returned evidence instead. Don't spin on a completely occupied pool.
    pub(super) fn results(mut hash: Sha256, reports: &Value) -> Stamp {
        for batch in reports.as_array().into_iter().flatten() {
            if let Some(rows) = batch["results"].as_array() {
                if rows.is_empty() {
                    return Sha256::digest(b"no free slots").into();
                }
                for row in rows {
                    for key in ["operation", "status", "report"] {
                        hash.update(row[key].as_str().unwrap_or_default());
                        hash.update([0]);
                    }
                }
            }
        }
        hash.finalize().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_allow_unlimited_rounds_and_reset_a_stall() {
        let mut progress = Progress::default();
        let mut summary = Summary::default();
        for n in 1..=40 {
            summary.fingerprint = vec![n; 32];
            progress.record(Progress::checked(&summary));
            progress.record(Progress::checked(&summary));
            assert!(!progress.stalled());
        }
        summary.rows = "no findings".into();
        progress.record(Progress::checked(&summary));
        assert!(!progress.stalled());
        progress.record(Progress::checked(&summary));
        progress.record(Progress::checked(&summary));
        assert!(progress.stalled());
    }

    #[test]
    fn different_research_or_new_evidence_can_continue_but_empty_reservations_cannot_spin() {
        let evidence = |goal: &str, answer: &str| {
            let request = serde_json::json!({"operation":"Planner", "goal":goal});
            let jobs = super::super::jobs(&request.to_string(), 1).unwrap();
            let rows = if answer.is_empty() {
                vec![]
            } else {
                vec![serde_json::json!({"operation":"Planner","status":"Done","report":answer})]
            };
            Progress::results(
                Progress::goals(&jobs),
                &serde_json::json!([{"results":rows}]),
            )
        };
        assert_ne!(evidence("logs", "ok"), evidence("docs", "ok"));
        assert_ne!(evidence("logs", "ok"), evidence("logs", "error"));
        let mut progress = Progress::default();
        for goal in ["logs", "docs", "config"] {
            progress.record(evidence(goal, ""));
        }
        assert!(progress.stalled());
    }

    #[test]
    fn longer_cycles_stop_too() {
        let mut progress = Progress::default();
        for n in [1, 2, 3, 1, 2] {
            progress.record([n; 32]);
        }
        assert!(progress.stalled());
    }

    #[test]
    fn oscillation_stops_but_a_new_turn_starts_clean() {
        let mut progress = Progress::default();
        for n in [1, 2, 1, 2] {
            progress.record([n; 32]);
        }
        assert!(progress.stalled());
        assert!(!Progress::default().started());
    }
}
