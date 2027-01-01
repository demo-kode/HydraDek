//! The same files drive the running harness and the portable skill.
use crate::vcs;
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const SKILL: &str = include_str!("../skills/hydradek-workflow/SKILL.md");
pub(crate) const SHARED: &str = include_str!("../skills/hydradek-workflow/references/shared.md");
pub(crate) const ROLES: &str = include_str!("../skills/hydradek-workflow/references/roles.md");
pub(crate) const SPEC: &str = "spec.md";
pub(crate) const TEMPLATE: &str = "# Goal\n\n## Acceptance criteria\n\n## Planned blast radius\n\n## Implementation and checks\n\n";

pub(crate) fn lead() -> &'static str {
    // Skip discovery metadata when injecting the embedded skill.
    SKILL.split_once("## Plan").expect("lead skill").1.trim()
}

// Keep the exported reference complete but inject just the active role.
pub(crate) fn role(specialty: crate::data::Specialty) -> String {
    ROLES
        .lines()
        .filter(|line| {
            let Some(rule) = line.strip_prefix("- ") else {
                return true;
            };
            rule.trim_start_matches('`').starts_with(specialty.label())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn export(parent: &Path) -> Result<PathBuf> {
    let path = parent.join("hydradek-workflow");
    fs::create_dir_all(parent)?;
    fs::create_dir(&path)
        .with_context(|| format!("Choose an empty destination for {}", path.display()))?;
    fs::create_dir(path.join("references"))?;
    fs::create_dir(path.join("agents"))?;
    for (file, text) in [
        ("LICENSE", include_str!("../LICENSE")),
        ("SKILL.md", SKILL),
        ("references/shared.md", SHARED),
        ("references/roles.md", ROLES),
        (
            "agents/openai.yaml",
            include_str!("../skills/hydradek-workflow/agents/openai.yaml"),
        ),
    ] {
        fs::File::create_new(path.join(file))?.write_all(text.as_bytes())?;
    }
    Ok(path)
}

// Carry older plans forward once. Leave the original intact and never overwrite
// a spec that another agent created while copying.
pub(crate) fn spec(work: &Path) -> Result<PathBuf> {
    let path = work.join(SPEC);
    if !path.try_exists()? {
        let legacy = work.join("PLAN.md");
        if legacy.try_exists()? {
            ensure!(
                !vcs::linked(&legacy) && legacy.is_file(),
                "Invalid legacy plan"
            );
            let mut temp = tempfile::NamedTempFile::new_in(work)?;
            std::io::copy(&mut fs::File::open(legacy)?, &mut temp)?;
            if let Err(e) = temp.persist_noclobber(&path)
                && e.error.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(e.into());
            }
        }
    }
    ensure!(
        !path.is_symlink() && (!path.try_exists()? || (path.is_file() && !vcs::linked(&path))),
        "Invalid or linked spec.md"
    );
    Ok(path)
}

pub(crate) fn planned(work: &Path) -> Result<bool> {
    let file = spec(work)?;
    if !file.exists() {
        return Ok(false);
    }
    let text = fs::read_to_string(file)?;
    let mut section = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('#') {
            section = line
                .trim_start_matches('#')
                .trim()
                .trim_end_matches(':')
                .eq_ignore_ascii_case("planned blast radius");
        } else if section && !line.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_plan_survives_and_empty_estimate_is_not_a_plan() -> Result<()> {
        let root = tempfile::tempdir()?;
        let work = root.path();
        assert!(!planned(work)?);
        fs::write(work.join("PLAN.md"), "Preserve me")?;
        let path = spec(work)?;
        assert_eq!(fs::read_to_string(&path)?, "Preserve me");
        fs::write(&path, TEMPLATE)?;
        assert!(!planned(work)?);
        fs::write(
            &path,
            "# Login\n## Planned blast radius\nAuth service only. Low risk.",
        )?;
        assert!(planned(work)?);
        assert_eq!(fs::read_to_string(work.join("PLAN.md"))?, "Preserve me");
        Ok(())
    }

    #[test]
    fn each_role_shares_guardrails_without_other_assignments() {
        use crate::data::Specialty::*;
        for active in [Coder, Tester, Reviewer, Planner, Watcher, Verifier] {
            let text = role(active);
            assert!(text.contains("Never delegate or push"));
            assert_eq!(text.lines().filter(|l| l.starts_with("- ")).count(), 1);
            assert!(text.len() < ROLES.len());
        }
    }
    #[test]
    fn exported_workflow_matches_runtime_and_wont_replace_user_edits() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = export(tmp.path())?;
        assert!(fs::read_to_string(path.join("SKILL.md"))?.contains(lead()));
        assert_eq!(
            fs::read_to_string(path.join("LICENSE"))?,
            include_str!("../LICENSE")
        );
        assert!(SKILL.contains("license: GPL-3.0-only") && SKILL.contains("© 2026 demo-kode"));
        assert_eq!(
            fs::read_to_string(path.join("references/shared.md"))?,
            SHARED
        );
        assert_eq!(fs::read_to_string(path.join("references/roles.md"))?, ROLES);
        fs::write(path.join("SKILL.md"), "custom")?;
        assert!(export(tmp.path()).is_err());
        assert_eq!(fs::read_to_string(path.join("SKILL.md"))?, "custom");
        Ok(())
    }
}
