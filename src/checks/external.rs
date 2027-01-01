use super::*;
use std::{
    io::Read,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// Detect project roots using filenames only. Never read executable paths or
/// command lines from the repository, agent messages, or workspace layout.
pub(super) fn projects(repo: &vcs::Repo, files: &[&Change]) -> BTreeSet<(PathBuf, &'static str)> {
    let mut found = BTreeSet::new();
    let mut visited = BTreeSet::new();
    for file in files.iter().filter(|f| f.repo == repo.name) {
        for dir in Path::new(&file.path).ancestors().skip(1) {
            if !visited.insert(dir) {
                break;
            }
            let path = if dir.as_os_str().is_empty() {
                repo.path.clone()
            } else if let Ok(path) = vcs::safe_child(&repo.path, &dir.to_string_lossy()) {
                path
            } else {
                continue;
            };
            let has = |name: &str| {
                let p = path.join(name);
                p.is_file() && !vcs::linked(&p)
            };
            for (manifest, command) in [
                ("Cargo.toml", "cargo check --offline --locked --all-targets"),
                ("tsconfig.json", "tsc --noEmit --pretty false"),
                ("go.mod", "go vet ./..."),
                ("pyproject.toml", "mypy --no-incremental ."),
                ("requirements.txt", "mypy --no-incremental ."),
                ("mypy.ini", "mypy --no-incremental ."),
            ] {
                if has(manifest) {
                    found.insert((path.clone(), command));
                }
            }
            if std::fs::read_dir(&path).is_ok_and(|mut entries| {
                entries.any(|e| {
                    e.is_ok_and(|e| {
                        matches!(
                            e.path().extension().and_then(|s| s.to_str()),
                            Some("csproj" | "fsproj" | "sln")
                        )
                    })
                })
            }) {
                found.insert((path, "dotnet build --no-restore --nologo"));
            }
        }
    }
    found
}

fn drain(pipe: impl Read + Send + 'static, tx: mpsc::Sender<String>) {
    thread::spawn(move || {
        let mut pipe = pipe;
        let mut data = Vec::new();
        let _ = pipe.by_ref().take(4096).read_to_end(&mut data);
        let result: String = String::from_utf8_lossy(&data)
            .chars()
            .filter(|&c| c == '\n' || !c.is_control())
            .collect();
        let _ = tx.send(result);
        let _ = std::io::copy(&mut pipe, &mut std::io::sink());
    });
}

pub(super) fn run(
    cwd: &Path,
    cmd: &str,
    trusted: bool,
    cancel: &mut impl FnMut() -> bool,
) -> Option<ResultLine> {
    timed(cwd, cmd, trusted, Duration::from_secs(90), cancel)
}

pub(super) fn timed(
    cwd: &Path,
    cmd: &str,
    trusted: bool,
    timeout: Duration,
    cancel: &mut impl FnMut() -> bool,
) -> Option<ResultLine> {
    if !trusted {
        return Some(ResultLine::gap("Trust workspace to run external tools"));
    }
    let Ok(args) = parse(cmd) else {
        return Some(ResultLine::gap("Invalid command"));
    };
    let Some(exe) = crate::setup::locate(&args[0]) else {
        return Some(ResultLine::gap(format!("{} not installed", args[0])));
    };
    if cfg!(windows)
        && !exe
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
    {
        return Some(ResultLine::gap(
            "Configure a native executable, not a shell wrapper",
        ));
    }
    let mut command = Command::new(exe);
    command
        .args(&args[1..])
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("NO_COLOR", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GOPROXY", "off")
        .env("GOTOOLCHAIN", "local")
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1");
    for key in [
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
    ] {
        command.env_remove(key);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    execute(command, &args[0], timeout, cancel)
}

fn execute(
    mut command: Command,
    name: &str,
    timeout: Duration,
    cancel: &mut impl FnMut() -> bool,
) -> Option<ResultLine> {
    if cancel() {
        return None;
    }
    crate::child_process::prepare(&mut command);
    let Ok(mut child) = command.spawn() else {
        return Some(ResultLine::gap(format!("{name} could not start")));
    };
    let group = crate::child_process::Group::attach(&child);
    let (tx, rx) = mpsc::channel();
    drain(child.stderr.take().unwrap(), tx.clone());
    drain(child.stdout.take().unwrap(), tx);
    let start = Instant::now();
    loop {
        let stopped = cancel();
        let status = child.try_wait();
        if stopped || start.elapsed() >= timeout || status.is_err() {
            group.stop(&mut child);
            let _ = child.wait();
            if stopped {
                return None;
            }
            return Some(ResultLine::gap(format!("{name} timed out or stopped")));
        }
        if let Ok(Some(exit)) = status {
            let mut detail = String::new();
            // A grandchild may still have the handles open. Never wait on it.
            for _ in 0..2 {
                if let Ok(text) = rx.recv_timeout(Duration::from_millis(150))
                    && !text.trim().is_empty()
                {
                    detail.push_str("\n    ");
                    detail.push_str(&text.trim().replace('\n', "\n    "));
                }
            }
            return Some(ResultLine {
                exit: exit.code(),
                status: if exit.success() {
                    Outcome::Pass
                } else {
                    Outcome::Flag
                },
                label: format!("{name}   {exit}"),
                detail,
            });
        }
        thread::sleep(Duration::from_millis(60));
    }
}
