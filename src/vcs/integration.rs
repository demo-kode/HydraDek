//! Private Git branches for worker assignments. Worktree changes are applied
//! with git apply, leaving the task HEAD and its real index alone for PrePR.
use super::*;

pub(super) fn tree(r: &Repo) -> Result<String> {
    ensure!(
        !linked(&r.path) && !linked(r.path.parent().context("Missing worktree")?),
        "Missing or linked worktree"
    );
    let info = git(
        &r.path,
        &[
            "rev-parse",
            "--show-toplevel",
            "--abbrev-ref",
            "HEAD",
            "--absolute-git-dir",
        ],
    )?;
    let mut fields = info.lines();
    ensure!(
        fs::canonicalize(fields.next().context("Missing Git root")?)? == fs::canonicalize(&r.path)?
            && fields.next() == Some(r.branch.as_str()),
        "Worktree changed"
    );
    check_git_dir(Path::new(fields.next().context("Missing Git directory")?))?;
    crate::submission::git::tree(r, "HEAD")
}

fn commit(r: &Repo, tree: &str, parents: &[&str]) -> Result<String> {
    let mut args = vec![
        "-c",
        "user.name=hydradek",
        "-c",
        "user.email=hydradek@localhost",
        "-c",
        "commit.gpgsign=false",
        "commit-tree",
        tree,
        "-m",
        "Local HydraDek integration",
    ];
    for p in parents {
        args.extend(["-p", p]);
    }
    git(&r.path, &args)
}
pub(super) fn snapshot(r: &Repo, head: &str, tree: &str) -> Result<String> {
    if git(&r.path, &["rev-parse", &format!("{head}^{{tree}}")])? == tree {
        Ok(head.into())
    } else {
        commit(r, tree, &[head])
    }
}
pub(super) fn advance(path: &Path, name: &str, new: &str, old: &str) -> Result<()> {
    ensure!(
        !git(path, &["worktree", "list", "--porcelain"])?
            .lines()
            .any(|s| s.strip_prefix("branch ") == Some(name)),
        "The integration branch is checked out elsewhere."
    );
    git(
        path,
        &[
            "-c",
            "core.hooksPath=/dev/null",
            "update-ref",
            name,
            new,
            old,
        ],
    )?;
    Ok(())
}
fn valid(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
pub(super) fn parent(dir: &Path) -> Result<Option<PathBuf>> {
    let Some(p) = dir.parent().filter(|p| p.ends_with("lanes")) else {
        return Ok(None);
    };
    let task = p.parent().context("Missing parent task")?;
    ensure!(
        !linked(p)
            && !linked(task)
            && !linked(dir)
            && valid(&task.file_name().unwrap_or_default().to_string_lossy())
            && dir.join("lane.json").is_file(),
        "Invalid worker directory"
    );
    Ok(Some(task.to_owned()))
}
fn folder(task: &Path, role: &str, preferred: &str) -> Result<PathBuf> {
    let lanes = task.join("lanes");
    private(&lanes)?;
    ensure!(!linked(&lanes), "Invalid worker root");
    // Keep the provider's working directory stable when resuming a worker.
    // Never overwrite an earlier interrupted run.
    let mut dir = lanes.join(if valid(preferred) {
        preferred.to_owned()
    } else {
        id()
    });
    if let Err(e) = fs::create_dir(&dir) {
        if e.kind() != io::ErrorKind::AlreadyExists {
            return Err(e.into());
        }
        dir = lanes.join(id());
        fs::create_dir(&dir)?;
    }
    private(&dir.join("work"))?;
    save(&dir.join("lane.json"), role)?;
    for name in ["spec.md", ".hydradek-attachments", ".cdesk-attachments"] {
        let src = task.join("work").join(name);
        if !src.try_exists()? {
            continue;
        }
        ensure!(!linked(&src), "Linked task file");
        let dest = dir.join("work").join(name);
        if src.is_file() {
            fs::copy(src, dest)?;
        } else {
            private(&dest)?;
            for f in fs::read_dir(src)? {
                let f = f?;
                if f.file_type()?.is_file() && !linked(&f.path()) {
                    fs::copy(f.path(), dest.join(f.file_name()))?;
                }
            }
        }
    }
    Ok(dir)
}
fn checkout(dir: &Path, r: &Repo, base: &str) -> Result<Repo> {
    let uid = dir.file_name().unwrap_or_default().to_string_lossy();
    let role: String = read(&dir.join("lane.json"))?;
    ensure!(
        valid(&uid) && matches!(role.as_str(), "coder" | "tester" | "resolve"),
        "Invalid worker branch"
    );
    let branch = format!("hydradek/{role}-{uid}");
    let path = dir.join("work").join(&r.name);
    ensure!(
        !path.try_exists()? && !path.is_symlink() && !linked(&dir.join("work")),
        "Worker path occupied"
    );
    git(
        &r.origin,
        &[
            "-c",
            "core.hooksPath=/dev/null",
            "worktree",
            "add",
            "-b",
            &branch,
            &path.to_string_lossy(),
            base,
        ],
    )?;
    Ok(Repo {
        path,
        branch,
        base: base.into(),
        ..r.clone()
    })
}
pub(super) fn populate(dir: &Path, task: &Path, names: &[String]) -> Result<()> {
    let _g = guard(task)?;
    let mut repos = manifest(dir)?;
    for r in manifest(task)?
        .into_iter()
        .filter(|r| names.contains(&r.name))
    {
        if repos.iter().any(|w| w.origin == r.origin) {
            continue;
        }
        let tree = tree(&r)?;
        let base = snapshot(&r, &git(&r.path, &["rev-parse", "HEAD"])?, &tree)?;
        repos.push(checkout(dir, &r, &base)?);
        save(&dir.join("repos.json"), &repos)?;
    }
    Ok(())
}

pub(crate) struct Lane(pub PathBuf);
impl Lane {
    pub(crate) fn start(task: &Path, role: &str, catalog: &Path, agent: &str) -> Result<Self> {
        let dir = folder(task, role, agent)?;
        let names: Vec<_> = manifest(task)?.into_iter().map(|r| r.name).collect();
        populate(&dir, task, &names)?;
        fs::copy(catalog, dir.join("catalog.json"))?;
        Ok(Self(dir))
    }
    pub(crate) fn catalog(&self) -> PathBuf {
        self.0.join("catalog.json")
    }
}

pub(crate) struct Conflict {
    pub dir: PathBuf,
    pub repo: Repo,
    pub paths: String,
}
impl Conflict {
    pub(crate) fn result(&self) -> Result<String> {
        ensure!(
            git(&self.repo.path, &["ls-files", "-u"])?.is_empty(),
            "Unresolved conflict in {}",
            self.repo.path.display()
        );
        verify(&self.repo)?;
        crate::submission::git::tree(&self.repo, "HEAD")
    }
    pub(crate) fn preview(&self, tree: &str) -> Result<String> {
        let stat = git(
            &self.repo.path,
            &["diff", "--no-ext-diff", "--stat", "HEAD", tree],
        )?;
        let patch = self.dir.join("resolution.patch");
        write_diff(&self.repo.path, "HEAD", tree, &patch)?;
        Ok(format!(
            "Accept the Leader's resolution in {}?\n\n{stat}\n\nReview the patch at {}\n\nOnly the local candidate will change. Verification follows.",
            self.repo.name,
            patch.display()
        ))
    }
}
type Resolve<'a> = dyn FnMut(&Conflict) -> Result<String> + 'a;
fn combine(
    task: &Path,
    r: &Repo,
    base: &str,
    ours: &str,
    theirs: &str,
    resolve: &mut Resolve<'_>,
) -> Result<String> {
    let cwd = &r.path;
    let old = git(cwd, &["rev-parse", &format!("{base}^{{tree}}")])?;
    if ours == theirs || theirs == old {
        return Ok(ours.into());
    }
    if ours == old {
        return Ok(theirs.into());
    }
    let a = commit(r, ours, &[base])?;
    let b = commit(r, theirs, &[base])?;
    let out = command(cwd)
        .args(["merge-tree", "--write-tree", "--name-only", &a, &b])
        .output()?;
    if out.status.success() {
        return Ok(String::from_utf8(out.stdout)?.trim().to_owned());
    }
    ensure!(
        out.status.code() == Some(1),
        "Merge failed. {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let dir = folder(task, "resolve", "")?;
    let repo = checkout(&dir, r, &a)?;
    save(&dir.join("repos.json"), std::slice::from_ref(&repo))?;
    let merged = command(&repo.path)
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "user.name=hydradek",
            "-c",
            "user.email=hydradek@localhost",
            "-c",
            "rerere.enabled=false",
            "merge",
            "--no-commit",
            "--no-ff",
            &b,
        ])
        .output()?;
    let paths = git(&repo.path, &["diff", "--name-only", "--diff-filter=U"])?;
    ensure!(
        merged.status.code() == Some(1) && !paths.is_empty(),
        "Cannot stage conflicts in {}",
        repo.path.display()
    );
    resolve(&Conflict { dir, repo, paths })
}

fn write_diff(cwd: &Path, old: &str, new: &str, path: &Path) -> Result<()> {
    git(
        cwd,
        &[
            "diff",
            "--binary",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            &format!("--output={}", path.display()),
            old,
            new,
        ],
    )?;
    Ok(())
}
fn apply(r: &Repo, old: &str, new: &str) -> Result<()> {
    if old == new {
        return Ok(());
    }
    ensure!(
        tree(r)? == old,
        "{} changed during integration. Kept both branches.",
        r.name
    );
    let tmp = tempfile::tempdir()?;
    let file = tmp.path().join("changes.patch");
    write_diff(&r.path, old, new, &file)?;
    git(
        &r.path,
        &["apply", "--whitespace=nowarn", &file.to_string_lossy()],
    )?;
    ensure!(
        tree(r)? == new,
        "Unexpected content after merging {}. Recheck required.",
        r.name
    );
    Ok(())
}

// All workers fork the same candidate. Compute the complete wave before
// applying any change so denying a resolution leaves the task untouched.
pub(crate) fn merge_workers(task: &Path, lanes: &[Lane], resolve: &mut Resolve<'_>) -> Result<()> {
    let mut pending = BTreeMap::new();
    let mut clean = vec![];
    let targets = manifest(task)?;
    for lane in lanes {
        for w in manifest(&lane.0)? {
            ensure!(
                w.branch
                    == format!(
                        "hydradek/coder-{}",
                        lane.0.file_name().unwrap().to_string_lossy()
                    )
                    || w.branch
                        == format!(
                            "hydradek/tester-{}",
                            lane.0.file_name().unwrap().to_string_lossy()
                        ),
                "Unexpected worker branch"
            );
            let r = targets
                .iter()
                .find(|r| r.origin == w.origin && r.name == w.name)
                .context("Worker checkout lost its parent")?;
            let incoming = tree(&w)?;
            if !pending.contains_key(&r.name) {
                let old = tree(r)?;
                pending.insert(r.name.clone(), (r, old.clone(), old));
            }
            let (_, _, combined) = pending.get_mut(&r.name).unwrap();
            *combined = combine(task, r, &w.base, combined, &incoming, resolve)?;
            clean.push((w, incoming));
        }
    }
    for (r, old, new) in pending.values() {
        apply(r, old, new)?;
    }
    for (w, t) in clean {
        // A worker that committed or acquired extra edits is never discarded.
        let _ = cleanup(&w, &t);
    }
    for lane in lanes {
        let _ = release_folder(task, &lane.0);
    }
    Ok(())
}

// Delete only HydraDek's own metadata and matching copies. Unknown files,
// ignored build outputs and incomplete worktrees stay in the recovery area.
fn release_folder(task: &Path, dir: &Path) -> Result<()> {
    ensure!(parent(dir)?.as_deref() == Some(task), "Wrong task");
    let work = dir.join("work");
    ensure!(!linked(&work), "Moved worker directory");
    for r in manifest(dir)? {
        ensure!(!r.path.try_exists()?, "Keep worktree");
    }
    let original = task.join("work");
    ensure!(!linked(&original), "Moved task directory");
    let drop_copy = |rel: &Path| -> Result<()> {
        let copy = work.join(rel);
        let source = original.join(rel);
        if !linked(&copy)
            && !linked(&source)
            && copy.is_file()
            && source.is_file()
            && fs::read(&copy)? == fs::read(source)?
        {
            fs::remove_file(copy)?;
        }
        Ok(())
    };
    drop_copy(Path::new("spec.md"))?;
    for attachments in [
        Path::new(".hydradek-attachments"),
        Path::new(".cdesk-attachments"),
    ] {
        if !work.join(attachments).try_exists()? {
            continue;
        }
        ensure!(
            !linked(&work.join(attachments)) && !linked(&original.join(attachments)),
            "Moved attachments"
        );
        for f in fs::read_dir(work.join(attachments))? {
            drop_copy(&attachments.join(f?.file_name()))?;
        }
        fs::remove_dir(work.join(attachments))?;
    }
    fs::remove_dir(&work)?;
    for name in ["lane.json", "catalog.json", "repos.json", "repos.lock"] {
        let file = dir.join(name);
        if !linked(&file) {
            fs::remove_file(file)?;
        }
    }
    fs::remove_dir(dir)?;
    Ok(())
}
fn cleanup(w: &Repo, t: &str) -> Result<()> {
    let name = format!("refs/heads/{}", w.branch);
    // The ref CAS and non-forced worktree removal both reject new changes.
    // Preserve any ignored worker outputs for recovery as well.
    ensure!(
        git(
            &w.path,
            &[
                "ls-files",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory"
            ]
        )?
        .is_empty(),
        "Keep worker outputs"
    );
    let tip = snapshot(w, &w.base, t)?;
    git(
        &w.path,
        &[
            "-c",
            "core.hooksPath=/dev/null",
            "update-ref",
            &name,
            &tip,
            &w.base,
        ],
    )?;
    git(&w.path, &["read-tree", &tip])?;
    git(
        &w.origin,
        &["worktree", "remove", &w.path.to_string_lossy()],
    )?;
    git(
        &w.origin,
        &[
            "-c",
            "core.hooksPath=/dev/null",
            "update-ref",
            "-d",
            &name,
            &tip,
        ],
    )?;
    Ok(())
}

// Per-task last integrated feature tip. Never infer this from a dirty working
// copy after another task lands, or that task's changes could be undone.
type Tips = BTreeMap<String, String>;
fn tips(task: &Path) -> Result<Tips> {
    let f = task.join("feature-bases.json");
    if !f.try_exists()? {
        return Ok(Tips::new());
    }
    ensure!(!linked(&f), "Linked integration metadata");
    read(&f)
}
pub(crate) fn initialize(task: &Path) -> Result<()> {
    if project::feature(task)?.is_none() {
        return Ok(());
    }
    let _g = guard(task)?;
    let mut bases = tips(task)?;
    for r in manifest(task)? {
        if let std::collections::btree_map::Entry::Vacant(entry) = bases.entry(r.name.clone()) {
            let tip = project::base(task, &r.origin)?;
            // An inherited dirty tree can be the seed itself, even when HEAD
            // predates it. Comparing both sides to the clone invents conflicts.
            let base = if tip == r.base
                || git(&r.path, &["rev-parse", &format!("{tip}^{{tree}}")])? == tree(&r)?
            {
                tip
            } else {
                r.base
            };
            entry.insert(base);
        }
    }
    save(&task.join("feature-bases.json"), &bases)
}

#[derive(Default)]
pub(crate) struct Candidate {
    name: String,
    entries: Vec<(Repo, String, String)>,
    pub changed: bool,
}
impl Candidate {
    pub(crate) fn prepare(task: &Path, resolve: &mut Resolve<'_>) -> Result<Self> {
        let Some(name) = project::feature(task)? else {
            return Ok(Self::default());
        };
        let mut bases = tips(task)?;
        let mut out = Self {
            name,
            ..Default::default()
        };
        let mut edits = vec![];
        for r in manifest(task)? {
            let local = tree(&r)?;
            let tip = project::base(task, &r.origin)?;
            let base = bases.get(&r.name).unwrap_or(&r.base);
            ensure!(
                [40, 64].contains(&base.len()) && base.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid integration base"
            );
            let latest = git(&r.path, &["rev-parse", &format!("{tip}^{{tree}}")])?;
            let combined = if *base == tip {
                local.clone()
            } else {
                combine(task, &r, base, &local, &latest, resolve)?
            };
            if combined != local {
                out.changed = true;
            }
            bases.insert(r.name.clone(), tip.clone());
            edits.push((r.clone(), local, combined.clone()));
            out.entries.push((r, tip, combined));
        }
        for (r, old, new) in edits {
            apply(&r, &old, &new)?;
        }
        save(&task.join("feature-bases.json"), &bases)?;
        Ok(out)
    }
    pub(crate) fn refresh_after_tests(&mut self) -> Result<()> {
        for (r, _, t) in &mut self.entries {
            *t = tree(r)?;
        }
        Ok(())
    }
    pub(crate) fn land(&self, task: &Path) -> Result<bool> {
        if self.entries.is_empty() {
            return Ok(true);
        }
        let _g = guard(task)?;
        let mut bases = tips(task)?;
        let mut updates = vec![];
        for (r, expected, checked) in &self.entries {
            if git(&r.origin, &["rev-parse", "--verify", &self.name])? != *expected {
                return Ok(false);
            }
            ensure!(
                tree(r)? == *checked,
                "{} changed since verification. Feature branch unchanged.",
                r.name
            );
            let next = snapshot(r, expected, checked)?;
            if next != *expected {
                updates.push((r, expected, next));
            }
        }
        for (r, old, new) in updates {
            advance(&r.origin, &self.name, &new, old)?;
            bases.insert(r.name.clone(), new);
            save(&task.join("feature-bases.json"), &bases)?;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> Result<(Workspace, Project, Catalog)> {
        let ws = Workspace::fixture()?;
        let src = ws.root.join("web");
        private(&src)?;
        git(&src, &["init", "-b", "main"])?;
        fs::write(src.join("version"), "initial\n")?;
        git(&src, &["add", "."])?;
        git(
            &src,
            &[
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@localhost",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
                "commit",
                "-m",
                "init",
            ],
        )?;
        let p = Project {
            tasks: (0..3)
                .map(|_| Task::new("Test", Model::default()))
                .collect(),
            ..Default::default()
        };
        Ok((ws, p, Catalog::from([("web".into(), src)])))
    }
    fn reject(_: &Conflict) -> Result<String> {
        bail!("declined")
    }
    #[test]
    fn workers_and_tasks_integrate_without_cross_writes() -> Result<()> {
        let (ws, p, src) = setup()?;
        project::bind(&ws, &p)?;
        let [a, b, c] = [0, 1, 2].map(|i| ws.task_dir(&p.tasks[i].uid));
        for d in [&a, &b] {
            attach(d, &src, &["web".into()])?;
            initialize(d)?;
        }
        fs::write(a.join("catalog.json"), "{}")?;
        fs::write(a.join("work/spec.md"), "criteria")?;
        let coder = Lane::start(&a, "coder", &a.join("catalog.json"), "0000000000000001")?;
        let tester = Lane::start(&a, "tester", &a.join("catalog.json"), "0000000000000002")?;
        let impl_dir = coder.0.join("work/web");
        let test_dir = tester.0.join("work/web");
        assert_ne!(
            git(&impl_dir, &["branch", "--show-current"])?,
            git(&test_dir, &["branch", "--show-current"])?
        );
        fs::write(impl_dir.join("code"), "new\n")?;
        fs::write(test_dir.join("tests"), "assert\n")?;
        assert!(!impl_dir.join("tests").exists() && !test_dir.join("code").exists());
        assert!(!a.join("work/web/code").exists());
        merge_workers(&a, &[coder, tester], &mut reject)?;
        assert!(!a.join("lanes/0000000000000001").exists());
        assert!(a.join("work/web/code").exists() && a.join("work/web/tests").exists());
        assert!(!b.join("work/web/tests").exists());
        assert!(git(&a.join("work/web"), &["diff", "--cached", "--name-only"])?.is_empty());
        let first = Candidate::prepare(&a, &mut reject)?;
        fs::write(b.join("work/web/other"), "other\n")?;
        let stale = Candidate::prepare(&b, &mut reject)?;
        assert!(first.land(&a)?);
        assert!(!stale.land(&b)?);
        let second = Candidate::prepare(&b, &mut reject)?;
        assert!(second.changed);
        assert!(b.join("work/web/code").exists() && b.join("work/web/tests").exists());
        assert!(second.land(&b)?);
        attach(&c, &src, &["web".into()])?;
        for f in ["code", "tests", "other"] {
            assert!(c.join("work/web").join(f).exists());
        }
        assert!(!src["web"].join("code").exists());
        assert!(!c.join("work/spec.md").exists());
        Ok(())
    }

    #[test]
    fn legacy_handoff_starts_with_design_and_skips_unapproved_research() -> Result<()> {
        let (ws, mut p, src) = setup()?;
        p.tasks[1].title = "Research a feature".into();
        let [design, research, task] = [0, 1, 2].map(|i| ws.task_dir(&p.tasks[i].uid));
        for d in [&design, &research] {
            private(d)?;
            attach(d, &src, &["web".into()])?;
        }
        fs::write(design.join("work/web/design.rs"), "approved baseline")?;
        fs::write(research.join("work/web/experiment.cs"), "do not ship")?;
        project::bind(&ws, &p)?;
        attach(&task, &src, &["web".into()])?;
        assert!(task.join("work/web/design.rs").exists());
        assert!(!task.join("work/web/experiment.cs").exists());
        assert!(research.join("work/web/experiment.cs").exists());
        let other = Project {
            tasks: vec![Task::new("Other", Model::default())],
            ..Default::default()
        };
        project::bind(&ws, &other)?;
        let different = ws.task_dir(&other.tasks[0].uid);
        attach(&different, &src, &["web".into()])?;
        assert!(!different.join("work/web/design.rs").exists());
        Ok(())
    }
    #[test]
    fn conflict_resolution_is_isolated_until_approved() -> Result<()> {
        let (ws, p, src) = setup()?;
        project::bind(&ws, &p)?;
        let [a, b] = [0, 1].map(|i| ws.task_dir(&p.tasks[i].uid));
        for (d, s) in [(&a, "one\n"), (&b, "two\n")] {
            attach(d, &src, &["web".into()])?;
            initialize(d)?;
            fs::write(d.join("work/web/version"), s)?;
        }
        assert!(Candidate::prepare(&a, &mut reject)?.land(&a)?);
        let declined = Candidate::prepare(&b, &mut reject);
        assert_eq!(declined.err().unwrap().to_string(), "declined");
        let path = b.join("work/web/version");
        assert_eq!(fs::read_to_string(&path)?, "two\n");
        let candidate = Candidate::prepare(&b, &mut |case| {
            assert_eq!(case.paths, "version");
            assert!(case.repo.branch.starts_with("hydradek/resolve-"));
            fs::write(case.repo.path.join("version"), "combined\n")?;
            git(&case.repo.path, &["add", "version"])?;
            let result = case.result()?;
            assert!(case.preview(&result)?.contains("version"));
            assert_eq!(fs::read_to_string(&path)?, "two\n");
            Ok(result)
        })?;
        assert_eq!(fs::read_to_string(&path)?.trim_end(), "combined");
        assert!(candidate.changed);
        fs::write(path, "unexpected")?;
        assert!(candidate.land(&b).is_err());
        assert_eq!(
            git(
                &src["web"],
                &[
                    "show",
                    &format!("{}:version", project::feature(&a)?.unwrap())
                ]
            )?,
            "one"
        );
        Ok(())
    }
}
