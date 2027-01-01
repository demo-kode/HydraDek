use super::{Push, git, guard};
use anyhow::{Context, Result, ensure};
use std::path::Path;

/// A staged request is scoped to the exact index tree. No implicit add,
/// squash, reset, or working-directory checkout is part of agent approval.
#[derive(Debug, PartialEq)]
struct Staged {
    tree: String,
    files: usize,
    subject: String,
}

#[derive(Debug, PartialEq)]
pub(crate) struct AgentPush {
    target: Push,
    staged: Option<Staged>,
    commits: usize,
}

impl AgentPush {
    pub(crate) fn prepare(dir: &Path, name: &str, title: Option<&str>) -> Result<Self> {
        let target = Push::inspect(dir, name)?;
        let repo = &target.repo;
        let path = &repo.path;
        super::check_operation(path)?;
        git(
            path,
            &["merge-base", "--is-ancestor", &repo.base, &target.head],
        )
        .context("Task branch no longer descends from its base")?;
        let commits = git(
            path,
            &[
                "rev-list",
                "--count",
                &format!("{}..{}", repo.base, target.head),
                "--",
            ],
        )?
        .parse()?;
        let tree =
            git(path, &["write-tree"]).context("Resolve staged conflicts before publishing")?;
        let old = git(path, &["rev-parse", &format!("{}^{{tree}}", target.head)])?;
        let staged = if tree == old {
            target.require_clean()?;
            None
        } else {
            let paths = super::bytes(
                path,
                &[
                    "diff-tree",
                    "--no-commit-id",
                    "-r",
                    "--name-only",
                    "-z",
                    "--no-renames",
                    &old,
                    &tree,
                    "--",
                ],
            )?;
            let files = paths.iter().filter(|&&b| b == 0).count();
            ensure!(files > 0, "No staged files to commit");
            let subject = title
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Update {}", repo.name));
            ensure!(
                subject.len() <= 512 && !subject.chars().any(char::is_control),
                "Invalid commit title"
            );
            Some(Staged {
                tree,
                files,
                subject,
            })
        };
        Ok(Self {
            target,
            staged,
            commits,
        })
    }

    pub(crate) fn covered(&self, summary: &crate::checks::Summary) -> Result<bool> {
        let repo = &self.target.repo;
        let tree = if let Some(index) = &self.staged {
            index.tree.clone()
        } else {
            git(
                &repo.path,
                &["rev-parse", &format!("{}^{{tree}}", self.target.head)],
            )?
        };
        Ok(summary.covers(&repo.name, &tree))
    }
    pub(crate) fn prompt(&self) -> String {
        let t = &self.target;
        let mut prompt = if let Some(staged) = &self.staged {
            let plural = if staged.files == 1 { "" } else { "s" };
            format!(
                "Commit {} staged file{plural} and push?\n\nTitle    {}\nStaged   {}\nUnstaged and untracked changes stay local.",
                staged.files,
                staged.subject,
                &staged.tree[..10]
            )
        } else {
            format!("Push commit {}?", &t.head[..10])
        };
        if self.staged.is_some() && self.commits > 0 {
            let plural = if self.commits == 1 { "" } else { "s" };
            prompt.push_str(&format!(
                "\nIncludes {} existing task commit{plural} through {}.",
                self.commits,
                &t.head[..10]
            ));
        }
        prompt.push_str(&format!(
            "\n\nRepo     {}\nBranch   {}\nPush to  {}",
            t.repo.name, t.repo.branch, t.remote
        ));
        prompt
    }

    /// Called only after an explicit Yes. Do not hold the task lock while
    /// waiting for input, and never reuse approval after a changed proposal.
    pub(crate) fn send(&self, dir: &Path) -> Result<String> {
        let _lock = guard(dir)?;
        let Some(staged) = &self.staged else {
            return self.target.send(dir);
        };
        let repo = &self.target.repo;
        let current = Self::prepare(dir, &repo.name, Some(&staged.subject))?;
        ensure!(
            &current == self,
            "The staged files, branch, commit or destination changed. Request approval again."
        );
        // Commit the approved tree rather than reading a possibly newer index.
        // Moving the branch with the expected old tip leaves other edits alone.
        let head = git(
            &repo.path,
            &[
                "commit-tree",
                &staged.tree,
                "-p",
                &self.target.head,
                "-m",
                &staged.subject,
            ],
        )?;
        let branch = format!("refs/heads/{}", repo.branch);
        git(
            &repo.path,
            &[
                "update-ref",
                "-m",
                "HydraDek approved staged commit",
                &branch,
                &head,
                &self.target.head,
            ],
        )?;
        let committed = Push {
            head,
            ..self.target.clone()
        };
        let push = || -> Result<String> {
            ensure!(
                Push::inspect(dir, &repo.name)? == committed,
                "Branch, commit or destination changed. Request approval again."
            );
            committed.publish()
        };
        let result = push().with_context(|| {
            format!(
                "Committed {} locally. Push did not complete.",
                &committed.head[..10]
            )
        })?;
        Ok(format!(
            "Committed {} locally. {result}",
            &committed.head[..10]
        ))
    }
}
