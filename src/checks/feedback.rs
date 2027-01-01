//! Cheap, best-effort feedback. The final candidate is checked independently.
use super::*;
use crate::data::Specialty;

fn hint(path: &str, text: &str, policy: &Policy, lint: bool) -> Option<String> {
    if Policy::matches(&policy.protected_paths, path) {
        return Some("Protected output. Edit its source or use the approved generator.".into());
    }
    if lint && let Some(line) = text.lines().position(|l| builtin::marker(l.trim_start())) {
        return Some(format!(
            "Conflict marker at line {}. Resolve both sides and remove the markers.",
            line + 1
        ));
    }
    None
}
#[derive(Default)]
pub(crate) struct Edits(BTreeMap<PathBuf, ([u8; 32], usize)>);
impl Edits {
    pub(crate) fn observe(
        &mut self,
        dir: &Path,
        path: &str,
        policy: &Policy,
        lint: bool,
    ) -> Option<String> {
        if !policy.active() || Policy::matches(policy.secrets(), path) {
            return None;
        }
        let work = dir.join("work");
        let rel = Path::new(path)
            .strip_prefix(&work)
            .unwrap_or(Path::new(path))
            .to_str()?;
        let file = vcs::safe_child(&work, rel).ok()?;
        let repos = vcs::manifest(dir).ok()?;
        if !repos.iter().any(|r| file.starts_with(&r.path))
            || !file.is_file()
            || file.metadata().ok()?.len() > 1 << 20
        {
            return None;
        }
        let bytes = std::fs::read(&file).ok()?;
        let hash: [u8; 32] = Sha256::digest(&bytes).into();
        let (old, count) = self.0.entry(file).or_default();
        if *old == hash {
            return None;
        }
        *old = hash;
        *count += 1;
        let mut help = hint(
            rel,
            std::str::from_utf8(&bytes).unwrap_or_default(),
            policy,
            lint,
        )
        .unwrap_or_default();
        if *count == 6 {
            help.push_str(
                " Six edits this turn. Summarize what failed and try a different approach.",
            )
        }
        (!help.is_empty()).then(|| {
            format!(
                "{}   {help}",
                serde_json::json!(rel.chars().take(180).collect::<String>())
            )
        })
    }
}
type Paths = BTreeMap<String, (Vec<u8>, std::sync::Arc<str>)>;
pub(crate) struct Boundary(Paths, BTreeMap<String, String>);
impl Boundary {
    pub(crate) fn read(dir: &Path, policy: &Policy) -> Option<Self> {
        if !policy.active() {
            return None;
        }
        Self::capture(dir, policy)
    }
    pub(crate) fn capture(dir: &Path, policy: &Policy) -> Option<Self> {
        let (repos, changes) = snapshot(dir, policy).ok()?;
        let mut rows = Paths::new();
        for f in changes {
            if f.status == "R" {
                let old = if f.old_path.split_once('/').is_some_and(|(n, _)| {
                    n != f.repo && dir.join("work").join(n).join(".git").is_file()
                }) {
                    f.old_path.clone()
                } else {
                    format!("{}/{}", f.repo, f.old_path)
                };
                rows.insert(old, (f.key(), "".into()));
            }
            rows.insert(format!("{}/{}", f.repo, f.path), (f.key(), f.new.text));
        }
        Some(Self(
            rows,
            repos
                .into_iter()
                .map(|repo| (repo.name, repo.base))
                .collect(),
        ))
    }
    pub(crate) fn bases(&self) -> &BTreeMap<String, String> {
        &self.1
    }
    pub(crate) fn keys(&self) -> BTreeMap<String, Vec<u8>> {
        self.0
            .iter()
            .map(|(path, (key, _))| (path.clone(), key.clone()))
            .collect()
    }
    #[cfg(test)]
    pub(crate) fn compare(
        &self,
        after: &Self,
        role: Specialty,
        policy: &Policy,
        lint: bool,
    ) -> Vec<String> {
        self.compare_stage(after, role, policy, lint, false)
    }
    pub(crate) fn compare_stage(
        &self,
        after: &Self,
        role: Specialty,
        policy: &Policy,
        lint: bool,
        parallel_tests: bool,
    ) -> Vec<String> {
        let mut notes = Vec::new();
        for name in self.0.keys().chain(after.0.keys()).collect::<BTreeSet<_>>() {
            let curr = after.0.get(name);
            if self.0.get(name).map(|p| &p.0) == curr.map(|p| &p.0) {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            let test = lower.contains("/tests/")
                || lower.contains("/test/")
                || lower.contains("/fixtures/")
                || lower.ends_with("/tests.rs")
                || lower.contains(".test.")
                || lower.contains("/test_")
                || lower.ends_with("_test.go");
            let code = matches!(
                lower.rsplit('.').next(),
                Some(
                    "rs" | "py" | "js" | "ts" | "go" | "c" | "cpp" | "cs" | "java" | "tsx" | "jsx"
                )
            );
            let note = match role {
                Specialty::Reviewer | Specialty::Planner => Some(
                    "Read-only stage changed files. Confirm ownership and review the new diff.",
                ),
                Specialty::Coder if test && !parallel_tests => Some(
                    "Test change during implementation. Ask Tester to validate it independently.",
                ),
                Specialty::Tester if !test && code && !lower.ends_with(".rs") => {
                    Some("Production change during testing. Ask Coder to verify ownership.")
                }
                Specialty::Tester if !test && lower.ends_with(".rs") => {
                    Some("Rust source changed during testing. Verify only inline tests changed.")
                }
                _ => None,
            };
            let early = curr.and_then(|(_, text)| hint(name, text, policy, lint));
            if let Some(detail) = early.as_deref().or(note) {
                notes.push(format!(
                    "{}   {detail}",
                    serde_json::json!(name.chars().take(180).collect::<String>())
                ));
            }
            if notes.len() >= 6 {
                break;
            }
        }
        notes
    }
}
