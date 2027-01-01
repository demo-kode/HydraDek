//! A passing command and an independent review are distinct facts. Persist
//! this receipt outside the worktrees, even when workspace commands are off.
use super::*;
use crate::data::{read, save};

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) enum Outcome {
    #[default]
    Missing,
    Passed,
    Blocked,
    Skipped,
}

#[derive(Serialize, Deserialize, Debug, Default)]
pub(crate) struct Receipt {
    pub run: String,
    pub input: Vec<u8>,
    pub files: Vec<u8>,
    pub tester: Outcome,
    pub reviewer: Outcome,
    pub verifier: Outcome,
    pub regression: Outcome,
    pub surface: Option<String>,
    #[serde(default)]
    pub scope: String,
    pub stale: bool,
    #[serde(default)]
    pub timings_ms: BTreeMap<String, u64>,
    #[serde(default)]
    pub finished: bool,
    pub elapsed_ms: u64,
}
impl Receipt {
    pub fn begin(dir: &Path) -> Result<Self> {
        let r = Self {
            run: uuid::Uuid::new_v4().to_string(),
            regression: Outcome::Skipped,
            verifier: Outcome::Skipped,
            ..Default::default()
        };
        r.write(dir)?;
        Ok(r)
    }
    pub fn write(&self, dir: &Path) -> Result<()> {
        save(&dir.join("independent.json"), self)
    }
    pub fn load(dir: &Path) -> Result<Option<Self>> {
        let file = dir.join("independent.json");
        if !file.try_exists()? {
            return Ok(None);
        }
        ensure!(!vcs::linked(&file), "Invalid verification receipt");
        Ok(Some(read(&file)?))
    }
    pub fn gap(&self) -> Option<String> {
        for (name, result) in [
            ("Tester", self.tester),
            ("Reviewer", self.reviewer),
            ("Verifier", self.verifier),
            ("Regression", self.regression),
        ] {
            if result == Outcome::Blocked {
                return Some(format!("{name} reported a blocker"));
            }
            if result == Outcome::Missing
                || (result == Outcome::Skipped
                    && (matches!(name, "Tester" | "Reviewer")
                        || (name == "Verifier" && self.surface.is_some())))
            {
                return Some(format!("{name} did not finish verification"));
            }
        }
        if !self.finished {
            return Some("Independent verification was interrupted".into());
        }
        if self.stale || self.input.is_empty() {
            return Some("Changes since independent verification".into());
        }
        None
    }
    pub fn warning(dir: &Path, files: &[u8]) -> Option<String> {
        match Self::load(dir) {
            Ok(None) => None,
            Err(_) => Some("Cannot read independent verification".into()),
            Ok(Some(r)) => r.gap().or_else(|| {
                (r.files != files).then(|| "Review no longer covers these files".into())
            }),
        }
    }
}
