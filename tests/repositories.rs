//! Exercise the same live MCP process as the agents, with GitHub URLs
//! rewritten to a disposable local repository and network access disabled.
use anyhow::Result;
use hydradek::vcs;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

struct Workspace {
    _temp: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    upstream: PathBuf,
}
fn init(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    vcs::git(dir, &["init", "-b", "main"])?;
    fs::write(dir.join("README.md"), "original\n")?;
    vcs::git(dir, &["add", "README.md"])?;
    vcs::git(
        dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-m",
            "initial",
        ],
    )?;
    Ok(())
}
impl Workspace {
    fn new() -> Result<Self> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("work space");
        fs::create_dir_all(root.join(".hydradek"))?;
        let home = tmp.path().join("state");
        let upstream = tmp.path().join("upstream");
        init(&upstream)?;
        Ok(Self {
            _temp: tmp,
            root,
            home,
            upstream,
        })
    }

    fn server(&self, task: &str) -> Result<Server> {
        let dir = self.home.join("tasks").join(task);
        fs::create_dir_all(&dir)?;
        let spec = dir.join("catalog.json");
        fs::write(
            &spec,
            serde_json::to_vec(&json!({"workspace":{"root":self.root,"home":self.home}}))?,
        )?;
        let local = self.upstream.to_str().unwrap().replace('\\', "/");
        let proc = Command::new(env!("CARGO_BIN_EXE_hdek"))
            .args(["_repo_tools"])
            .arg(&spec)
            .env("GIT_ALLOW_PROTOCOL", "file")
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", format!("url.{local}.insteadOf"))
            .env(
                "GIT_CONFIG_VALUE_0",
                "https://github.com/example/project.git",
            )
            .env("GIT_CONFIG_GLOBAL", self.home.join("no-global-config"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        Ok(Server { proc, dir })
    }
}
struct Server {
    proc: Child,
    dir: PathBuf,
}
impl Server {
    fn call(&mut self, name: &str, ids: &[&str]) -> Result<Value> {
        let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":{"ids":ids}}});
        writeln!(self.proc.stdin.as_mut().unwrap(), "{request}")?;
        let mut line = String::new();
        BufReader::new(self.proc.stdout.as_mut().unwrap()).read_line(&mut line)?;
        let reply: Value = serde_json::from_str(&line)?;
        if let Some(err) = reply.get("error") {
            return Ok(err.clone());
        }
        Ok(serde_json::from_str(
            reply["result"]["content"][0]["text"].as_str().unwrap(),
        )?)
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        drop(self.proc.stdin.take());
        let _ = self.proc.wait();
    }
}

#[test]
fn running_agents_see_new_repositories_and_reuse_existing_origins() -> Result<()> {
    let w = Workspace::new()?;
    let mut agent = w.server("1111111111111111")?;
    assert_eq!(agent.call("list_repositories", &[])?, json!({}));
    let moved = w.root.join("other name");
    init(&moved)?;
    vcs::git(
        &moved,
        &[
            "remote",
            "add",
            "origin",
            "git@github.com:Example/Project.git",
        ],
    )?;
    assert!(
        agent
            .call("list_repositories", &[])?
            .get("other name")
            .is_some()
    );
    assert_eq!(
        agent.call("use_repositories", &["example/project", "other name"])?,
        json!(["other name"])
    );
    assert!(!w.root.join("project").exists());
    assert_eq!(vcs::manifest(&agent.dir)?.len(), 1);
    Ok(())
}

#[test]
fn clone_once_across_live_tasks_without_touching_a_name_collision() -> Result<()> {
    let w = Workspace::new()?;
    let mut first = w.server("2222222222222222")?;
    let mut second = w.server("3333333333333333")?;
    let local = w.root.join("project");
    init(&local)?;
    vcs::git(
        &local,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/someone/project.git",
        ],
    )?;
    fs::write(local.join("README.md"), "keep this edit")?;
    assert!(
        second
            .call("list_repositories", &[])?
            .get("example--project")
            .is_none()
    );
    let expected = json!(["example--project"]);
    assert_eq!(
        first.call("use_repositories", &["example/project"])?,
        expected
    );
    fs::write(
        first.dir.join("work/example--project/README.md"),
        "task edit",
    )?;
    assert_eq!(
        first.call(
            "use_repositories",
            &["https://github.com/example/project.git"]
        )?,
        expected
    );
    assert!(
        second
            .call("list_repositories", &[])?
            .get("example--project")
            .is_some()
    );
    assert_eq!(
        second.call("use_repositories", &["Example/Project"])?,
        expected
    );
    let a = vcs::manifest(&first.dir)?;
    let b = vcs::manifest(&second.dir)?;
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].origin, b[0].origin);
    assert_ne!(a[0].branch, b[0].branch);
    assert_eq!(
        fs::read_to_string(a[0].path.join("README.md"))?,
        "task edit"
    );
    assert_eq!(
        fs::read_to_string(b[0].path.join("README.md"))?.trim(),
        "original"
    );
    assert_eq!(
        fs::read_to_string(local.join("README.md"))?,
        "keep this edit"
    );
    Ok(())
}

#[test]
fn bad_references_and_failed_clones_leave_no_worktree_or_partial_clone() -> Result<()> {
    let w = Workspace::new()?;
    let mut agent = w.server("4444444444444444")?;
    for bad in [
        "missing",
        "../project",
        "--bad/path",
        "file:///repo",
        "https://evil.test/a/b",
        "owner/name/other",
        "a/..",
        "git@evil.test:owner/name",
        "https://token@github.com/example/project",
        "owner/repo?ref=x",
        "owner\\repo",
        "/abs",
        "example/unavailable",
    ] {
        let result = agent.call("use_repositories", &[bad])?;
        assert!(result["message"].is_string(), "{bad} {result}");
    }
    assert_eq!(fs::read_dir(&w.root)?.count(), 1);
    assert!(vcs::manifest(&agent.dir)?.is_empty());
    Ok(())
}

#[test]
fn workspace_at_a_git_root_keeps_secondary_clones_in_its_private_directory() -> Result<()> {
    let w = Workspace::new()?;
    init(&w.root)?;
    let mut agent = w.server("5555555555555555")?;
    assert_eq!(
        agent.call("use_repositories", &["example/project"])?,
        json!(["project"])
    );
    assert!(w.root.join(".hydradek/repositories/project/.git").is_dir());
    assert!(!w.root.join("project").exists());
    assert!(
        agent
            .call("list_repositories", &[])?
            .get("project")
            .is_some()
    );
    Ok(())
}
