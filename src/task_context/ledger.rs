//! Acceptance history belongs to the board. Markdown declares scope only.
use super::*;
use crate::checks::{Summary, verdict::Verdict};
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Ledger {
    revisions: Vec<Revision>,
    last: String,
    baseline: Option<Vec<u8>>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Revision {
    spec: Vec<u8>,
    items: Vec<Item>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Item {
    id: String,
    text: String,
    automatic: bool,
    // Keep the original reference when an edit makes it outdated.
    evidence: Option<String>,
    current: bool,
}
impl Ledger {
    pub(crate) fn refresh(&mut self, dir: &Path, policy: &crate::checks::Policy) {
        self.read(&dir.join("work"));
        let stamp = crate::checks::stamp(dir, policy).ok();
        if stamp.is_none() || self.baseline.is_some() && self.baseline != stamp {
            self.invalidate()
        }
        self.baseline = stamp;
    }
    pub(crate) fn read(&mut self, work: &Path) {
        let text = crate::workflow::spec(work)
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        self.sync(&text);
    }
    fn sync(&mut self, text: &str) {
        let spec = Sha256::digest(text.as_bytes()).to_vec();
        if self.revisions.last().is_some_and(|r| r.spec == spec) {
            return;
        }
        let mut active = false;
        let mut items = vec![];
        for line in text.lines().map(str::trim) {
            if line.starts_with('#') {
                active = line
                    .trim_start_matches('#')
                    .trim()
                    .eq_ignore_ascii_case("Acceptance criteria");
                continue;
            }
            if !active {
                continue;
            }
            let Some((id, body)) = line.strip_prefix("- [").and_then(|l| l.split_once("] ")) else {
                continue;
            };
            if id.is_empty()
                || id.len() > 40
                || !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                || body.is_empty()
            {
                continue;
            }
            if items.iter().any(|i: &Item| i.id == id) {
                continue;
            }
            items.push(Item {
                id: id.into(),
                text: compact(body, 180),
                automatic: body.ends_with(" @tests"),
                evidence: None,
                current: false,
            });
        }
        self.revisions.push(Revision { spec, items });
        self.last = "Scope revised. Review the current criteria.".into();
    }
    pub(crate) fn invalidate(&mut self) {
        if let Some(r) = self.revisions.last_mut() {
            for item in &mut r.items {
                item.current = false
            }
        }
        self.last = "Evidence outdated. Recheck the worktree.".into();
    }
    pub(crate) fn recorded(&mut self, summary: &Summary) {
        let Some(r) = self.revisions.last_mut() else {
            return;
        };
        let verdict = summary.verdict();
        let unchanged = self.baseline.is_some() && self.baseline == summary.input_stamp();
        self.baseline = summary.input_stamp();
        let link = summary.report();
        self.last = format!("Last check {} {}", verdict.label(), link);
        if verdict != Verdict::Passed || !summary.matches_spec(&r.spec) {
            for i in &mut r.items {
                if i.automatic {
                    i.current = false;
                }
            }
            return;
        }
        if unchanged && r.items.iter().any(|item| item.automatic && item.current) {
            return;
        }
        if let Some(item) = r.items.iter_mut().find(|i| !i.current)
            && item.automatic
        {
            item.evidence = Some(link.to_string());
            item.current = true;
        }
    }
    pub(crate) fn confirm(&mut self, id: &str) -> Result<()> {
        let item = self
            .revisions
            .last_mut()
            .and_then(|r| r.items.iter_mut().find(|i| !i.current));
        ensure!(
            item.as_ref().is_some_and(|i| i.id == id),
            "Enter the next unresolved acceptance ID exactly"
        );
        let item = item.unwrap();
        item.current = true;
        item.evidence = Some("User assessment".into());
        self.last = format!("User confirmed {}", item.id);
        Ok(())
    }
    pub(crate) fn handoff(&self) -> Option<String> {
        let r = self.revisions.last()?;
        let next = r.items.iter().find(|item| !item.current);
        let next = match next {
            Some(i) => format!("{} {}", i.id, compact(&i.text, 105)),
            None if r.items.is_empty() && self.revisions.len() == 1 => return None,
            None if r.items.is_empty() => "No active items. Check revised scope.".into(),
            None => "All listed items covered. Review the spec before finishing.".into(),
        };
        Some(format!(
            "Spec r{} · {} · {}",
            self.revisions.len(),
            next,
            compact(&self.last, 136)
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_assessments_survive_reopen_and_deleted_scope_is_preserved() {
        let mut l = Ledger::default();
        l.sync("## Acceptance criteria\n- [login] Log in\n- [logout] Log out @tests");
        assert!(l.confirm("logout").is_err());
        l.confirm("login").unwrap();
        let mut restored: Ledger =
            serde_json::from_slice(&serde_json::to_vec(&l).unwrap()).unwrap();
        assert!(restored.handoff().unwrap().contains("logout"));
        restored.invalidate();
        assert!(restored.handoff().unwrap().contains("login"));
        restored.sync("## Acceptance criteria\n");
        assert_eq!(restored.revisions[0].items.len(), 2);
        assert!(restored.handoff().unwrap().contains("revised scope"));
    }
}
