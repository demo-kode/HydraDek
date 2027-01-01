use super::*;
use std::fs;
#[test]
fn protects_components_and_force_push_but_allows_similar_names() {
    let p = Policy {
        mode: Mode::Required,
        secret_paths: vec![".env".into()],
        protected_paths: vec!["build/generated".into()],
        ..Default::default()
    };
    for target in [
        r#"["C:\\repo\\.env"]"#,
        "git push --force-with-lease",
        "git push -f",
        "git push origin +branch",
        "web/build/generated/item",
    ] {
        assert!(p.denied(target, true).is_some(), "{target}");
    }
    assert!(p.denied("web/.env.example", true).is_none());
    assert!(p.denied("git push origin topic", true).is_none());
    assert!(p.denied("web/build/generated/item", false).is_none());
}

#[test]
fn verification_is_bound_to_task_profile_candidate_and_index() -> Result<()> {
    use verdict::Verdict;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let dir = root.join("0123456789abcdef");
    fs::create_dir_all(&dir)?;
    let src = root.join("api");
    fs::create_dir(&src)?;
    let git = |p: &Path, args: &[&str]| vcs::git(p, args);
    git(&src, &["init", "-b", "main"])?;
    for (k, v) in [
        ("user.name", "test"),
        ("user.email", "x@example.invalid"),
        ("commit.gpgSign", "false"),
        ("core.hooksPath", "disabled"),
    ] {
        git(&src, &["config", k, v])?;
    }
    fs::write(src.join("lib.rs"), "// original")?;
    git(&src, &["add", "."])?;
    git(&src, &["commit", "-m", "base"])?;
    git(
        &src,
        &[
            "remote",
            "add",
            "origin",
            "https://example.invalid/unused.git",
        ],
    )?;
    vcs::attach(
        &dir,
        &vcs::Catalog::from([("api".into(), src.clone())]),
        &["api".into()],
    )?;
    let work = dir.join("work/api");
    let mut cfg = Settings::default();
    cfg.trusted_roots.insert(root.into());
    let policy = Policy {
        mode: Mode::Required,
        profiles: BTreeMap::from([(
            src.clone(),
            Profile {
                command: "git rev-parse HEAD".into(),
                excluded: false,
            },
        )]),
        secret_paths: vec![".env".into()],
        protected_paths: vec!["generated".into()],
        ..Default::default()
    };
    cfg.verification.insert(root.into(), policy.clone());
    let check = |settings: &Settings| run(&dir, root, settings, || false).unwrap().0;
    assert_eq!(check(&cfg).verdict(), Verdict::Empty);
    fs::write(work.join("lib.rs"), "// staged")?;
    git(&work, &["add", "."])?;
    let (partial, report) = stage(&dir, root, &cfg, true, || false).unwrap();
    assert!(report.contains("Final regression pending"));
    assert_eq!(partial.verdict(), Verdict::Gap);
    assert!(!vcs::AgentPush::prepare(&dir, "api", None)?.covered(&partial)?);
    let complete = regression(&dir, root, &cfg, partial.clone(), || false)
        .unwrap()
        .0;
    assert_eq!(complete.verdict(), Verdict::Passed);
    fs::write(dir.join("work/spec.md"), "Changed acceptance criteria")?;
    assert_eq!(
        regression(&dir, root, &cfg, partial.clone(), || false)
            .unwrap()
            .0
            .verdict(),
        Verdict::Stale
    );
    let passing = check(&cfg);
    assert_eq!(passing.verdict(), Verdict::Passed, "{}", passing.rows);
    assert!(passing.current(&dir, root, &cfg));
    assert!(vcs::AgentPush::prepare(&dir, "api", None)?.covered(&passing)?);
    let mut edited = cfg.clone();
    edited
        .verification
        .get_mut(root)
        .unwrap()
        .profiles
        .get_mut(&src)
        .unwrap()
        .command = "git status".into();
    assert!(!passing.current(&dir, root, &edited));
    let partial = stage(&dir, root, &cfg, true, || false).unwrap().0;
    assert_eq!(
        regression(&dir, root, &edited, partial, || false)
            .unwrap()
            .0
            .verdict(),
        Verdict::Stale
    );
    edited.trusted_roots.clear();
    assert_eq!(check(&edited).verdict(), Verdict::Gap);
    fs::write(work.join("extra.txt"), "not staged")?;
    assert!(!passing.current(&dir, root, &cfg));
    let newer = check(&cfg);
    assert!(!vcs::AgentPush::prepare(&dir, "api", None)?.covered(&newer)?);
    let mut edits = feedback::Edits::default();
    let before = feedback::Boundary::read(&dir, &policy).unwrap();
    for i in 1..=7 {
        fs::write(work.join("lib.rs"), format!("// edit {i}"))?;
        assert_eq!(
            edits.observe(&dir, "api/lib.rs", &policy, true).is_some(),
            i == 6
        );
        assert!(edits.observe(&dir, "api/lib.rs", &policy, true).is_none());
    }
    let after = feedback::Boundary::read(&dir, &policy).unwrap();
    let notes = before.compare(&after, crate::data::Specialty::Reviewer, &policy, true);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("lib.rs"));
    fs::write(work.join("generated"), "script output")?;
    assert_eq!(check(&cfg).verdict(), Verdict::Failed);
    fs::write(work.join(".env"), "FAKE_MARKER_NEVER_COPY")?;
    let (s, text) = run(&dir, root, &cfg, || false).unwrap();
    assert_eq!(s.verdict(), Verdict::Gap);
    assert!(!text.contains("FAKE_MARKER_NEVER_COPY"));
    assert!(snapshot(&dir, &policy).is_err());
    Ok(())
}
fn repo(dir: &Path) -> vcs::Repo {
    vcs::Repo {
        name: "api".into(),
        path: dir.into(),
        origin: dir.into(),
        base: String::new(),
        branch: String::new(),
    }
}
fn file(name: &str, text: &str) -> Change {
    Change {
        repo: "api".into(),
        path: name.into(),
        new: capture::Content::new(text.as_bytes().to_vec()),
        ..Default::default()
    }
}

#[test]
fn scans_are_bundled_and_do_not_require_a_toolchain_or_workspace_trust() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let repeated = (0..8)
        .map(|i| format!("    call({i});\n"))
        .collect::<String>();
    let first = file(
        "before.rs",
        &format!(
            "fn busy() {{\n{repeated}{}    return; \n    next();\n}}\n",
            "    if ready { act(); }\n".repeat(10)
        ),
    );
    let second = file("after.rs", &format!("fn other() {{\n{repeated}}}\n"));
    fs::write(
        dir.path().join("Cargo.lock"),
        "[[package]]\nsource = \"registry+example\"\n",
    )?;
    let data = builtin::scan(
        &repo(dir.path()),
        &[&first, &second],
        &Settings::default(),
        &mut || false,
    )
    .unwrap();
    for check in [Lint, Complexity, Duplication, DeadCode, Dependencies] {
        assert!(
            matches!(data[&check].status, Outcome::Flag),
            "{check:?} {}",
            data[&check].label
        );
    }
    assert!(data[&Complexity].detail.contains("complexity 11"));
    assert!(data[&Duplication].detail.contains("after.rs:2"));
    assert!(data[&Dependencies].detail.contains("Cargo.lock:2"));
    assert!(data[&DeadCode].detail.contains("before.rs:21"));
    Ok(())
}

#[test]
fn comments_strings_and_separate_functions_do_not_accumulate_complexity() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let content=(0..6).map(|i|format!("def clean{i}():\n    # if and or for for while return\n    if x and y:\n        return 'if or if and for'\n    print({i})\n")).collect::<String>();
    let code = file("clean.py", &content);
    let dependencies = file(
        "package-lock.json",
        r#"{"packages":{"node_modules/pkg":{"resolved":"https://registry.npmjs.org/pkg","integrity":"sha512-x"}}}"#,
    );
    let data = builtin::scan(
        &repo(dir.path()),
        &[&code, &dependencies],
        &Settings::default(),
        &mut || false,
    )
    .unwrap();
    for check in [Lint, Complexity, DeadCode, Dependencies] {
        assert!(
            matches!(data[&check].status, Outcome::Pass),
            "{check:?} {}",
            data[&check].detail
        );
    }
    assert!(data[&Complexity].label.contains("6 checked"));
    Ok(())
}

#[test]
fn report_gaps_for_binary_source_and_skip_disabled_tools() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut cfg = Settings::default();
    cfg.tool_mut(1).enabled = false;
    let source = file("foo.rs", "\0binary");
    let data = builtin::scan(&repo(dir.path()), &[&source], &cfg, &mut || false).unwrap();
    assert!(matches!(data[&Complexity].status, Outcome::Gap));
    assert!(data[&Complexity].label.contains("1 skipped"));
    assert!(run(dir.path(), dir.path(), &cfg, || true).is_none());
    Ok(())
}

#[test]
fn external_commands_are_literal_and_require_exact_workspace_trust() -> Result<()> {
    let program = if cfg!(windows) {
        r"C:\Program Files\tool.exe"
    } else {
        "/opt/Test Tools/tool"
    };
    assert_eq!(
        parse(&format!(r#""{program}" --flag "input with spaces" && git"#))?,
        [program, "--flag", "input with spaces", "&&", "git"]
    );
    for invalid in ["", "./tool", "cmd\nmore", "\"unclosed"] {
        assert!(parse(invalid).is_err());
    }
    let dir = tempfile::tempdir()?;
    let denied = external::run(dir.path(), "git init", false, &mut || false).unwrap();
    assert!(matches!(denied.status, Outcome::Gap));
    assert!(!dir.path().join(".git").exists());
    let missing =
        external::run(dir.path(), "hydradek-missing-command", true, &mut || false).unwrap();
    assert!(matches!(missing.status, Outcome::Gap));
    let failed = external::run(dir.path(), "git --hydradek-invalid", true, &mut || false).unwrap();
    assert!(matches!(failed.status, Outcome::Flag));
    assert!(failed.detail.len() <= 10_000);
    let mut cfg = Settings::default();
    let summary = Summary {
        fingerprint: vec![1],
        config: cfg.signature(dir.path()),
        ..Default::default()
    };
    cfg.tool_mut(1).enabled = false;
    assert!(notice(Some(&summary), &[1], &cfg, dir.path()).contains("Outdated"));
    Ok(())
}

#[test]
fn discover_nested_projects_once_without_running_repo_scripts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    fs::create_dir(dir.path().join("lib"))?;
    fs::write(dir.path().join("Cargo.toml"), "")?;
    fs::write(dir.path().join("lib/tsconfig.json"), "{}")?;
    let one = file("lib/one.ts", "");
    let two = file("lib/two.ts", "");
    let projects = external::projects(&repo(dir.path()), &[&one, &two]);
    assert_eq!(projects.len(), 2);
    assert!(
        projects
            .iter()
            .any(|(_, cmd)| cmd.starts_with("tsc --noEmit"))
    );
    assert!(
        projects
            .iter()
            .any(|(_, cmd)| cmd.starts_with("cargo check --offline"))
    );
    Ok(())
}
