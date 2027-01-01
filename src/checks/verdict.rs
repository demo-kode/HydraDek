//! No UI, Git, process or provider dependencies. Also compiled standalone in CI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Off,
    Empty,
    Exempt,
    Passed,
    Failed,
    Gap,
    Stale,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Empty => "No changes",
            Self::Exempt => "No required checks",
            Self::Passed => "Passed",
            Self::Failed => "Failed",
            Self::Gap => "Unverified",
            Self::Stale => "Outdated",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Finish,
    Repair,
    Block,
}
pub(crate) fn decide(
    required: bool,
    complete: bool,
    verdict: Verdict,
    attempts: u8,
    stalled: bool,
) -> Decision {
    if !required {
        return Decision::Finish;
    }
    if !complete {
        return Decision::Block;
    }
    match verdict {
        Verdict::Passed | Verdict::Empty | Verdict::Exempt => Decision::Finish,
        Verdict::Failed if attempts < 2 && !stalled => Decision::Repair,
        _ => Decision::Block,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_repair_actionable_failures_within_budget() {
        for v in [
            Verdict::Gap,
            Verdict::Off,
            Verdict::Stale,
            Verdict::Failed,
            Verdict::Exempt,
            Verdict::Empty,
            Verdict::Passed,
        ] {
            assert!(!v.label().is_empty());
            assert_eq!(decide(true, false, v, 0, false), Decision::Block);
            assert_eq!(decide(false, true, v, 0, false), Decision::Finish);
        }
        assert_eq!(
            decide(true, true, Verdict::Passed, 2, true),
            Decision::Finish
        );
        for n in 0..4 {
            assert_eq!(
                decide(true, true, Verdict::Failed, n, false),
                if n < 2 {
                    Decision::Repair
                } else {
                    Decision::Block
                }
            );
            assert_eq!(
                decide(true, true, Verdict::Failed, n, true),
                Decision::Block
            );
            for v in [Verdict::Gap, Verdict::Stale, Verdict::Off] {
                assert_eq!(decide(true, true, v, n, false), Decision::Block);
            }
        }
    }
}
