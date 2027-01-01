use anyhow::Result;
use crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers};
use hydradek::{
    app::{App, ModelTarget, Screen},
    data::*,
    ui,
};
use ratatui::{Terminal, backend::TestBackend};

fn key(a: &mut App, code: K) -> Result<()> {
    a.key(KeyEvent::new(code, KeyModifiers::NONE))
}
fn view(a: &App, w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| ui::draw(f, a)).unwrap();
    term.backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}

#[test]
fn coder_keeps_the_saved_model_effort_and_conversation() -> Result<()> {
    let mut a = App::new(Workspace::fixture()?)?;
    let mut old = Settings::default();
    old.routes[1].name = "saved-model".into();
    old.routes[1].effort = "high".into();
    a.cfg = serde_json::from_str(&serde_json::to_string(&old)?)?;
    let mut task = Task::new("Parser", Model::default());
    let legacy: Agent = serde_json::from_str(
        r#"{"name":"code-writer","id":"writer","specialty":"code-writer","thread":"existing"}"#,
    )?;
    task.agents.push(legacy);
    task.agents.push(Agent {
        name: "Parser".into(),
        specialty: Some(Specialty::Coder),
        ..Agent::new("", Model::default())
    });
    a.b.projects = vec![Project {
        name: "Repo".into(),
        tasks: vec![task],
        ..Default::default()
    }];
    a.b.recover()?;
    let agents = &a.b.task().unwrap().agents;
    assert_eq!(agents[1].name, "Coder");
    assert_eq!(agents[2].name, "Parser");
    assert_eq!(agents[1].thread, "existing");
    assert_eq!(serde_json::to_value(&agents[1])?["specialty"], "Coder");
    let saved = &a.cfg.routes[agents[1].route()];
    assert_eq!(saved.name, "saved-model");
    assert_eq!(saved.effort, "high");
    key(&mut a, K::Char('m'))?;
    assert!(view(&a, 100, 25).contains("Coder"));
    Ok(())
}
#[test]
fn legacy_coder_labels_preserve_manual_names_and_avoid_collisions() -> Result<()> {
    let mut board = Board::default();
    let mut task = Task::new("Parser", Model::default());
    let mut manual = Agent::new("Coder", Model::default());
    manual.manual_subtask = true;
    task.agents.push(manual);
    for (label, role) in [
        ("Fix", "Fix"),
        ("code-writer2", "CodeWriter"),
        ("Parser", "Code-Writer"),
    ] {
        let agent: Agent = serde_json::from_value(serde_json::json!({
            "id":label, "name":label, "specialty":role
        }))?;
        task.agents.push(agent);
    }
    board.projects.push(Project {
        name: "Repo".into(),
        tasks: vec![task],
        ..Default::default()
    });
    board.recover()?;
    board.recover()?;
    let agents = &board.task().unwrap().agents;
    assert_eq!(
        agents.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
        ["main", "Coder", "Coder2", "Coder3", "Parser"]
    );
    assert!(
        agents[2..]
            .iter()
            .all(|a| a.specialty == Some(Specialty::Coder))
    );
    Ok(())
}
#[test]
fn role_labels_preserve_legacy_threads_and_route_indices() -> Result<()> {
    let mut app = App::new(Workspace::fixture()?)?;
    let mut task = Task::new("Roles", Model::default());
    let labels = [
        "Leader", "Coder", "Planner", "Reviewer", "Tester", "Watcher",
    ];
    for (i, (role, name)) in [
        ("code-writer", "code-writer"),
        ("Plan", "Plan"),
        ("Review", "Review"),
        ("Test", "Tests"),
        ("Monitor", "Monitor"),
    ]
    .into_iter()
    .enumerate()
    {
        task.agents.push(serde_json::from_value(serde_json::json!({
            "name":name, "specialty":role, "id":role, "thread":format!("thread-{i}")
        }))?);
    }
    app.b.projects = vec![Project {
        name: "Repo".into(),
        tasks: vec![task],
        ..Default::default()
    }];
    app.b.recover()?;
    let agents = &app.b.task().unwrap().agents;
    for (i, agent) in agents.iter().enumerate().skip(1) {
        assert_eq!(agent.route(), i);
        assert_eq!(agent.name, labels[i]);
        assert_eq!(agent.thread, format!("thread-{}", i - 1));
        assert_eq!(serde_json::to_value(agent)?["specialty"], labels[i]);
    }
    key(&mut app, K::Char('m'))?;
    let menu = view(&app, 100, 25);
    for label in labels {
        assert!(menu.contains(label), "{label} missing from Models");
    }
    Ok(())
}

#[test]
fn check_settings_are_local_persistent_and_customizable() -> Result<()> {
    let mut a = App::new(Workspace::fixture()?)?;
    a.ws.fixture = false;
    key(&mut a, K::Esc)?;
    key(&mut a, K::Enter)?;
    key(&mut a, K::End)?;
    key(&mut a, K::Up)?;
    assert_eq!(a.settings_items()[a.menu], "Static checks");
    key(&mut a, K::Enter)?;
    assert_eq!(a.screen, Screen::Checks);
    let text = view(&a, 110, 27);
    for check in hydradek::checks::ALL {
        assert!(text.contains(check.name()), "{text}");
    }
    assert!(text.contains("[ ] Trust workspace"));
    key(&mut a, K::Char(' '))?;
    assert!(!a.cfg.checks.tool(0).enabled);
    key(&mut a, K::Down)?;
    key(&mut a, K::Enter)?;
    a.insert("ruff check .");
    a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
    assert_eq!(a.cfg.checks.tool(1).command, "ruff check .");
    key(&mut a, K::End)?;
    key(&mut a, K::Enter)?;
    a.save()?;
    let saved = a.ws.settings()?.checks;
    assert!(saved.trusted_roots.contains(&a.ws.root));
    assert!(!saved.trusted_roots.contains(&a.ws.root.join("other")));
    assert!(!saved.tool(0).enabled);
    assert_eq!(saved.tool(1).command, "ruff check .");
    key(&mut a, K::Home)?;
    key(&mut a, K::Down)?;
    key(&mut a, K::Char('r'))?;
    assert!(a.cfg.checks.tool(1).command.is_empty());
    key(&mut a, K::Esc)?;
    assert_eq!(a.settings_items()[a.menu], "Static checks");
    Ok(())
}
#[test]
fn helper_concurrency_defaults_and_settings_persist() -> Result<()> {
    let old: Settings = serde_json::from_str("{}")?;
    assert_eq!(old.max_helpers, 5);
    for saved in [0, 3, 8] {
        let settings: Settings = serde_json::from_value(serde_json::json!({"max_helpers": saved}))?;
        assert_eq!(settings.max_helpers, saved);
    }
    let mut a = App::new(Workspace::fixture()?)?;
    a.ws.fixture = false;
    key(&mut a, K::Esc)?;
    key(&mut a, K::Enter)?;
    key(&mut a, K::End)?;
    assert_eq!(a.settings_items()[a.menu], "Harness subtasks");
    assert!(view(&a, 98, 24).contains("Concurrent subtasks    5"));
    for _ in 0..5 {
        key(&mut a, K::Left)?;
    }
    assert_eq!(a.cfg.max_helpers, 0);
    assert!(view(&a, 98, 24).contains("Automatic subtasks    Off"));
    for _ in 0..10 {
        key(&mut a, K::Right)?;
    }
    assert_eq!(a.cfg.max_helpers, MAX_HELPERS);
    key(&mut a, K::Left)?;
    a.save()?;
    assert_eq!(a.ws.settings()?.max_helpers, MAX_HELPERS - 1);
    Ok(())
}

#[cfg(feature = "fixtures")]
mod delegation {
    use super::*;
    use std::time::{Duration, Instant};

    fn fixture() -> Result<App> {
        let mut a = App::new(Workspace::fixture()?)?;
        a.ws.fixture = false;
        a.cfg = Settings::default();
        let p = &mut a.cfg.providers[0];
        p.cli = env!("CARGO_BIN_EXE_hydradek-fixture").into();
        let mut task = Task::new("Harness", Model::default());
        task.approved.push(hydradek::secrets::key_id(p));
        task.agents.push(Agent::new("Manual", Model::default()));
        a.b = Board {
            projects: vec![Project {
                name: "Test".into(),
                tasks: vec![task],
                ..Default::default()
            }],
            ..Default::default()
        };
        for (i, route) in a.cfg.routes.iter_mut().enumerate() {
            route.name = format!("{}-model", ROLES[i].to_lowercase());
            route.effort = if i == 4 { "low" } else { "high" }.into();
        }
        Ok(a)
    }
    fn gate_fixture(mode: &str) -> Result<App> {
        use hydradek::vcs::{self, git};
        let mut a = fixture()?;
        a.cfg.max_helpers = 1;
        let dir = a.ws.task_dir(&a.b.task().unwrap().uid);
        std::fs::create_dir_all(&dir)?;
        let src = a.ws.root.join("web");
        std::fs::create_dir_all(&src)?;
        git(&src, &["init", "-b", "main"])?;
        for (key, value) in [
            ("user.name", "Test"),
            ("user.email", "x@example.invalid"),
            ("commit.gpgSign", "false"),
            ("core.hooksPath", "no-hooks"),
        ] {
            git(&src, &["config", key, value])?;
        }
        std::fs::write(src.join("main.txt"), "original")?;
        git(&src, &["add", "."])?;
        git(&src, &["commit", "-m", "base"])?;
        vcs::attach(
            &dir,
            &vcs::Catalog::from([("web".into(), src.clone())]),
            &["web".into()],
        )?;
        let cmd = format!(r#""{}" gate-test"#, env!("CARGO_BIN_EXE_hydradek-fixture"));
        a.cfg.checks = serde_json::from_value(serde_json::json!({
            "trusted_roots":[a.ws.root],
            "verification":{(a.ws.root.display().to_string()):{"mode":mode,"profiles":{(src.display().to_string()):{"command":cmd}}}}
        }))?;
        Ok(a)
    }
    #[test]
    fn gate_ignores_false_success_and_keeps_review() -> Result<()> {
        for (mode, status) in [("report", State::Done), ("required", State::Blocked)] {
            let mut a = gate_fixture(mode)?;
            send(&mut a, "gate-workflow")?;
            wait(&mut a);
            let t = a.b.task().unwrap();
            let log = t.agents[0]
                .history
                .iter()
                .map(|m| m.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                log.contains("Verification   Failed") && log.contains("Blast radius web only"),
                "{log}"
            );
            assert_eq!(t.agents[0].status, status, "{log}");
        }
        Ok(())
    }
    #[test]
    fn gate_repairs_direct_changes_on_both_clis_and_stops_changing_failures() -> Result<()> {
        for (claude, fix) in [(false, true), (true, true), (false, false)] {
            let mut a = gate_fixture("required")?;
            a.cfg.max_helpers = 0;
            a.cfg.providers[0].claude = claude;
            let task = a.b.task_mut().unwrap();
            task.approved = vec![hydradek::secrets::key_id(&a.cfg.providers[0])];
            if claude {
                task.model_override = Some(Model {
                    name: "claude-mock".into(),
                    ..Default::default()
                });
            }
            let dir = a.ws.task_dir(&task.uid);
            std::fs::write(
                dir.join("work").join(if fix {
                    "fix-on-repair"
                } else {
                    "change-on-repair"
                }),
                "",
            )?;
            send(&mut a, "gate-direct")?;
            wait(&mut a);
            let agent = a.b.agent().unwrap();
            let log = agent
                .history
                .iter()
                .map(|m| m.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            assert_eq!(
                agent.status,
                if fix { State::Done } else { State::Blocked },
                "{log}"
            );
            assert_eq!(
                log.matches("Verification   Failed").count(),
                if fix { 1 } else { 4 },
                "{log}"
            );
            assert_eq!(log.contains("Verification   Passed"), fix, "{log}");
            assert_eq!(a.b.task().unwrap().agents.len(), 2);
        }
        Ok(())
    }

    #[test]
    fn gate_missing_trust_cannot_run_tests_or_loop() -> Result<()> {
        let mut a = gate_fixture("required")?;
        a.cfg.checks.trusted_roots.clear();
        send(&mut a, "gate-workflow")?;
        wait(&mut a);
        let agent = a.b.agent().unwrap();
        assert_eq!(agent.status, State::Blocked);
        assert!(
            agent
                .history
                .last()
                .unwrap()
                .text
                .contains("Trust workspace")
        );
        Ok(())
    }
    #[test]
    fn gate_timeout_interruption_and_late_edits_cannot_pass() -> Result<()> {
        for scenario in ["timeout", "stop", "late"] {
            let mut a = gate_fixture("required")?;
            let dir = a.ws.task_dir(&a.b.task().unwrap().uid);
            let p = a.cfg.checks.verification.get_mut(&a.ws.root).unwrap();
            let profile = p.profiles.values_mut().next().unwrap();
            if scenario == "late" {
                std::fs::write(dir.join("work/late-edit"), "")?;
                profile.command = profile.command.replace("gate-test", "gate-pass");
                send(&mut a, "gate-workflow")?;
            } else {
                p.timeout_secs = if scenario == "stop" { 20 } else { 1 };
                profile.command = profile.command.replace("gate-test", "gate-slow");
                a.cfg.max_helpers = 0;
                send(&mut a, "gate-direct")?;
            }
            if scenario == "stop" {
                let start = Instant::now();
                while !dir.join("work/gate-running").is_file() {
                    a.drain();
                    assert!(start.elapsed() < Duration::from_secs(12));
                    std::thread::sleep(Duration::from_millis(20));
                }
                a.live[&a.b.agent().unwrap().id].send(hydradek::engine::Control::Stop)?;
            }
            wait(&mut a);
            let agent = a.b.agent().unwrap();
            if scenario == "stop" {
                assert_eq!(agent.status, State::Interrupted);
                assert!(a.b.task().unwrap().static_checks.is_none());
            } else {
                let log = agent.history.last().unwrap().text.as_str();
                assert_eq!(agent.status, State::Blocked, "{log}");
                assert!(
                    log.contains(if scenario == "late" {
                        "Outdated"
                    } else {
                        "timed out"
                    }),
                    "{log}"
                );
            }
        }
        Ok(())
    }
    #[test]
    fn verification_profiles_are_local_and_do_not_grant_trust() -> Result<()> {
        let mut a = gate_fixture("off")?;
        a.cfg.checks = Default::default();
        key(&mut a, K::Esc)?;
        key(&mut a, K::Enter)?;
        key(&mut a, K::End)?;
        key(&mut a, K::Up)?;
        key(&mut a, K::Enter)?;
        for _ in 0..6 {
            key(&mut a, K::Down)?;
        }
        key(&mut a, K::Char(' '))?;
        let screen = view(&a, 120, 35);
        assert!(screen.contains("Verification   Report"), "{screen}");
        key(&mut a, K::End)?;
        key(&mut a, K::Up)?;
        key(&mut a, K::Enter)?;
        a.insert("cargo test --offline");
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
        a.save()?;
        let cfg = a.ws.settings()?.checks;
        let p = cfg.policy(&a.ws.root);
        assert_eq!(p.mode, hydradek::checks::Mode::Report);
        assert_eq!(
            p.profiles[&a.ws.root.join("web")].command,
            "cargo test --offline"
        );
        assert!(cfg.trusted_roots.is_empty());
        assert!(!cfg.policy(&a.ws.root.join("web")).active());
        Ok(())
    }
    fn send(a: &mut App, prompt: &str) -> Result<()> {
        key(a, K::Enter)?;
        a.insert(prompt);
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))
    }
    fn wait(a: &mut App) {
        let start = Instant::now();
        let git_task =
            a.b.task()
                .is_some_and(|t| a.ws.task_dir(&t.uid).join("repos.json").is_file());
        while !a.live.is_empty() && a.questions.is_empty() {
            a.drain();
            assert!(
                start.elapsed() < Duration::from_secs(if git_task { 35 } else { 15 }),
                "{:?}",
                a.b.task().unwrap().agents
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn until_retry(a: &mut App, label: &str) {
        let start = Instant::now();
        while !a.b.agent().unwrap().connection.starts_with(label) {
            a.drain();
            assert!(!a.live.is_empty() && start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(view(a, 120, 32).contains(label));
        assert!(a.questions.is_empty());
    }

    fn wait_for_command(a: &mut App, needle: &str) {
        let start = Instant::now();
        loop {
            a.drain();
            let text = view(a, 140, 36);
            if text.contains(needle) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "Missing {needle}: {text}"
            );
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    #[test]
    fn slash_menu_completes_without_sending_and_keeps_arguments() -> Result<()> {
        let mut a = fixture()?;
        key(&mut a, K::Char('/'))?;
        assert!(view(&a, 120, 34).contains("/model"));
        key(&mut a, K::Down)?;
        key(&mut a, K::Enter)?;
        assert_eq!(a.form.as_ref().unwrap().input.text, "/status ");
        assert!(a.live.is_empty());
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
        assert!(a.message.contains("Context"));
        assert!(a.form.is_none() && a.live.is_empty());
        key(&mut a, K::Enter)?;
        a.insert("/pla déjà vu\n  * détail");
        key(&mut a, K::Home)?;
        a.form.as_mut().unwrap().input.cursor = 4;
        key(&mut a, K::Tab)?;
        assert_eq!(
            a.form.as_ref().unwrap().input.text,
            "/plan déjà vu\n  * détail"
        );
        key(&mut a, K::Esc)?;
        if a.form.is_some() {
            key(&mut a, K::Esc)?
        }
        key(&mut a, K::Char('n'))?;
        a.insert("/pla");
        assert!(view(&a, 100, 26).contains("/plan"));
        key(&mut a, K::Esc)?;
        assert_eq!(a.form.as_ref().unwrap().input.text, "/pla");
        assert!(!view(&a, 100, 26).contains("/plan "));
        key(&mut a, K::Esc)?;
        assert!(a.form.is_none());
        Ok(())
    }

    #[test]
    fn slash_new_task_uses_plan_instructions_without_cli_discovery_approval() -> Result<()> {
        let mut a = fixture()?;
        key(&mut a, K::Char('n'))?;
        a.insert("/plan Plan the import");
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
        wait(&mut a);
        if !a.questions.is_empty() {
            key(&mut a, K::Char('y'))?;
            wait(&mut a);
        }
        let agent = a.b.agent().unwrap();
        assert_eq!(agent.history.first().unwrap().text, "/plan Plan the import");
        assert_eq!(agent.history.last().unwrap().text, "Plan received");
        Ok(())
    }

    #[test]
    fn slash_unknown_keeps_arguments_and_never_launches_a_turn() -> Result<()> {
        let mut a = fixture()?;
        a.b.task_mut().unwrap().approved.clear();
        key(&mut a, K::Enter)?;
        a.insert("/unknown two arguments");
        let error = a
            .key(KeyEvent::new(K::Enter, KeyModifiers::ALT))
            .unwrap_err();
        assert!(error.to_string().contains("space before /"));
        assert_eq!(
            a.form.as_ref().unwrap().input.text,
            "/unknown two arguments"
        );
        assert!(a.live.is_empty() && a.b.agent().unwrap().history.is_empty());
        Ok(())
    }

    fn open_context(a: &mut App) -> Result<()> {
        key(a, K::Char('v'))?;
        if !a.b.agent().is_some_and(Agent::is_subtask) {
            key(a, K::End)?;
            key(a, K::Up)?;
            key(a, K::Up)?;
        }
        assert!(view(a, 100, 26).contains("> Context"));
        key(a, K::Enter)?;
        assert_eq!(a.screen, Screen::Context);
        Ok(())
    }

    #[test]
    fn context_compacts_only_the_selected_session_on_both_clis() -> Result<()> {
        use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
        use hydradek::selection::{Pointer, Surface};
        for claude in [false, true] {
            let mut a = fixture()?;
            a.cfg.providers[0].claude = claude;
            a.b.task_mut().unwrap().approved = vec![hydradek::secrets::key_id(&a.cfg.providers[0])];
            if claude {
                a.b.agent_mut().unwrap().thread = "other-session".into();
            }
            a.b.agent_mut().unwrap().context = ContextUsage::fixture(581);
            if claude {
                key(&mut a, K::Down)?;
                a.b.agent_mut().unwrap().manual_subtask = true;
            }
            send(&mut a, "context sample")?;
            wait(&mut a);
            assert!(a.live.is_empty());
            let before = a.b.agent().unwrap().clone();
            let stats = before.context.observed.unwrap();
            assert!(stats.prompts > 50);
            assert_eq!(stats.results, 1);
            assert_eq!(stats.tools, 18);
            assert_eq!(stats.replies, 14);
            assert_eq!(before.context.cached, Some(if claude { 30 } else { 48000 }));
            a.save()?;
            assert_eq!(a.ws.board()?.agent().unwrap().context, before.context);
            open_context(&mut a)?;
            let screen = view(&a, 100, 30);
            assert!(screen.contains(&format!("Harness / {}", before.name)));
            assert!(screen.contains("[C] Compact") && screen.contains("Tool results (1)"));
            assert!(!screen.contains("secret tool answer") && !screen.contains("ignore this"));
            if claude {
                assert!(screen.contains("90 / 200,000"));
                let mut surface = Surface::default();
                let mut term = Terminal::new(TestBackend::new(100, 30))?;
                term.draw(|f| ui::draw_surface(f, &a, &mut surface))?;
                let pos = screen
                    .chars()
                    .collect::<Vec<_>>()
                    .windows(11)
                    .position(|s| s.iter().copied().eq("[C] Compact".chars()))
                    .unwrap();
                let mouse = |kind| MouseEvent {
                    kind,
                    column: (pos % 100) as u16,
                    row: (pos / 100) as u16,
                    modifiers: KeyModifiers::NONE,
                };
                let mut ptr = Pointer::default();
                ptr.mouse(
                    mouse(MouseEventKind::Down(MouseButton::Left)),
                    &surface,
                    &mut a,
                );
                assert!(a.live.is_empty());
                ptr.mouse(
                    mouse(MouseEventKind::Up(MouseButton::Left)),
                    &surface,
                    &mut a,
                );
            } else {
                assert!(screen.contains("64,000 / 128,000") && screen.contains("50% used"));
                assert!(
                    screen.contains("48,000")
                        && screen.contains("12,000")
                        && screen.contains("4,000")
                );
                key(&mut a, K::Char('c'))?;
            }
            assert_eq!(a.screen, Screen::Home);
            assert_eq!(a.live.len(), 1);
            assert!(a.live.contains_key(&before.id));
            wait(&mut a);
            let agent = a.b.agent().unwrap();
            assert_eq!(agent.thread, before.thread);
            assert_eq!(agent.history[0].text, "context sample");
            assert_eq!(agent.history[1].text, "Context sample");
            assert!(
                agent
                    .history
                    .iter()
                    .any(|m| m.text == "Conversation compacted.")
            );
            assert_eq!(agent.status, State::Done);
            if claude {
                let leader = &a.b.task().unwrap().agents[0];
                assert_eq!(leader.thread, "other-session");
                assert_eq!(leader.context, ContextUsage::fixture(581));
                assert!(leader.history.is_empty());
            } else {
                assert_eq!(agent.context.used, None);
                assert_eq!(agent.context.observed, None);
            }
        }
        Ok(())
    }

    #[test]
    fn context_is_read_only_when_not_resumable_and_returns_to_the_right_menu() -> Result<()> {
        let mut a = fixture()?;
        open_context(&mut a)?;
        assert!(view(&a, 52, 14).contains("No saved session"));
        assert!(key(&mut a, K::Char('C')).is_err());
        key(&mut a, K::Esc)?;
        assert_eq!(a.screen, Screen::Actions);
        assert!(view(&a, 100, 26).contains("> Context  main"));
        key(&mut a, K::Esc)?;
        send(&mut a, "/context")?;
        assert_eq!(a.screen, Screen::Context);
        key(&mut a, K::Esc)?;
        assert_eq!(a.screen, Screen::Home);
        let agent = a.b.agent_mut().unwrap();
        agent.thread = "lead-session".into();
        agent.thread_provider = "old provider".into();
        agent.context = ContextUsage::fixture(29000);
        agent.post("agent", "saved history");
        open_context(&mut a)?;
        assert!(view(&a, 52, 14).contains("original connection"));
        assert!(key(&mut a, K::Char('c')).is_err());
        key(&mut a, K::End)?;
        assert!(view(&a, 52, 14).contains("saved history"));
        key(&mut a, K::Home)?;
        a.b.agent_mut().unwrap().status = State::Running;
        assert!(!view(&a, 100, 25).contains("[C] Compact"));
        assert!(key(&mut a, K::Char('c')).is_err());
        assert_eq!(a.b.agent().unwrap().history.len(), 1);
        assert!(a.live.is_empty());
        Ok(())
    }

    #[test]
    fn clear_is_only_an_alias_for_compact_even_when_claude_offers_native_clear() -> Result<()> {
        for claude in [false, true] {
            let mut a = fixture()?;
            a.cfg.providers[0].claude = claude;
            a.b.task_mut().unwrap().approved = vec![hydradek::secrets::key_id(&a.cfg.providers[0])];
            key(&mut a, K::Enter)?;
            a.insert(if claude { "/to" } else { "/pa" });
            wait_for_command(
                &mut a,
                if claude {
                    "/tools:inspect"
                } else {
                    "/parse-log"
                },
            );
            key(&mut a, K::Backspace)?;
            key(&mut a, K::Backspace)?;
            a.insert("cle");
            assert!(!view(&a, 140, 38).contains("> /clear"));
            a.insert("ar");
            assert!(a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT)).is_err());
            assert!(a.live.is_empty());
            key(&mut a, K::Esc)?;
            if a.form.is_some() {
                key(&mut a, K::Esc)?;
            }
            send(&mut a, "context sample")?;
            wait(&mut a);
            let thread = a.b.agent().unwrap().thread.clone();
            key(&mut a, K::Enter)?;
            a.insert("/cle");
            let menu = view(&a, 140, 38);
            assert!(menu.contains("/clear") && menu.contains("Alias for /compact"));
            assert!(!menu.contains("Discard this thread"));
            key(&mut a, K::Tab)?;
            assert_eq!(a.form.as_ref().unwrap().input.text, "/clear ");
            if claude {
                a.insert("retain parser")
            } else {
                a.insert("x");
                assert!(a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT)).is_err());
                key(&mut a, K::Backspace)?;
            }
            a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
            wait(&mut a);
            let agent = a.b.agent().unwrap();
            assert_eq!(agent.thread, thread);
            assert_eq!(agent.history[0].text, "context sample");
            assert!(
                agent
                    .history
                    .iter()
                    .any(|m| m.text == "Conversation compacted.")
            );
            if claude {
                assert_eq!(agent.history.last().unwrap().text, "Summary retained");
            }
        }
        Ok(())
    }

    #[test]
    fn claude_subtask_live_header_survives_alias_and_local_commands() -> Result<()> {
        let mut a = fixture()?;
        a.cfg.providers[1].cli = env!("CARGO_BIN_EXE_hydradek-fixture").into();
        a.cfg.providers[1].auto = true;
        let identity = hydradek::secrets::key_id(&a.cfg.providers[1]);
        a.cfg.routes[3].provider = 1;
        a.cfg.routes[3].name = "short-alias".into();
        let t = a.b.task_mut().unwrap();
        t.approved.push(identity);
        t.agents[0].context = ContextUsage::fixture(17000);
        t.agents[1].specialty = Some(Specialty::Reviewer);
        let finish = a.ws.task_dir(&t.uid).join("work").join("end-sample");
        key(&mut a, K::Down)?;
        send(&mut a, "live claude meters")?;
        let started = Instant::now();
        while a.weekly_percent() != Some(19) {
            a.drain();
            assert!(started.elapsed() < Duration::from_secs(5) && !a.live.is_empty());
            std::thread::sleep(Duration::from_millis(5));
        }
        let header = |a: &App| view(a, 128, 24).chars().take(128).collect::<String>();
        let s = header(&a);
        assert!(s.contains("55k/1M") && s.contains("19%"), "{s}");
        key(&mut a, K::Up)?;
        assert!(header(&a).contains("17k/128k") && a.weekly_percent().is_none());
        key(&mut a, K::Down)?;
        std::fs::write(finish, "")?;
        wait(&mut a);
        assert!(header(&a).contains("55k/1M"));
        key(&mut a, K::Enter)?;
        a.insert("/us");
        wait_for_command(&mut a, "/usage");
        key(&mut a, K::Tab)?;
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
        assert!(header(&a).contains("55k/1M"));
        wait(&mut a);
        assert!(header(&a).contains("55k/1M") && header(&a).contains("19%"));
        assert_eq!(a.b.agent().unwrap().context.cached, Some(45000));
        a.save()?;
        assert_eq!(a.ws.board()?.agent().unwrap().context.used, Some(55000));
        Ok(())
    }

    #[test]
    fn slash_codex_discovers_and_sends_a_typed_skill_then_compacts_and_reviews() -> Result<()> {
        let mut a = fixture()?;
        key(&mut a, K::Enter)?;
        a.insert("/par");
        wait_for_command(&mut a, "/parse-log");
        assert!(!view(&a, 120, 34).contains("parse-secret"));
        key(&mut a, K::Tab)?;
        a.insert("Investigate this log");
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
        wait(&mut a);
        assert_eq!(
            a.b.agent().unwrap().history.last().unwrap().text,
            "Skill invocation received"
        );
        send(&mut a, "/compact")?;
        wait(&mut a);
        let agent = a.b.agent().unwrap();
        assert_eq!(
            agent.history.last().unwrap().text,
            "Conversation compacted."
        );
        assert_eq!(agent.thread, "lead-session");
        assert_eq!(agent.context.used, None);
        send(&mut a, "/review focus on retry")?;
        wait(&mut a);
        assert_eq!(
            a.b.agent().unwrap().history.last().unwrap().text,
            "No issues in retry."
        );
        Ok(())
    }

    #[test]
    fn slash_switching_to_prepr_uses_the_reviewer_and_inserts_only_a_reference() -> Result<()> {
        let mut app = fixture()?;
        key(&mut app, K::Enter)?;
        app.form.as_mut().unwrap().kind = hydradek::app::FormKind::Feedback;
        app.insert("/par");
        wait_for_command(&mut app, "/parse-log");
        key(&mut app, K::Tab)?;
        assert_eq!(
            app.form.as_ref().unwrap().input.text,
            "Use the $parse-log skill. "
        );
        assert!(app.live.is_empty());
        Ok(())
    }

    #[test]
    fn slash_claude_native_command_and_compact_keep_session_and_instructions() -> Result<()> {
        let mut a = fixture()?;
        a.cfg.providers[0].claude = true;
        a.b.task_mut().unwrap().approved = vec![hydradek::secrets::key_id(&a.cfg.providers[0])];
        key(&mut a, K::Enter)?;
        a.insert("/to");
        wait_for_command(&mut a, "/tools:inspect");
        key(&mut a, K::Enter)?;
        a.insert("hello world");
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
        wait(&mut a);
        assert_eq!(
            a.b.agent().unwrap().history.last().unwrap().text,
            "Native Claude command received"
        );
        send(&mut a, "/compact retain parser")?;
        wait(&mut a);
        assert_eq!(
            a.b.agent().unwrap().history.last().unwrap().text,
            "Summary retained"
        );
        a.cfg.providers[0].claude = false;
        key(&mut a, K::Enter)?;
        a.insert("/tools");
        assert!(!view(&a, 120, 34).contains("> /tools:inspect"));
        assert!(a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT)).is_err());
        assert!(a.live.is_empty());
        Ok(())
    }
    #[test]
    fn live_weekly_allowance_is_shared_on_the_same_connection_only() -> Result<()> {
        for claude in [false, true] {
            let mut a = fixture()?;
            a.cfg.providers[0].claude = claude;
            a.b.task_mut().unwrap().approved = vec![hydradek::secrets::key_id(&a.cfg.providers[0])];
            send(&mut a, "weekly quota")?;
            wait(&mut a);
            let expected = if claude { 37 } else { 42 };
            assert_eq!(a.weekly_percent(), Some(expected));
            key(&mut a, K::Down)?;
            assert_eq!(a.weekly_percent(), Some(expected));
            a.b.agent_mut().unwrap().model.provider = 1;
            assert_eq!(a.weekly_percent(), None);
        }
        Ok(())
    }
    #[test]
    fn native_reconnect_is_visible_without_an_extra_turn() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "native retry")?;
        until_retry(&mut a, "Reconnecting");
        wait(&mut a);
        let agent = a.b.agent().unwrap();
        assert_eq!(agent.status, State::Done);
        assert!(agent.connection.is_empty());
        assert_eq!(agent.history.len(), 2);
        assert_eq!(agent.history[1].text, "Provider recovered");
        Ok(())
    }

    #[test]
    fn safe_reconnect_resumes_the_same_thread_once_on_both_providers() -> Result<()> {
        for claude in [false, true] {
            let mut a = fixture()?;
            a.cfg.providers[0].claude = claude;
            a.b.task_mut().unwrap().approved = vec![hydradek::secrets::key_id(&a.cfg.providers[0])];
            send(&mut a, "lose connection")?;
            until_retry(&mut a, "Retry ");
            let session = a.b.agent().unwrap().thread.clone();
            assert!(!session.is_empty());
            wait(&mut a);
            let agent = a.b.agent().unwrap();
            assert_eq!(agent.status, State::Done, "{:?}", agent.history);
            assert_eq!(agent.thread, session);
            assert!(agent.connection.is_empty());
            assert_eq!(agent.history.iter().filter(|m| m.role == "you").count(), 1);
            if claude {
                assert_eq!(agent.history.last().unwrap().text, "Reconnected to Claude");
            } else {
                assert_eq!(agent.history[1].text, "Saved partial progress");
                assert_eq!(agent.history[2].text, "Reconnected to Codex");
                assert_eq!(agent.tokens, 1200);
            }
        }
        Ok(())
    }

    #[test]
    fn steering_during_backoff_survives_and_stop_cancels_the_timer() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "lose connection")?;
        until_retry(&mut a, "Retry ");
        std::fs::write(
            a.ws.task_dir(&a.b.task().unwrap().uid)
                .join("work/wait-for-steer"),
            "",
        )?;
        send(&mut a, "steer")?;
        wait(&mut a);
        assert_eq!(
            a.b.agent().unwrap().history.last().unwrap().text,
            "Steering accepted"
        );

        let mut a = fixture()?;
        send(&mut a, "lose connection")?;
        until_retry(&mut a, "Retry ");
        a.live[&a.b.agent().unwrap().id].send(hydradek::engine::Control::Stop)?;
        wait(&mut a);
        let agent = a.b.agent().unwrap();
        assert_eq!(agent.status, State::Interrupted);
        assert_eq!(agent.history.last().unwrap().text, "Stopped");
        assert!(agent.connection.is_empty());
        Ok(())
    }

    #[test]
    fn pre_turn_rejection_keeps_prompt_and_uncertain_actions_do_not_restart() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "reject before start")?;
        wait(&mut a);
        assert_eq!(
            a.b.agent().unwrap().history.last().unwrap().text,
            "Original prompt received"
        );
        for (request, reason) in [
            ("drop during tool", "uncertain"),
            ("invalid auth", "authentication failed"),
        ] {
            let mut a = fixture()?;
            send(&mut a, request)?;
            wait(&mut a);
            let agent = a.b.agent().unwrap();
            assert_eq!(agent.status, State::Interrupted);
            assert!(agent.history.last().unwrap().text.contains(reason));
            assert!(agent.connection.is_empty());
        }
        Ok(())
    }

    fn expired_review(claude: bool) -> Result<App> {
        let mut a = fixture()?;
        if claude {
            let p = &mut a.cfg.providers[1];
            p.auto = true;
            p.cli = env!("CARGO_BIN_EXE_hydradek-fixture").into();
            a.cfg.routes[3] = Model {
                provider: 1,
                name: "claude-mock".into(),
                effort: "high".into(),
            };
            a.b.task_mut()
                .unwrap()
                .approved
                .push(hydradek::secrets::key_id(p));
        }
        std::fs::write(a.ws.home.join("needs-sign-in"), "")?;
        send(&mut a, "expire reviewer")?;
        wait(&mut a);
        let screen = view(&a, 96, 24);
        assert!(
            screen.contains("Sign in required")
                && screen.contains("Rules")
                && screen.contains("Later"),
            "{screen}"
        );
        assert!(
            screen.contains(if claude { "Claude Code" } else { "Codex" }),
            "{screen}"
        );
        assert!(a.external.is_none());
        Ok(a)
    }

    fn finish_login(a: &mut App, claude: bool) -> Result<()> {
        key(a, K::Enter)?;
        let Some(hydradek::app::External::Login(cli, kind, home)) = a.external.take() else {
            panic!()
        };
        assert_eq!(kind, claude);
        assert_eq!(cli, env!("CARGO_BIN_EXE_hydradek-fixture"));
        assert!(
            hydradek::setup::login_command(&cli, kind, &home)
                .status()?
                .success()
        );
        a.login_finished(Ok(()));
        let start = Instant::now();
        while a.background > 0 || !a.live.is_empty() {
            a.drain();
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{:?}",
                a.questions.front().map(|q| &q.request)
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    #[test]
    fn signin_retries_only_the_interrupted_reviewer_on_the_same_connection() -> Result<()> {
        for claude in [false, true] {
            let mut a = expired_review(claude)?;
            let id = a.b.task().unwrap().agents[1].id.clone();
            finish_login(&mut a, claude)?;
            assert!(a.questions.is_empty());
            let reviewers = &a.b.task().unwrap().agents;
            assert_eq!(reviewers[1].id, id);
            assert_eq!(
                reviewers[1].status,
                State::Done,
                "{:?}",
                reviewers[1].history
            );
            assert_eq!(
                reviewers[1]
                    .history
                    .iter()
                    .filter(|m| m.role == "main")
                    .count(),
                1
            );
            assert_eq!(
                reviewers[0].history.last().unwrap().text,
                "Leader received review."
            );
            assert_eq!(
                reviewers[0]
                    .history
                    .iter()
                    .filter(|m| m.role == "you")
                    .count(),
                1
            );
        }
        Ok(())
    }

    #[test]
    fn signin_failed_status_keeps_work_paused_and_repeated_rejection_stops() -> Result<()> {
        let mut a = expired_review(false)?;
        key(&mut a, K::Enter)?;
        assert!(a.external.take().is_some());
        a.login_finished(Ok(()));
        wait(&mut a);
        assert!(view(&a, 100, 24).contains("could not verify"));
        std::fs::write(a.ws.home.join("reject-again"), "")?;
        finish_login(&mut a, false)?;
        assert!(a.questions.is_empty());
        assert_eq!(a.b.task().unwrap().agents[1].status, State::Blocked);
        assert!(
            a.b.task().unwrap().agents[1]
                .history
                .last()
                .unwrap()
                .text
                .contains("No more automatic retries")
        );
        Ok(())
    }

    #[test]
    fn deferred_jobs_survive_restart_on_both_providers_and_detect_a_changed_spec() -> Result<()> {
        for (claude, change) in [(true, false), (false, false), (false, true)] {
            let mut a = expired_review(claude)?;
            key(&mut a, K::Esc)?;
            wait(&mut a);
            let task = a.b.task().unwrap();
            assert!(task.agents[1].deferred_assignment.is_some());
            if change {
                std::fs::write(a.ws.task_dir(&task.uid).join("work/spec.md"), "New goal")?;
            }
            a.cfg.setup_complete = true;
            save(&a.ws.settings_path(), &a.cfg)?;
            a.ws.save_board(&a.b)?;
            let mut b = App::new(a.ws)?;
            b.drain();
            assert!(view(&b, 96, 24).contains("Sign in required"));
            finish_login(&mut b, claude)?;
            let worker = &b.b.task().unwrap().agents[1];
            assert_eq!(
                worker.status,
                if change { State::Blocked } else { State::Done },
                "{:?}",
                worker.history
            );
            assert!(worker.deferred_assignment.is_none());
            if change {
                assert!(
                    worker
                        .history
                        .iter()
                        .any(|m| m.text.contains("Work changed while signed out"))
                );
            }
        }
        Ok(())
    }
    #[test]
    fn signin_later_releases_leader_and_retries_after_enter_on_the_same_subtask() -> Result<()> {
        let mut a = expired_review(true)?;
        key(&mut a, K::Esc)?;
        wait(&mut a);
        assert!(a.live.is_empty());
        assert_eq!(a.b.task().unwrap().agents[1].status, State::Blocked);
        assert_eq!(
            a.b.agent().unwrap().history.last().unwrap().text,
            "Waiting for account."
        );
        key(&mut a, K::Down)?;
        assert_eq!(a.b.agent().unwrap().name, "Rules");
        key(&mut a, K::Enter)?;
        assert!(view(&a, 96, 24).contains("Sign in required"));
        finish_login(&mut a, true)?;
        let task = a.b.task().unwrap();
        assert_eq!(
            task.agents[1].status,
            State::Done,
            "{:?}",
            task.agents[1].history
        );
        assert_eq!(
            task.agents[0].history.last().unwrap().text,
            "Leader received review."
        );
        Ok(())
    }

    #[test]
    fn signin_one_popup_releases_two_subtasks_on_the_same_provider() -> Result<()> {
        let mut a = fixture()?;
        std::fs::write(a.ws.home.join("needs-sign-in"), "")?;
        send(&mut a, "expire pair")?;
        let start = Instant::now();
        loop {
            a.drain();
            if a.questions.front().is_some_and(|q| {
                q.request.prompt.contains("Rules") && q.request.prompt.contains("Coverage")
            }) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(6),
                "{:?}",
                a.questions.front().map(|q| &q.request)
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(a.questions.len(), 1);
        finish_login(&mut a, false)?;
        let task = a.b.task().unwrap();
        assert_eq!(
            task.agents
                .iter()
                .filter(|agent| agent.specialty == Some(Specialty::Reviewer)
                    && agent.status == State::Done)
                .count(),
            2
        );
        assert_eq!(
            task.agents[0].history.last().unwrap().text,
            "Leader received review."
        );
        Ok(())
    }

    #[test]
    fn signin_pause_drops_a_deferred_retry() -> Result<()> {
        let mut a = expired_review(false)?;
        key(&mut a, K::Esc)?;
        wait(&mut a);
        a.b.task_mut().unwrap().paused = true;
        a.drain();
        a.b.task_mut().unwrap().paused = false;
        key(&mut a, K::Down)?;
        key(&mut a, K::Enter)?;
        assert!(
            a.questions.is_empty() && a.external.is_none() && a.form.is_some() && a.live.is_empty()
        );
        Ok(())
    }

    #[test]
    fn signin_offers_recovery_of_an_existing_blocked_claude_review() -> Result<()> {
        let mut a = fixture()?;
        let p = &mut a.cfg.providers[1];
        p.auto = true;
        p.cli = env!("CARGO_BIN_EXE_hydradek-fixture").into();
        a.cfg.setup_complete = true;
        let mut review = Agent::new(
            "Rules",
            Model {
                provider: 1,
                name: "claude-mock".into(),
                effort: "high".into(),
            },
        );
        review.specialty = Some(Specialty::Reviewer);
        review.status = State::Blocked;
        review.thread = "claude-test".into();
        review.thread_provider = hydradek::secrets::key_id(p);
        a.b.task_mut()
            .unwrap()
            .approved
            .push(review.thread_provider.clone());
        review.post("main", "Review · review after login");
        review.post(
            "agent",
            "Failed to authenticate: OAuth session expired and could not be refreshed",
        );
        a.b.task_mut().unwrap().agents.insert(1, review);
        std::fs::create_dir_all(a.ws.task_dir(&a.b.task().unwrap().uid).join("work"))?;
        std::fs::write(a.ws.home.join("needs-sign-in"), "")?;
        save(&a.ws.settings_path(), &a.cfg)?;
        a.save()?;
        let mut a = App::new(a.ws)?;
        a.drain();
        assert!(a.live.is_empty() && view(&a, 96, 24).contains("Sign in required"));
        finish_login(&mut a, true)?;
        let task = a.b.task().unwrap();
        assert_eq!(
            task.agents[1].status,
            State::Done,
            "{:?}",
            task.agents[1].history
        );
        assert_eq!(
            task.agents[0].history.last().unwrap().text,
            "Leader received review."
        );
        Ok(())
    }

    #[test]
    fn paste_to_manual_subtask_is_readable_by_lead_and_delegated_review() -> Result<()> {
        use hydradek::clipboard::Paste;
        let mut a = fixture()?;
        key(&mut a, K::Down)?;
        assert_eq!(a.b.agent().unwrap().name, "Manual");
        a.paste(Paste::Text("  check\n\timage ".into()))?;
        a.paste(Paste::Images(vec![
            b"\x89PNG\r\n\x1a\nfixture photo".to_vec(),
        ]))?;
        a.insert("  \n");
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
        wait(&mut a);
        assert_eq!(
            a.b.agent().unwrap().history.last().unwrap().text,
            "Codex verified image"
        );
        key(&mut a, K::Up)?;
        send(&mut a, "review shared photo")?;
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert_eq!(t.agents[0].status, State::Done);
        assert_eq!(t.agents[1].name, "Photo");
        assert_eq!(
            t.agents[1].history.last().unwrap().text,
            "Read shared photo"
        );
        Ok(())
    }
    #[test]
    fn fixture_batches_extra_jobs_and_preserves_manual_agents() -> Result<()> {
        let mut a = fixture()?;
        a.ws.fixture = true;
        a.cfg.max_helpers = 2;
        send(&mut a, "delegate")?;
        let start = Instant::now();
        while a.live.len() < 3 {
            a.drain();
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
        let t = a.b.task().unwrap();
        assert_eq!(t.agents.len(), 4);
        assert_eq!(t.agents[0].name, "main");
        assert_eq!(t.agents[1].name, "Checkout");
        assert_eq!(t.agents[2].name, "Retries");
        assert_eq!(t.agents[3].name, "Manual");
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert!(
            t.agents[..4]
                .iter()
                .all(|worker| worker.status == State::Done)
        );
        assert_eq!(t.agents[3].name, "Audit");
        assert_eq!(t.agents[4].name, "Manual");
        assert_eq!(t.agents[4].status, State::Idle);
        assert!(
            t.agents[0]
                .history
                .iter()
                .any(|m| m.role == "Retries" && m.text.contains("charge"))
        );
        Ok(())
    }
    #[test]
    fn real_board_scopes_parallel_helpers_and_routes_their_results() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "crew-request")?;
        key(&mut a, K::Down)?;
        assert_eq!(a.b.agent().unwrap().name, "Manual");
        wait(&mut a);
        assert!(a.live.is_empty() && a.questions.is_empty());
        assert_eq!(a.b.agent().unwrap().name, "Manual");
        let t = a.b.task().unwrap();
        assert_eq!(
            t.agents.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            ["main", "Probe", "Probe2", "Reviewer", "Manual"]
        );
        for (a, model) in t.agents.iter().zip([
            "leader-model",
            "coder-model",
            "tester-model",
            "reviewer-model",
        ]) {
            assert_eq!(a.status, State::Done, "{:?}", a.history);
            assert_eq!(a.model.name, model);
            assert_eq!(a.tokens, 1200);
            assert!(
                a.history
                    .iter()
                    .all(|m| !m.text.contains("HYDRADEK_SPECIALIST"))
            );
        }
        assert_eq!(t.agents[2].model.effort, "low");
        assert_eq!(
            t.agents[0].history.last().unwrap().text,
            "Lead verified crew"
        );
        assert_eq!(
            t.agents[2].history.last().unwrap().text,
            "Tests passed\nVerdict: READY"
        );
        assert!(view(&a, 140, 30).contains("Probe2 tester-model low"));
        let saved: Task = serde_json::from_str(&serde_json::to_string(t)?)?;
        assert_eq!(saved.agents[2].specialty, Some(Specialty::Tester));
        assert_eq!(a.b.template().task().unwrap().agents.len(), 2);
        a.b.task_mut().unwrap().selected = 0;
        send(&mut a, "crew-request")?;
        wait(&mut a);
        assert_eq!(a.b.task().unwrap().agents.len(), 5);
        assert_eq!(a.b.task().unwrap().agents[1].id, saved.agents[1].id);
        Ok(())
    }
    #[test]
    fn one_slot_allows_fix_retest_and_review_before_separate_deployment_question() -> Result<()> {
        let mut a = fixture()?;
        a.cfg.max_helpers = 1;
        send(&mut a, "retry-until-verified")?;
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert_eq!(t.agents.len(), 5, "{:?}", t.agents);
        for worker in &t.agents[1..4] {
            assert_eq!(worker.status, State::Done, "{:?}", worker.history);
            assert_eq!(
                worker.history.iter().filter(|m| m.role == "main").count(),
                2
            );
        }
        assert_eq!(
            t.agents[0].status,
            State::Waiting,
            "{:?}",
            t.agents[0].history
        );
        assert_eq!(a.questions.len(), 1);
        assert!(
            t.agents[0]
                .history
                .last()
                .unwrap()
                .text
                .contains("Deploy the parser update to staging?")
        );
        Ok(())
    }
    #[test]
    fn actions_focus_selected_subtask_without_changing_the_task() -> Result<()> {
        let mut a = fixture()?;
        a.b.task_mut().unwrap().agents[1].manual_subtask = true;
        key(&mut a, K::Down)?;
        key(&mut a, K::Char('v'))?;
        for (w, h) in [(120, 30), (62, 16)] {
            let screen = view(&a, w, h);
            assert!(
                screen.contains("Project")
                    && screen.contains("Task  Harness")
                    && screen.contains("Sub-task  Manual")
                    && screen.contains("> Context  Manual"),
                "{screen}"
            );
        }
        key(&mut a, K::Enter)?;
        key(&mut a, K::Esc)?;
        assert!(view(&a, 120, 30).contains("> Context  Manual"));
        key(&mut a, K::Down)?;
        key(&mut a, K::Enter)?;
        assert!(view(&a, 120, 30).contains("Edit subtask"));
        assert!(!a.b.task().unwrap().paused);
        Ok(())
    }
    #[test]
    fn regular_leader_proposals_wait_for_approval_on_both_providers() -> Result<()> {
        for claude in [false, true] {
            let mut a = fixture()?;
            a.cfg.providers[0].claude = claude;
            let task = a.b.task_mut().unwrap();
            task.approved = vec![hydradek::secrets::key_id(&a.cfg.providers[0])];
            for choice in ['n', 'y'] {
                send(&mut a, "inspect layout")?;
                wait(&mut a);
                let screen = view(&a, 120, 32);
                assert!(screen.contains("Align the fields"), "{screen}");
                assert!(!screen.contains("Switch this task"));
                assert_eq!(a.questions.len(), 1);
                assert!(a.questions[0].request.approval);
                assert_eq!(a.b.agent().unwrap().status, State::Waiting);
                assert_eq!(a.b.task().unwrap().agents.len(), 2);
                key(&mut a, K::Char(choice))?;
                wait(&mut a);
                assert!(a.questions.is_empty() && a.live.is_empty());
                assert_eq!(a.b.task().unwrap().research_only, None);
                let lead = a.b.agent().unwrap();
                assert_eq!(lead.status, State::Done);
                assert!(
                    !lead
                        .history
                        .iter()
                        .any(|m| m.text.contains("HYDRADEK_IMPLEMENT"))
                );
                assert_eq!(
                    lead.history
                        .iter()
                        .filter(|m| m.text == "Resumed approved change")
                        .count(),
                    usize::from(choice == 'y')
                );
            }
        }
        Ok(())
    }
    #[test]
    fn recovered_proposal_needs_a_fresh_decision_before_resuming() -> Result<()> {
        for choice in [K::Char('n'), K::Esc, K::Char('y')] {
            let mut a = fixture()?;
            let task = a.b.task_mut().unwrap();
            let lead = &mut task.agents[0];
            lead.status = State::Done;
            lead.thread = "lead-session".into();
            lead.thread_provider = hydradek::secrets::key_id(&a.cfg.providers[0]);
            lead.post("agent", "I’ll compare the layout.");
            lead.post("agent", "HYDRADEK_IMPLEMENT Align the fields");
            let manual = &mut task.agents[1];
            manual.status = State::Done;
            manual.post("agent", "HYDRADEK_IMPLEMENT Ignore this");
            save(&a.ws.settings_path(), &a.cfg)?;
            a.save()?;
            let mut a = App::new(a.ws)?;
            assert!(a.live.is_empty());
            assert_eq!(a.questions.len(), 1);
            let screen = view(&a, 120, 32);
            for label in [
                "Approval requested",
                "Harness",
                "Align the fields",
                "[Y] Yes",
                "[N] No",
            ] {
                assert!(screen.contains(label), "{screen}");
            }
            assert_eq!(a.b.agent().unwrap().status, State::Waiting);
            key(&mut a, choice)?;
            wait(&mut a);
            assert!(a.questions.is_empty() && a.live.is_empty());
            assert_eq!(a.b.agent().unwrap().status, State::Done);
            let last = a.b.agent().unwrap().history.last().unwrap();
            assert_eq!(
                last.text,
                if choice == K::Char('y') {
                    "Resumed approved change"
                } else {
                    "Change declined. No implementation started."
                }
            );
            a.save()?;
            let a = App::new(a.ws)?;
            assert!(a.questions.is_empty() && a.live.is_empty());
        }
        Ok(())
    }
    #[test]
    fn decisions_survive_progress_blocks_and_provider_result_envelopes() -> Result<()> {
        for (claude, prompt) in [
            (true, "question in result"),
            (true, "question in blocks"),
            (false, "question in result"),
            (false, "colon decision"),
            (true, "proposal in result"),
        ] {
            let mut a = fixture()?;
            a.cfg.providers[0].claude = claude;
            a.b.task_mut().unwrap().approved = vec![hydradek::secrets::key_id(&a.cfg.providers[0])];
            send(&mut a, prompt)?;
            wait(&mut a);
            let agent = a.b.agent().unwrap();
            assert_eq!(agent.status, State::Waiting, "{prompt} {:?}", agent.history);
            assert_eq!(a.questions.len(), 1);
            let request = &a.questions[0].request;
            if prompt == "proposal in result" {
                assert!(request.approval && request.prompt.contains("Align the fields"));
                key(&mut a, K::Char('n'))?;
                wait(&mut a);
            } else {
                assert_eq!(request.prompt, "Which layout?");
                assert_eq!(request.options, ["Narrow", "Wide"]);
                assert_eq!(
                    agent
                        .history
                        .iter()
                        .filter(|m| m.text.contains("Which layout?"))
                        .count(),
                    1
                );
            }
        }
        Ok(())
    }
    #[test]
    fn incomplete_or_unhandled_requests_never_mean_success() -> Result<()> {
        for prompt in [
            "empty decision",
            "commentary only",
            "empty native",
            "unexpected request",
            "orphan push",
            "superseded proposal",
        ] {
            let mut a = fixture()?;
            send(&mut a, prompt)?;
            wait(&mut a);
            let agent = a.b.agent().unwrap();
            assert_eq!(
                agent.status,
                State::Interrupted,
                "{prompt} {:?}",
                agent.history
            );
            assert!(a.questions.is_empty() && a.live.is_empty());
            assert_eq!(agent.history.last().unwrap().role, "system");
        }
        Ok(())
    }
    #[test]
    fn follow_up_after_final_answer_runs_once_without_echo() -> Result<()> {
        for claude in [false, true] {
            let mut a = fixture()?;
            a.cfg.providers[0].claude = claude;
            a.b.task_mut().unwrap().approved = vec![hydradek::secrets::key_id(&a.cfg.providers[0])];
            let work = a.ws.task_dir(&a.b.task().unwrap().uid).join("work");
            std::fs::create_dir_all(&work)?;
            std::fs::write(work.join("pause-suite"), "")?;
            send(&mut a, "late delivery")?;
            wait_for_command(&mut a, "Closed.");
            send(&mut a, "new direction after final")?;
            std::fs::write(work.join("finish-suite"), "")?;
            wait(&mut a);
            let agent = a.b.agent().unwrap();
            assert_eq!(agent.status, State::Done, "{:?}", agent.history);
            for text in ["new direction after final", "Received late direction."] {
                assert_eq!(
                    agent.history.iter().filter(|m| m.text == text).count(),
                    1,
                    "{:?}",
                    agent.history
                );
            }
        }
        Ok(())
    }
    #[test]
    fn unsupported_claude_prompt_is_visible_and_cannot_wait_forever() -> Result<()> {
        let mut a = fixture()?;
        a.cfg.providers[0].claude = true;
        a.b.task_mut().unwrap().approved = vec![hydradek::secrets::key_id(&a.cfg.providers[0])];
        send(&mut a, "unsupported claude control")?;
        wait(&mut a);
        assert_eq!(a.b.agent().unwrap().status, State::Interrupted);
        assert!(
            a.b.agent()
                .unwrap()
                .history
                .last()
                .unwrap()
                .text
                .contains("No approval given")
        );
        Ok(())
    }
    #[test]
    fn empty_implementation_proposal_is_visible_and_cannot_be_approved() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "empty proposal")?;
        wait(&mut a);
        assert!(a.questions.is_empty());
        assert_eq!(a.b.agent().unwrap().status, State::Interrupted);
        assert!(
            a.b.agent()
                .unwrap()
                .history
                .last()
                .unwrap()
                .text
                .contains("empty proposal")
        );
        Ok(())
    }
    #[test]
    fn research_guards_first_implementation_on_both_providers() -> Result<()> {
        for claude in [false, true] {
            let mut a = fixture()?;
            a.cfg.providers[0].claude = claude;
            let task = a.b.task_mut().unwrap();
            task.title = "Research Video Editing LLM".into();
            task.approved = vec![hydradek::secrets::key_id(&a.cfg.providers[0])];
            if !claude {
                send(&mut a, "we can add a panel, idea only")?;
                wait(&mut a);
                assert!(a.questions.is_empty() && a.b.task().unwrap().research());
            }
            for choice in ['n', 'y'] {
                send(&mut a, "propose worker")?;
                wait(&mut a);
                let screen = view(&a, 120, 32);
                assert!(
                    screen.contains("Switch this task")
                        && screen.contains("Add the proposed panel"),
                    "{screen}"
                );
                assert_eq!(a.b.task().unwrap().agents.len(), 2);
                assert!(a.b.task().unwrap().research());
                key(&mut a, K::Char(choice))?;
                wait(&mut a);
                assert_eq!(a.b.task().unwrap().research(), choice == 'n');
                assert!(a.questions.is_empty());
            }
            let saved: Task = serde_json::from_value(serde_json::to_value(a.b.task().unwrap())?)?;
            assert!(!saved.research());
        }
        Ok(())
    }
    #[test]
    fn research_stop_interrupts_workers_before_the_next_handoff() -> Result<()> {
        let mut a = gate_fixture("off")?;
        a.cfg.max_helpers = 2;
        let work = a.ws.task_dir(&a.b.task().unwrap().uid).join("work");
        send(&mut a, "flow-parallel")?;
        let start = Instant::now();
        while !work.join("coder-waiting").exists() {
            a.drain();
            assert!(!a.live.is_empty() && start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
        send(
            &mut a,
            "stop i didnt ask to implement, we are doing research here",
        )?;
        wait(&mut a);
        assert!(a.live.is_empty() && a.b.task().unwrap().research());
        assert!(
            !work.join("production-ready").exists() && !work.join("web/test_widget.txt").exists()
        );
        assert_eq!(
            std::fs::read_to_string(work.join("web/main.txt"))?,
            "original"
        );
        Ok(())
    }
    #[test]
    fn live_leader_and_independent_test_design_overlap_production() -> Result<()> {
        for (message, reply, claude) in [
            ("Status?", "Active subtasks", false),
            ("Only docs now", "Will adjust at handoff.", false),
            ("Status?", "Active subtasks", true),
        ] {
            let mut a = gate_fixture("off")?;
            a.cfg.max_helpers = 2;
            if claude {
                a.cfg.providers[0].claude = true;
                a.b.task_mut().unwrap().approved =
                    vec![hydradek::secrets::key_id(&a.cfg.providers[0])];
            }
            let work = a.ws.task_dir(&a.b.task().unwrap().uid).join("work");
            send(&mut a, "flow-parallel")?;
            let start = Instant::now();
            while !work.join("coder-waiting").exists() || !work.join("draft-ready").exists() {
                a.drain();
                assert!(
                    !a.live.is_empty() && start.elapsed() < Duration::from_secs(7),
                    "{:?}",
                    a.b.task().unwrap().agents
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(
                !work.join("web/test_widget.txt").exists(),
                "Test draft leaked into the task branch"
            );
            send(&mut a, message)?;
            while !a.b.task().unwrap().agents[0]
                .history
                .iter()
                .any(|m| m.text.starts_with(reply))
            {
                a.drain();
                assert!(
                    !a.live.is_empty() && start.elapsed() < Duration::from_secs(8),
                    "{:?}",
                    a.b.task().unwrap().agents
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(!work.join("production-ready").exists());
            std::fs::write(work.join("release-coder"), "")?;
            wait(&mut a);
            let t = a.b.task().unwrap();
            let lead = &t.agents[0];
            assert_eq!(lead.status, State::Done, "{:?}", t.agents);
            if message == "Status?" {
                assert!(
                    lead.history
                        .iter()
                        .any(|m| m.role == "system" && m.text.starts_with("Scope Normal"))
                );
                assert!(work.join("regression").exists(), "{:?}", t.agents);
                assert_eq!(
                    lead.history.last().unwrap().text,
                    "Complete. Optional rename deferred."
                );
                assert_eq!(
                    t.agents
                        .iter()
                        .filter(|a| a.specialty == Some(Specialty::Tester))
                        .count(),
                    1
                );
                let coder = t
                    .agents
                    .iter()
                    .find(|a| a.specialty == Some(Specialty::Coder))
                    .unwrap();
                assert_eq!(coder.history.iter().filter(|m| m.role == "main").count(), 1);
            } else {
                assert_eq!(lead.history.last().unwrap().text, "Replanned.");
                assert!(!work.join("tested").exists());
            }
        }
        Ok(())
    }
    #[test]
    fn focused_results_wait_for_review_and_required_regression() -> Result<()> {
        for stale in [false, true] {
            let mut a = gate_fixture("required")?;
            a.cfg.max_helpers = 2;
            let work = a.ws.task_dir(&a.b.task().unwrap().uid).join("work");
            for flag in [
                "release-coder",
                "run-profile",
                if stale { "late-edit" } else { "need-repair" },
            ] {
                std::fs::write(work.join(flag), "")?;
            }
            send(&mut a, "flow-parallel")?;
            wait(&mut a);
            let t = a.b.task().unwrap();
            let lead = &t.agents[0];
            assert!(work.join("reviewed").exists(), "{:?}", t.agents);
            assert_eq!(
                lead.status,
                if stale { State::Blocked } else { State::Done },
                "{:?}",
                t.agents
            );
            assert_eq!(work.join("regression").exists(), !stale);
            assert_eq!(work.join("incremental").exists(), !stale);
        }
        Ok(())
    }
    #[test]
    fn verifier_follows_the_spec_and_review_reconciles_parallel_results() -> Result<()> {
        for missing in [false, true] {
            let mut a = gate_fixture("off")?;
            a.cfg.max_helpers = 3;
            let work = a.ws.task_dir(&a.b.task().unwrap().uid).join("work");
            for path in ["release-coder", "follow-up", "exercise-ui"] {
                std::fs::write(work.join(path), "")?;
            }
            if missing {
                for path in ["no-window", "audit-block"] {
                    std::fs::write(work.join(path), "")?;
                }
            }
            send(&mut a, "flow-parallel")?;
            wait(&mut a);
            let t = a.b.task().unwrap();
            assert_eq!(
                t.agents[0].status,
                if missing { State::Blocked } else { State::Done },
                "{:?}",
                t.agents[0].history
            );
            for path in ["early-read", "tested", "verified-ui", "reviewed"] {
                assert!(work.join(path).exists(), "{path}");
            }
            let worker = t
                .agents
                .iter()
                .find(|a| a.specialty == Some(Specialty::Verifier))
                .unwrap();
            assert_eq!(worker.model.name, "verifier-model");
            assert!(worker.retired);
        }
        Ok(())
    }
    #[test]
    fn missing_or_negative_evidence_survives_restart_and_regression() -> Result<()> {
        for flag in [
            "report-block",
            "fault-tester",
            "explicit-block",
            "ambiguous",
            "late-edit",
        ] {
            let mut a = gate_fixture("off")?;
            a.cfg.max_helpers = 3;
            let work = a.ws.task_dir(&a.b.task().unwrap().uid).join("work");
            for path in ["follow-up", "release-coder", "audit-block", flag] {
                std::fs::write(work.join(path), "")?;
            }
            send(&mut a, "flow-parallel")?;
            wait(&mut a);
            assert_eq!(a.b.agent().unwrap().status, State::Blocked, "{flag}");
            a.ws.save_board(&a.b)?;
            a.b = a.ws.board()?;
            send(&mut a, "deploy without marker audit")?;
            wait(&mut a);
            let agent = a.b.agent().unwrap();
            assert_eq!(agent.status, State::Blocked, "{flag} {:?}", agent.history);
            assert!(
                agent
                    .history
                    .iter()
                    .any(|m| m.text.contains("Independent verification incomplete")),
                "{flag} {:?}",
                agent.history
            );
            assert!(!work.join("regression").exists() && a.questions.is_empty());
        }
        Ok(())
    }
    #[test]
    fn mixed_request_keeps_the_only_slot_for_foreground_work() -> Result<()> {
        let mut a = fixture()?;
        a.cfg.max_helpers = 1;
        send(&mut a, "mixed-one-slot")?;
        wait(&mut a);
        let history = &a.b.agent().unwrap().history;
        let tester = history
            .iter()
            .position(|m| m.text.contains("check code"))
            .unwrap();
        let watcher = history
            .iter()
            .position(|m| m.text.contains("Quick is monitoring"))
            .unwrap();
        assert!(tester < watcher);
        assert!(a.live.is_empty());
        Ok(())
    }
    #[test]
    fn busy_slot_queues_once_and_cancel_cannot_launch_late() -> Result<()> {
        for cancel in [false, true] {
            let mut a = fixture()?;
            a.cfg.max_helpers = 1;
            let mut watch = Agent::new("Held", Model::default());
            watch.specialty = Some(Specialty::Watcher);
            watch.status = State::Running;
            let id = watch.id.clone();
            a.b.task_mut().unwrap().agents.push(watch);
            let (tx, _rx) = std::sync::mpsc::channel();
            a.live.insert(id.clone(), tx);
            send(&mut a, "delegate")?;
            until_retry(&mut a, "Queued for slot");
            let leader = a.b.agent().unwrap().id.clone();
            if cancel {
                a.live[&leader].send(hydradek::engine::Control::Stop)?;
                let began = Instant::now();
                while a.live.contains_key(&leader) {
                    a.drain();
                    assert!(began.elapsed() < Duration::from_secs(5));
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            a.live.remove(&id);
            a.b.task_mut()
                .unwrap()
                .agents
                .iter_mut()
                .find(|a| a.id == id)
                .unwrap()
                .status = State::Done;
            a.drain();
            wait(&mut a);
            let launched =
                a.b.task()
                    .unwrap()
                    .agents
                    .iter()
                    .filter(|worker| worker.specialty == Some(Specialty::Tester))
                    .count();
            assert_eq!(launched, usize::from(!cancel));
            assert!(a.live.is_empty());
        }
        Ok(())
    }
    #[test]
    fn verifier_effort_and_provider_consent_use_verification_not_monitoring() -> Result<()> {
        let mut a = fixture()?;
        a.b.task_mut().unwrap().approved.clear();
        let agent = &mut a.b.task_mut().unwrap().agents[1];
        agent.specialty = Some(Specialty::Verifier);
        agent.manual_subtask = true;
        a.b.task_mut().unwrap().selected = 1;
        send(&mut a, "/effort")?;
        assert_eq!(a.screen, Screen::Models);
        assert_eq!(a.menu, 5);
        assert!(matches!(a.model_target, ModelTarget::Route(6)));
        key(&mut a, K::Esc)?;
        send(&mut a, "inspect the integrated result")?;
        wait(&mut a);
        let screen = view(&a, 110, 34);
        assert!(
            screen.contains("verify the integrated behavior")
                && !screen.contains("monitor this task"),
            "{screen}"
        );
        key(&mut a, K::Char('n'))?;
        wait(&mut a);
        assert!(a.live.is_empty());
        Ok(())
    }
    #[test]
    fn model_rows_follow_workflow_without_reindexing_saved_choices() -> Result<()> {
        let mut a = fixture()?;
        let original = a.cfg.routes.clone();
        a.cfg.providers[0].models = vec!["model-a".into(), "model-b".into()];
        let order = [
            None,
            Some(Specialty::Planner),
            Some(Specialty::Coder),
            Some(Specialty::Tester),
            Some(Specialty::Verifier),
            Some(Specialty::Reviewer),
            Some(Specialty::Watcher),
        ];
        for (pos, specialty) in order.into_iter().enumerate() {
            let index = specialty.map_or(0, |s| s as usize);
            a.b.agent_mut().unwrap().specialty = specialty;
            key(&mut a, K::Char('m'))?;
            assert_eq!(a.menu, pos + 1);
            assert!(matches!(a.model_target,ModelTarget::Route(i) if i==index));
            let screen = view(&a, 118, 26);
            assert!(
                screen.contains(&format!("> {}", ROLES[index]))
                    && screen.contains(&original[index].name),
                "{screen}"
            );
            assert!(
                screen.contains("Research, spec.md")
                    && screen.contains("PrePR and PR drafts")
                    && screen.contains("Background monitoring")
            );
            assert!(view(&a, 60, 15).contains(&format!("> {}", ROLES[index])));
            key(&mut a, K::Enter)?;
            key(&mut a, K::End)?;
            key(&mut a, K::Enter)?;
            assert_eq!(a.menu, pos + 1);
            assert_eq!(a.cfg.routes[index].name, "model-b");
            key(&mut a, K::Right)?;
            assert_eq!(a.menu, pos + 1);
            a.save()?;
            let settings = a.ws.settings()?;
            assert_eq!(settings.routes, a.cfg.routes);
            for (slot, prior) in original.iter().enumerate() {
                if slot != index {
                    assert_eq!(&settings.routes[slot], prior)
                }
            }
            a.cfg.routes = original.clone();
            key(&mut a, K::Esc)?;
        }
        let agent = a.b.agent_mut().unwrap();
        agent.specialty = None;
        agent.reviewer = true;
        key(&mut a, K::Char('m'))?;
        assert_eq!(a.menu, 6);
        assert!(view(&a, 72, 22).contains("Code review, PrePR and PR drafts"));
        Ok(())
    }

    #[test]
    fn changing_six_route_settings_preserves_every_choice() -> Result<()> {
        let mut a = fixture()?;
        let mut old = serde_json::to_value(&a.cfg)?;
        old["routes"].as_array_mut().unwrap().pop();
        let upgraded: Settings = serde_json::from_value(old)?;
        assert_eq!(upgraded.routes[..6], a.cfg.routes[..6]);
        assert!(upgraded.routes[6] == upgraded.routes[4]);
        a.cfg = upgraded;
        key(&mut a, K::Char('m'))?;
        for _ in 0..8 {
            key(&mut a, K::Down)?;
        }
        assert_eq!(a.menu, 7);
        assert!(view(&a, 110, 30).contains("Verifier"));
        Ok(())
    }
    #[test]
    fn draft_supersedes_only_its_own_question_and_can_still_cancel() -> Result<()> {
        use hydradek::app::{Choice, Decision};
        for prompt in ["report-question", "native input now"] {
            let mut a = fixture()?;
            send(&mut a, prompt)?;
            key(&mut a, K::Enter)?;
            a.insert("already chose");
            wait(&mut a);
            assert_eq!(a.questions.len(), 1);
            assert!(!view(&a, 100, 35).contains("Needs input"));
            a.questions.push_front(Choice {
                request: hydradek::request::Request::from_text("Another task?"),
                kind: Decision::Reply(a.b.task().unwrap().agents[1].id.clone()),
            });
            a.insert(" local");
            a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
            assert_eq!(a.questions.len(), 1);
            assert_eq!(a.questions[0].request.prompt, "Another task?");
            key(&mut a, K::Esc)?;
            wait(&mut a);
            let agent = a.b.agent().unwrap();
            assert_eq!(agent.status, State::Done, "{:?}", agent.history);
            assert!(a.questions.is_empty());
            assert_eq!(agent.history.last().unwrap().text, "Local selected.");
            assert_eq!(
                agent
                    .history
                    .iter()
                    .filter(|m| m.text == "already chose local")
                    .count(),
                1
            );
        }
        let mut a = fixture()?;
        send(&mut a, "ask for approval")?;
        key(&mut a, K::Enter)?;
        a.insert("unfinished");
        wait(&mut a);
        key(&mut a, K::Esc)?;
        assert!(view(&a, 100, 35).contains("Approval requested"));
        key(&mut a, K::Char('n'))?;
        wait(&mut a);
        assert_eq!(
            a.b.agent().unwrap().history.last().unwrap().text,
            "Denied command"
        );
        Ok(())
    }

    #[test]
    fn draft_can_lead_to_a_fresh_approval_but_never_reuses_the_first_answer() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "ask for approval")?;
        key(&mut a, K::Enter)?;
        a.insert("still need approval");
        wait(&mut a);
        let ticket = a.questions[0].request.ticket.clone();
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
        assert!(a.questions.is_empty());
        wait(&mut a);
        assert_ne!(a.questions[0].request.ticket, ticket);
        assert!(a.questions[0].request.approval);
        a.live[&a.b.agent().unwrap().id].send(hydradek::engine::Control::Answer(
            ticket,
            Some(0),
            "Yes".into(),
        ))?;
        key(&mut a, K::Char('n'))?;
        wait(&mut a);
        let agent = a.b.agent().unwrap();
        assert_eq!(agent.status, State::Done);
        assert_eq!(agent.history.last().unwrap().text, "Denied command");
        Ok(())
    }

    #[test]
    fn draft_sent_between_final_question_and_turn_end_reaches_the_next_turn() -> Result<()> {
        let mut a = fixture()?;
        let work = a.ws.task_dir(&a.b.task().unwrap().uid).join("work");
        std::fs::create_dir_all(&work)?;
        std::fs::write(work.join("pause-suite"), "")?;
        send(&mut a, "pause after report-question")?;
        key(&mut a, K::Enter)?;
        a.insert("already chose local");
        let start = Instant::now();
        while !a
            .b
            .agent()
            .unwrap()
            .history
            .iter()
            .any(|m| m.text.contains("How should I create"))
        {
            a.drain();
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(a.questions.is_empty());
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
        std::fs::write(work.join("finish-suite"), "")?;
        wait(&mut a);
        let agent = a.b.agent().unwrap();
        assert_eq!(agent.status, State::Done, "{:?}", agent.history);
        assert!(a.questions.is_empty());
        assert_eq!(agent.history.last().unwrap().text, "Local selected.");
        Ok(())
    }

    #[test]
    fn draft_before_connection_approval_preserves_both_instructions() -> Result<()> {
        let mut a = fixture()?;
        a.b.task_mut().unwrap().approved.clear();
        send(&mut a, "review the first example")?;
        key(&mut a, K::Enter)?;
        a.insert("use the second example");
        wait(&mut a);
        let first = a.questions[0].request.ticket.clone();
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
        wait(&mut a);
        assert_ne!(a.questions[0].request.ticket, first);
        assert!(a.questions[0].request.approval);
        assert!(a.b.agent().unwrap().thread.is_empty());
        assert!(a.b.task().unwrap().approved.is_empty());
        key(&mut a, K::Char('y'))?;
        wait(&mut a);
        let history = &a.b.agent().unwrap().history;
        assert_eq!(history.last().unwrap().text, "Both messages received.");
        assert_eq!(history.iter().filter(|m| m.role == "you").count(), 2);
        Ok(())
    }

    #[test]
    fn draft_preserves_attachments_across_live_approval() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "ask for approval")?;
        key(&mut a, K::Enter)?;
        a.insert("see revised icon ");
        wait(&mut a);
        a.paste(hydradek::clipboard::Paste::Images(vec![
            b"\x89PNG\r\n\x1a\nicon".to_vec(),
        ]))?;
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
        wait(&mut a);
        let agent = a.b.agent().unwrap();
        assert_eq!(agent.status, State::Done, "{:?}", agent.history);
        assert_eq!(agent.history.last().unwrap().text, "Revised icon received.");
        let draft = agent.history.iter().find(|m| !m.images.is_empty()).unwrap();
        assert_eq!(draft.text, "see revised icon [Image #1]");
        assert_eq!(draft.images[0].start, "see revised icon ".len());
        Ok(())
    }

    #[test]
    fn lost_native_approval_cannot_be_reopened_as_an_answer() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "ask for approval")?;
        wait(&mut a);
        assert!(a.questions[0].request.approval);
        a.ws.save_board(&a.b)?;
        let saved = a.ws.board()?;
        key(&mut a, K::Char('n'))?;
        wait(&mut a);
        a.ws.save_board(&saved)?;
        let b = App::new(a.ws)?;
        assert!(b.questions.is_empty() && b.live.is_empty());
        assert_eq!(b.b.agent().unwrap().status, State::Interrupted);
        Ok(())
    }
    fn small_change(mode: &str, old_work: bool, expand: bool) -> Result<(App, std::path::PathBuf)> {
        let mut a = gate_fixture(mode)?;
        a.cfg.max_helpers = 2;
        let work = a.ws.task_dir(&a.b.task().unwrap().uid).join("work");
        if old_work {
            std::fs::write(work.join("web/main.txt"), "earlier header")?;
            for n in 1..=66 {
                std::fs::write(work.join(format!("web/old-{n}.txt")), "older work")?;
            }
        }
        if expand {
            std::fs::write(work.join("wide-impact"), "")?;
        }
        for flag in ["follow-up", "release-coder"] {
            std::fs::write(work.join(flag), "")?;
        }
        if mode != "off" {
            std::fs::write(work.join("run-profile"), "")?;
        }
        if mode == "required" {
            std::fs::write(work.join("required-suite"), "")?;
        }
        send(&mut a, "flow-parallel")?;
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert_eq!(t.agents[0].status, State::Done, "{:?}", t.agents);
        assert!(
            work.join("tested").exists() && work.join("reviewed").exists(),
            "{:?}",
            t.agents
        );
        assert_eq!(
            work.join("regression").exists(),
            mode == "required" || expand
        );
        Ok((a, work))
    }
    fn start_submit(a: &mut App) -> Result<()> {
        if a.screen != Screen::Review {
            key(a, K::Char('r'))?;
            let start = Instant::now();
            while a.background > 0 {
                a.drain();
                assert!(start.elapsed() < Duration::from_secs(10), "{}", a.message);
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        assert_eq!(a.screen, Screen::Review, "{}", a.message);
        a.key(KeyEvent::new(K::Char('s'), KeyModifiers::CONTROL))
    }
    fn open_submit(a: &mut App) -> Result<()> {
        start_submit(a)?;
        wait(a);
        assert!(
            a.shipping.is_some(),
            "{} {:?}",
            a.message,
            a.b.task().unwrap().agents[0].history
        );
        Ok(())
    }
    #[test]
    fn small_follow_up_is_independent_and_defers_only_optional_suites() -> Result<()> {
        for mode in ["off", "report", "required"] {
            let (mut a, work) = small_change(mode, true, false)?;
            a.ws.save_board(&a.b)?;
            a.b = a.ws.board()?;
            open_submit(&mut a)?;
            assert!(work.join("regression").exists(), "{}", view(&a, 120, 34));
            if mode != "required" {
                assert!(
                    view(&a, 120, 34).contains("Full regression   Passed"),
                    "{}",
                    view(&a, 120, 34)
                );
                key(&mut a, K::Esc)?;
                open_submit(&mut a)?;
                if mode == "off" {
                    assert_eq!(std::fs::read_to_string(work.join("runs"))?, "x");
                }
            }
        }
        Ok(())
    }
    #[test]
    fn deployment_requests_a_fresh_regression_when_the_candidate_changes() -> Result<()> {
        let (mut a, work) = small_change("off", false, false)?;
        for (edit, expected) in [(false, "x"), (false, "x"), (true, "xx")] {
            if edit {
                std::fs::write(work.join("web/main.txt"), "new candidate")?;
            }
            send(&mut a, "flow-deploy")?;
            wait(&mut a);
            assert_eq!(
                a.b.task().unwrap().agents[0].history.last().unwrap().text,
                "Ready for approval."
            );
            assert_eq!(std::fs::read_to_string(work.join("runs"))?, expected);
            assert_eq!(work.join("rechecked").exists(), edit);
        }
        Ok(())
    }
    #[test]
    fn steering_during_release_returns_to_the_leader_with_attachments() -> Result<()> {
        use hydradek::clipboard::Paste;
        for case in ["deploy", "status", "recovery", "profile", "submit"] {
            let mode = if case == "profile" { "report" } else { "off" };
            let (mut a, work) = small_change(mode, false, false)?;
            std::fs::write(work.join("pause-suite"), "")?;
            if case == "recovery" {
                let task = a.b.task_mut().unwrap();
                task.agents[0].post("you", "deploy");
                let id = task.uid.clone();
                a.resume_deploy(&id)?;
            } else if case == "submit" {
                start_submit(&mut a)?;
                key(&mut a, K::Esc)?;
                assert_eq!(a.screen, Screen::Home);
            } else {
                send(&mut a, "flow-deploy")?;
            }
            let start = Instant::now();
            while !work.join("suite-waiting").exists() {
                a.drain();
                assert!(!a.live.is_empty() && start.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(10));
            }
            if case == "status" {
                send(&mut a, "Status?")?;
            } else {
                key(&mut a, K::Enter)?;
                a.insert("change tray color ");
                a.paste(Paste::Images(vec![b"\x89PNG\r\n\x1a\ntray".to_vec()]))?;
                a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
            }
            if case != "profile" {
                let expected = if case == "status" {
                    "Active subtasks"
                } else {
                    "Will adjust after regression."
                };
                while !a
                    .b
                    .agent()
                    .unwrap()
                    .history
                    .iter()
                    .any(|m| m.text.starts_with(expected))
                {
                    a.drain();
                    assert!(!a.live.is_empty() && start.elapsed() < Duration::from_secs(10));
                    std::thread::sleep(Duration::from_millis(10));
                }
                if case == "submit" {
                    a.key(KeyEvent::new(K::Char('r'), KeyModifiers::ALT))?;
                    assert_eq!(a.screen, Screen::Review);
                }
                std::fs::write(work.join("finish-suite"), "")?;
            }
            wait(&mut a);
            let agent = a.b.agent().unwrap();
            let last = &agent.history.last().unwrap().text;
            assert!(
                a.questions.is_empty()
                    && a.shipping.is_none()
                    && !work.join("local-install").exists(),
                "{case}"
            );
            assert_eq!(agent.status, State::Done, "{case}: {last}");
            if case == "status" {
                assert_eq!(last, "Ready for approval.");
            } else {
                assert_eq!(last, "Replanning with the tray screenshot.");
                assert!(
                    !agent
                        .history
                        .iter()
                        .any(|m| m.text == "Ready for approval.")
                );
            }
        }
        Ok(())
    }
    #[test]
    fn explicit_release_coverage_is_reused_for_the_exact_candidate() -> Result<()> {
        let mut a = gate_fixture("off")?;
        a.cfg.max_helpers = 2;
        let work = a.ws.task_dir(&a.b.task().unwrap().uid).join("work");
        for flag in ["release-coder", "wide-impact", "follow-up", "entire-suite"] {
            std::fs::write(work.join(flag), "")?;
        }
        send(&mut a, "flow-parallel")?;
        wait(&mut a);
        assert_eq!(std::fs::read_to_string(work.join("runs"))?, "x");
        send(&mut a, "flow-deploy")?;
        wait(&mut a);
        assert_eq!(
            a.b.agent().unwrap().history.last().unwrap().text,
            "Ready for approval."
        );
        assert_eq!(std::fs::read_to_string(work.join("runs"))?, "x");
        Ok(())
    }
    #[test]
    fn deployment_handoff_without_deferral_never_finishes_silently() -> Result<()> {
        for missing in [false, true] {
            let (mut a, work) = small_change("off", false, true)?;
            if missing {
                a.b.task_mut().unwrap().static_checks = None;
            }
            send(&mut a, "deploy without marker")?;
            wait(&mut a);
            let leader = &a.b.task().unwrap().agents[0];
            assert_eq!(leader.status, State::Done, "{:?}", leader.history);
            assert_eq!(leader.history.last().unwrap().text, "Ready for approval.");
            assert_eq!(std::fs::read_to_string(work.join("runs"))?, "xx");
            assert!(
                !leader
                    .history
                    .iter()
                    .any(|m| m.text == "HYDRADEK_REGRESSION")
            );
        }
        Ok(())
    }
    #[test]
    fn deployment_recovery_is_explicit_single_and_bound_to_verified_files() -> Result<()> {
        for action in ["yes", "no", "changed", "failed"] {
            let (mut a, work) = small_change("off", false, true)?;
            let uid = a.b.task().unwrap().uid.clone();
            assert!(a.resume_deploy(&uid).is_err());
            let agent = &mut a.b.task_mut().unwrap().agents[0];
            agent.post("you", "deploy");
            agent.post("you", "\ndeploy");
            if action == "failed" {
                std::fs::write(work.join("failed-suite"), "")?;
            }
            assert!(a.resume_deploy("wrong-task").is_err());
            a.resume_deploy(&uid)?;
            assert!(a.resume_deploy(&uid).is_err());
            wait(&mut a);
            assert!(!work.join("local-install").exists());
            if action == "failed" {
                assert!(a.questions.is_empty());
                assert_eq!(a.b.agent().unwrap().status, State::Blocked);
            } else {
                assert_eq!(a.questions.len(), 1, "{:?}", a.b.agent().unwrap().history);
                assert!(a.questions[0].request.approval);
                assert!(a.questions[0].request.prompt.contains("Test / Harness"));
                if action == "changed" {
                    std::fs::write(work.join("web/main.txt"), "changed")?;
                }
                key(&mut a, K::Char(if action == "no" { 'n' } else { 'y' }))?;
                wait(&mut a);
            }
            assert_eq!(
                work.join("local-install").exists(),
                action == "yes",
                "{:?}",
                a.b.agent().unwrap().history
            );
            assert!(a.live.is_empty() && a.questions.is_empty());
            assert_eq!(std::fs::read_to_string(work.join("runs"))?, "xx");
            assert!(a.resume_deploy(&uid).is_err());
        }
        Ok(())
    }
    #[test]
    fn deployment_handoff_surfaces_unavailable_tester() -> Result<()> {
        let (mut a, _) = small_change("off", false, true)?;
        a.cfg.max_helpers = 0;
        send(&mut a, "deploy without marker")?;
        wait(&mut a);
        let leader = &a.b.task().unwrap().agents[0];
        assert_eq!(leader.status, State::Blocked);
        assert!(
            leader
                .history
                .last()
                .unwrap()
                .text
                .contains("Independent Tester unavailable")
        );
        Ok(())
    }
    #[test]
    fn failed_or_changing_regression_never_counts_as_verified() -> Result<()> {
        for flag in ["failed-suite", "dirty-suite"] {
            let (mut a, work) = small_change("off", true, false)?;
            std::fs::write(work.join(flag), "")?;
            open_submit(&mut a)?;
            assert_eq!(a.b.task().unwrap().agents[0].status, State::Blocked);
            let text = view(&a, 120, 34);
            assert!(
                text.contains("Unverified") || text.contains("Outdated"),
                "{text}"
            );
        }
        Ok(())
    }
    #[test]
    fn independent_reviewer_can_expand_a_small_change_on_a_new_project() -> Result<()> {
        let (_app, work) = small_change("off", false, true)?;
        assert_eq!(std::fs::read_to_string(work.join("runs"))?, "x");
        Ok(())
    }
    #[test]
    fn unchanged_corrections_stop_even_if_the_lead_keeps_delegating() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "repeat-without-progress")?;
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert!(a.questions.is_empty());
        assert_eq!(
            t.agents[0].status,
            State::Blocked,
            "{:?}",
            t.agents[0].history
        );
        assert!(
            t.agents[0]
                .history
                .last()
                .unwrap()
                .text
                .contains("Paused repeated work")
        );
        for worker in &t.agents[1..4] {
            assert_eq!(
                worker
                    .history
                    .iter()
                    .filter(
                        |m| m.role == "main" && !m.text.contains("Prepare independent test files")
                    )
                    .count(),
                3
            );
            assert_eq!(
                worker
                    .history
                    .iter()
                    .filter(
                        |m| m.role == "main" && m.text.contains("Prepare independent test files")
                    )
                    .count(),
                usize::from(worker.specialty == Some(Specialty::Tester))
            );
        }
        Ok(())
    }
    #[test]
    fn sixth_job_runs_when_a_slot_frees_up() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "six-assignments")?;
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert_eq!(
            t.agents[0].history.last().unwrap().text,
            "All six results received"
        );
        assert_eq!(
            t.agents
                .iter()
                .filter(|w| w.specialty == Some(Specialty::Tester))
                .count(),
            5
        );
        Ok(())
    }
    #[test]
    fn blocked_implementation_keeps_its_row_and_prevents_later_stages() -> Result<()> {
        let mut a = fixture()?;
        a.cfg.max_helpers = 1;
        send(&mut a, "blocked-workflow")?;
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert!(a.questions.is_empty());
        assert_eq!(t.agents.len(), 3);
        assert_eq!(t.agents[1].specialty, Some(Specialty::Coder));
        assert_eq!(t.agents[1].status, State::Blocked);
        assert!(a.b.rows().contains(&(0, 1)));
        assert_eq!(
            t.agents[0].history.last().unwrap().text,
            "Parser blocked. Tests and review did not run."
        );
        Ok(())
    }
    #[test]
    fn spec_precedes_code_then_independent_tests_then_impact_review() -> Result<()> {
        for limit in [1, 2, 3] {
            let mut a = gate_fixture("off")?;
            a.cfg.max_helpers = limit;
            send(&mut a, "start-spec-workflow")?;
            wait(&mut a);
            let t = a.b.task().unwrap();
            let roles: Vec<_> = t.agents.iter().filter_map(|w| w.specialty).collect();
            assert_eq!(
                roles,
                [Specialty::Coder, Specialty::Tester, Specialty::Reviewer],
                "{:?}",
                t.agents
            );
            assert_ne!(t.agents[1].id, t.agents[2].id);
            assert!(t.static_checks.is_some());
            assert!(
                t.agents[0]
                    .history
                    .iter()
                    .any(|m| m.role == "system" && m.text.starts_with("Static checks"))
            );
            assert!(
                t.agents[0].history.iter().any(
                    |m| m.role == "Reviewer" && m.text.contains("Blast radius was parser only")
                ),
                "{:?}",
                t.agents
            );
            assert_eq!(a.b.rows().len(), limit + 2);
            key(&mut a, K::Char('p'))?;
            assert!(a.doc.contains("Parser crate only. Low risk."));
        }
        Ok(())
    }
    #[test]
    fn lead_receives_summary_and_can_open_full_specialist_and_monitor_reports() -> Result<()> {
        for request in ["detailed-handoff", "watch-handoff"] {
            let mut a = fixture()?;
            send(&mut a, request)?;
            wait(&mut a);
            let task = a.b.task().unwrap();
            let parent = &task.agents[0];
            assert_eq!(
                parent.history.last().unwrap().text,
                "Lead read the final evidence",
                "{:?}",
                parent.history
            );
            let brief = &parent
                .history
                .iter()
                .find(|m| m.role == "Evidence")
                .unwrap()
                .text;
            assert!(brief.starts_with("The last check failed. Hold release.\n\n[Full report]("));
            assert!(!brief.contains("Device measurements.") && !brief.contains('…'));
            let full = &task.agents[1].history.last().unwrap().text;
            assert!(full.ends_with("FINAL EVIDENCE"));
            let path = brief
                .split_once("[Full report](")
                .unwrap()
                .1
                .strip_suffix(')')
                .unwrap()
                .to_owned();
            let file = a.ws.task_dir(&task.uid).join("work").join(&path);
            assert_eq!(&std::fs::read_to_string(file)?, full);
            a.ws.save_board(&a.b)?;
            a.b = a.ws.board()?;
            if request == "watch-handoff" {
                assert!(!a.b.rows().contains(&(0, 1)));
                key(&mut a, K::Char('z'))?;
                assert!(a.b.rows().contains(&(0, 1)));
            }
            hydradek::selection::Target::Source(path.into(), 1).follow(&mut a)?;
            assert_eq!(
                a.file_view.as_ref().unwrap().lines.last().unwrap(),
                "FINAL EVIDENCE"
            );
        }
        Ok(())
    }
    #[test]
    fn lead_reuses_relevant_sessions_across_batches_and_restarts() -> Result<()> {
        let mut a = fixture()?;
        a.cfg.routes[3].name = "continuity-model".into();
        send(&mut a, "review-retry-flow")?;
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert_eq!(t.agents.len(), 3, "{:?}", t.agents);
        let audit = &t.agents[1];
        assert_eq!(audit.name, "Audit");
        assert_eq!(audit.thread, "review-session");
        assert_eq!(audit.history.last().unwrap().text, "Resumed audit");
        let id = audit.id.clone();
        a.b.task_mut().unwrap().agents[1]
            .notes
            .push("PRIVATE".into());
        a.ws.save_board(&a.b)?;
        a.b = a.ws.board()?;
        send(&mut a, "separate-opinion")?;
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert_eq!(t.agents.len(), 4);
        assert_eq!(t.agents[2].name, "Safety");
        assert_eq!(
            t.agents[2].history.last().unwrap().text,
            "Independent opinion"
        );
        send(&mut a, "pick-earlier-reviewer")?;
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert_eq!(t.agents.len(), 4);
        assert_eq!(t.agents[1].id, id);
        assert_eq!(
            t.agents[1]
                .history
                .iter()
                .filter(|m| m.text == "Resumed audit")
                .count(),
            2
        );
        assert_eq!(
            t.agents[2].history.last().unwrap().text,
            "Independent opinion"
        );
        assert_eq!(t.agents[0].status, State::Done);
        Ok(())
    }
    #[test]
    fn one_helper_can_finish_while_another_awaits_provider_approval() -> Result<()> {
        let mut a = fixture()?;
        let claude = &mut a.cfg.providers[1];
        claude.auto = true;
        claude.cli = env!("CARGO_BIN_EXE_hydradek-fixture").into();
        a.cfg.routes[2] = Model {
            provider: 1,
            name: "claude-mock".into(),
            effort: "high".into(),
        };
        send(&mut a, "cross-provider")?;
        wait(&mut a);
        assert!(a.questions[0].request.approval);
        let start = Instant::now();
        while a.b.task().unwrap().agents[2].status != State::Done {
            assert!(start.elapsed() < Duration::from_secs(8));
            a.drain();
            std::thread::sleep(Duration::from_millis(10));
        }
        let t = a.b.task().unwrap();
        assert_eq!(t.agents[1].status, State::Waiting);
        assert_eq!(t.agents[1].model.provider, 1);
        assert_eq!(t.agents[2].model.name, "tester-model");
        assert_eq!(t.agents[0].status, State::Running);
        a.live[&t.agents[0].id].send(hydradek::engine::Control::Steer("Only docs now".into()))?;
        key(&mut a, K::Char('y'))?;
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert_eq!(t.agents[1].thread, "claude-test");
        assert!(!a.b.rows().contains(&(0, 1)));
        assert!(a.b.rows().contains(&(0, 2)));
        assert_eq!(t.agents[0].thread, "lead-session");
        assert_eq!(
            t.agents[0].history.last().unwrap().text,
            "Checked both reports and steering"
        );
        Ok(())
    }
    #[test]
    fn lead_resolves_helper_question_and_direct_follow_up_still_prompts() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "child-question")?;
        wait(&mut a);
        assert!(a.live.is_empty() && a.questions.is_empty());
        let t = a.b.task().unwrap();
        assert_eq!(t.agents[1].status, State::Blocked);
        assert_eq!(
            t.agents[0].history.last().unwrap().text,
            "Lead selected unit tests from the plan"
        );
        assert!(
            t.agents[0]
                .history
                .iter()
                .any(|m| m.role == "Scope" && m.text.contains("Which suite?"))
        );
        assert!(!t.agents[1].history.iter().any(|m| m.role == "you"));
        assert_eq!(
            t.agents[1]
                .history
                .iter()
                .filter(|m| m.text.contains("Which suite?"))
                .count(),
            1
        );
        let helper = t.agents[1].id.clone();
        a.ws.save_board(&a.b)?;
        a.b = a.ws.board()?;
        key(&mut a, K::Down)?;
        send(&mut a, "report-question")?;
        wait(&mut a);
        assert!(
            matches!(&a.questions[0].kind, hydradek::app::Decision::Reply(id) if id == &helper)
        );
        Ok(())
    }
    #[test]
    fn native_questions_go_to_lead_who_can_ask_one_remaining_question() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "native-question")?;
        wait(&mut a);
        assert_eq!(a.questions.len(), 1);
        let t = a.b.task().unwrap();
        assert_eq!(t.agents[1].status, State::Blocked);
        assert!(!t.agents[1].thread.is_empty());
        assert_eq!(t.agents[0].status, State::Waiting);
        assert!(
            matches!(&a.questions[0].kind, hydradek::app::Decision::Reply(id) if id == &t.agents[0].id)
        );
        assert_eq!(
            a.questions[0].request.prompt,
            "Where should I run the tests?"
        );
        assert_eq!(a.questions[0].request.options, ["Staging", "Local"]);
        key(&mut a, K::Char('b'))?;
        wait(&mut a);
        assert!(a.live.is_empty() && a.questions.is_empty());
        assert!(
            a.b.agent()
                .unwrap()
                .history
                .iter()
                .any(|m| m.role == "you" && m.text == "Local")
        );
        Ok(())
    }

    #[test]
    fn lead_receives_monitor_questions_and_runtime_errors_even_without_wait() -> Result<()> {
        for (request, expected) in [
            ("background-question", "Lead chose the API"),
            ("background-failure", "Lead received service error"),
        ] {
            let mut a = fixture()?;
            send(&mut a, request)?;
            wait(&mut a);
            assert!(a.live.is_empty() && a.questions.is_empty());
            let t = a.b.task().unwrap();
            assert_eq!(t.agents[1].status, State::Blocked);
            assert_eq!(t.agents[0].history.last().unwrap().text, expected);
            assert_eq!(
                t.agents[0]
                    .history
                    .iter()
                    .filter(|m| m.role == "Logs")
                    .count(),
                1
            );
        }
        Ok(())
    }

    #[test]
    fn watcher_group_can_finish_and_launch_a_followup_before_other_groups() -> Result<()> {
        let mut a = fixture()?;
        a.cfg.max_helpers = 2;
        send(&mut a, "grouped-watchers")?;
        let start = Instant::now();
        loop {
            a.drain();
            let task = a.b.task().unwrap();
            if task.agents[0]
                .history
                .iter()
                .any(|m| m.text == "First group reviewed.")
                && a.live.len() == 1
            {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{:?}",
                task.agents[0].history
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let boot =
            a.b.task()
                .unwrap()
                .agents
                .iter()
                .find(|a| a.name == "Boot")
                .unwrap();
        a.live[&boot.id].send(hydradek::engine::Control::Stop)?;
        wait(&mut a);
        Ok(())
    }
    #[test]
    fn monitor_blocker_reaches_the_lead_while_other_watches_continue() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "parallel-watches")?;
        let start = Instant::now();
        loop {
            a.drain();
            let task = a.b.task().unwrap();
            if task.agents[0]
                .history
                .last()
                .is_some_and(|m| m.text == "Lead chose the API")
                && a.live.len() == 1
            {
                break;
            }
            assert!(
                a.questions.is_empty() && start.elapsed() < Duration::from_secs(10),
                "{:?}",
                task.agents
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let boot =
            a.b.task()
                .unwrap()
                .agents
                .iter()
                .find(|a| a.name == "Boot")
                .unwrap();
        assert_eq!(boot.status, State::Running);
        a.live[&boot.id].send(hydradek::engine::Control::Stop)?;
        wait(&mut a);
        assert!(a.live.is_empty() && a.questions.is_empty());
        let t = a.b.task().unwrap();
        assert_eq!(t.agents[1].status, State::Interrupted);
        assert_eq!(t.agents[0].history.last().unwrap().role, "Boot");
        Ok(())
    }
    #[test]
    fn real_command_approval_still_requires_user_and_denied_watch_stays_stopped() -> Result<()> {
        for request in ["command-consent", "background-consent"] {
            let mut a = fixture()?;
            send(&mut a, request)?;
            wait(&mut a);
            assert_eq!(a.questions.len(), 1);
            assert!(a.questions[0].request.approval);
            assert!(a.questions[0].request.prompt.contains("fixture example"));
            key(&mut a, K::Char('n'))?;
            wait(&mut a);
            assert!(a.live.is_empty() && a.questions.is_empty());
            if request == "background-consent" {
                assert_eq!(
                    a.b.agent().unwrap().history.last().unwrap().text,
                    "Denied command"
                );
            }
        }
        Ok(())
    }
    #[test]
    fn monitor_is_independent_and_wakes_lead_after_dependent_work() -> Result<()> {
        let mut a = fixture()?;
        send(&mut a, "boot-and-verify")?;
        let start = Instant::now();
        loop {
            a.drain();
            let t = a.b.task().unwrap();
            if t.agents[0].status == State::Done
                && t.agents[1]
                    .history
                    .iter()
                    .any(|m| m.role == "monitor" && m.text.ends_with("Ready"))
            {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "{:?}", t.agents);
            std::thread::sleep(Duration::from_millis(15));
        }
        let t = a.b.task().unwrap();
        assert_eq!(t.agents[1].name, "Boot");
        assert_eq!(t.agents[1].model.name, "watcher-model");
        assert_eq!(t.agents[1].specialty, Some(Specialty::Watcher));
        assert_eq!(t.agents[1].status, State::Running);
        let lead = t.agents[0].id.clone();
        assert!(!a.live.contains_key(&lead));
        let before = view(&a, 130, 32);
        assert!(!before.contains("Starting VM") && before.contains("Ready"));
        send(&mut a, "work on documentation now")?;
        let start = Instant::now();
        while a.live.contains_key(&lead) {
            a.drain();
            assert!(start.elapsed() < Duration::from_secs(8));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            a.b.agent().unwrap().history.last().unwrap().text,
            "Lead completed"
        );
        assert_eq!(a.live.len(), 1);
        key(&mut a, K::Down)?;
        let monitor = a.b.agent().unwrap();
        assert_eq!(
            monitor.history.last().unwrap().text,
            "Starting VM\nBooted\nReady"
        );
        let log = view(&a, 130, 32);
        assert_eq!(log.matches("Monitor log").count(), 1);
        assert!(!log.contains("secret line"));
        send(&mut a, "steer")?;
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert!(a.live.is_empty() && a.questions.is_empty());
        assert_eq!(t.selected, 1);
        assert_eq!(t.agents[0].history.last().unwrap().text, "Boot verified");
        assert_eq!(
            t.agents[0]
                .history
                .iter()
                .filter(|m| m.role == "Boot")
                .count(),
            1
        );
        assert!(
            !t.agents[0]
                .history
                .iter()
                .any(|m| m.role == "monitor" || m.role == "monitor-result")
        );
        Ok(())
    }
    #[test]
    fn only_lead_can_recruit_and_zero_disables_it() -> Result<()> {
        let mut a = fixture()?;
        a.cfg.max_helpers = 0;
        send(&mut a, "delegate")?;
        wait(&mut a);
        assert_eq!(a.b.task().unwrap().agents.len(), 2);
        a.cfg.max_helpers = 1;
        key(&mut a, K::Down)?;
        send(&mut a, "delegate")?;
        wait(&mut a);
        assert_eq!(a.b.task().unwrap().agents.len(), 2);
        key(&mut a, K::Up)?;
        send(&mut a, "nested-request")?;
        wait(&mut a);
        let t = a.b.task().unwrap();
        assert_eq!(t.agents.len(), 3);
        assert_eq!(t.agents[1].status, State::Blocked);
        assert_eq!(t.agents[0].status, State::Done);
        Ok(())
    }
}

#[test]
fn manual_subtask_and_legacy_keys_survive_restart() -> Result<()> {
    let mut a = App::new(Workspace::fixture()?)?;
    let mut old = Settings::default();
    old.keys.remove("Subtask");
    old.keys.insert("Agent".into(), "a".into());
    old.keys.insert("Restore".into(), "u".into());
    save(&a.ws.settings_path(), &old)?;
    a.cfg = a.ws.settings()?;
    assert_eq!(a.cfg.keys["Subtask"], "u");
    assert_eq!(a.cfg.keys["Restore"], "U");
    assert!(!a.cfg.keys.contains_key("Agent"));
    key(&mut a, K::Char('a'))?;
    assert!(a.form.is_none());
    key(&mut a, K::Char('u'))?;
    assert!(view(&a, 140, 32).contains("New subtask name"));
    a.insert("Probe");
    key(&mut a, K::Enter)?;
    assert!(a.composer().is_some());
    let agent = a.b.agent().unwrap();
    assert!(agent.manual_subtask && agent.is_subtask());
    assert!(
        a.b.template()
            .task()
            .unwrap()
            .agents
            .iter()
            .any(|s| s.name == "Probe" && s.is_subtask())
    );
    old.keys.insert("Agent".into(), "k".into());
    save(&a.ws.settings_path(), &old)?;
    let cfg = a.ws.settings()?;
    assert_eq!(cfg.keys["Subtask"], "k");
    assert_eq!(cfg.keys["Restore"], "u");
    Ok(())
}
#[test]
fn direct_watches_use_the_configured_limit_and_do_not_replace_busy_rows() -> Result<()> {
    let mut a = App::new(Workspace::fixture()?)?;
    a.cfg.max_helpers = 2;
    for prompt in ["monitor gateway", "watch payments"] {
        key(&mut a, K::Enter)?;
        a.insert(prompt);
        a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT))?;
    }
    assert_eq!(a.live.len(), 2);
    let t = a.b.task().unwrap();
    assert_eq!(t.agents[1].name, "Watcher");
    assert_eq!(t.agents[2].name, "Watcher2");
    assert_eq!(t.selected, 0);
    key(&mut a, K::Enter)?;
    a.insert("monitor third");
    let result = a.key(KeyEvent::new(K::Enter, KeyModifiers::ALT));
    assert!(result.is_err() || a.message.contains("busy"));
    assert_eq!(a.live.len(), 2);
    Ok(())
}

#[test]
fn provider_toggle_and_refresh_are_inactive_in_the_model_checklist() -> Result<()> {
    let mut a = App::new(Workspace::fixture()?)?;
    a.screen = Screen::Connections;
    for i in [0, 2] {
        a.menu = i;
        let enabled = a.cfg.providers[i].auto;
        key(&mut a, K::Right)?;
        key(&mut a, K::Down)?;
        for (width, height) in [(52, 14), (100, 30)] {
            let screen = view(&a, width, height);
            assert!(!screen.contains("Refresh models"));
            assert_eq!(screen.matches("for harness").count(), 1);
            assert!(screen.contains("Space  Disable for harness"));
        }
        for c in ['a', 'A', 'r', 'R'] {
            a.message.clear();
            key(&mut a, K::Char(c))?;
            assert!(a.message.is_empty());
            assert_eq!(a.cfg.providers[i].auto, enabled);
            assert!(view(&a, 80, 24).contains("> [x] gpt-5-mini"));
        }
        key(&mut a, K::Left)?;
        assert!(view(&a, 80, 24).contains("Refresh models"));
        key(&mut a, K::Char('A'))?;
        assert_ne!(a.cfg.providers[i].auto, enabled);
        key(&mut a, K::Char('R'))?;
        assert!(a.message.contains("Using sample models"));
    }
    Ok(())
}

#[test]
fn master_switch_preserves_model_choices_for_cli_and_api() -> Result<()> {
    let mut a = App::new(Workspace::fixture()?)?;
    a.ws.fixture = false;
    for k in [K::Esc, K::Down, K::Enter] {
        key(&mut a, k)?;
    }
    for i in [0, 2] {
        assert_eq!(a.menu, i);
        let enabled = a.cfg.providers[i].auto;
        key(&mut a, K::Right)?;
        key(&mut a, K::Down)?;
        assert_eq!(a.menu, i);
        assert!(view(&a, 52, 14).contains("> [x] gpt-5-mini"));
        key(&mut a, K::Char(' '))?;
        assert_eq!(a.cfg.providers[i].auto, enabled);
        let screen = view(&a, 90, 24);
        assert!(screen.contains("> [ ] gpt-5-mini"));
        assert!(screen.contains("2/3 selected"));
        assert!(screen.contains("Space  Enable for harness"));
        key(&mut a, K::Enter)?;
        assert!(view(&a, 90, 24).contains("> [x] gpt-5-mini"));
        key(&mut a, K::Enter)?;
        key(&mut a, K::Left)?;
        if !enabled {
            key(&mut a, K::Char('A'))?;
        }
        key(&mut a, K::Char('a'))?;
        assert!(!a.cfg.providers[i].harness_allows("gpt-5.4"));
        key(&mut a, K::Char('A'))?;
        assert!(a.cfg.providers[i].harness_allows("gpt-5.4"));
        assert!(!a.cfg.providers[i].harness_allows("gpt-5-mini"));
        key(&mut a, K::Right)?;
        key(&mut a, K::Esc)?;
        assert_eq!(a.screen, Screen::Connections);
        if i == 0 {
            assert!(a.cfg.providers[2].harness_excluded.is_empty());
            key(&mut a, K::Down)?;
            key(&mut a, K::Down)?;
        }
    }
    a.save()?;
    let cfg = a.ws.settings()?;
    for i in [0, 2] {
        assert!(cfg.providers[i].auto);
        assert!(!cfg.providers[i].harness_allows("gpt-5-mini"));
    }
    Ok(())
}

#[test]
fn large_catalog_scrolls_and_all_pickers_hide_excluded_models() -> Result<()> {
    let mut a = App::new(Workspace::fixture()?)?;
    a.screen = Screen::Connections;
    a.cfg.providers[0].models = (0..200).map(|i| format!("model-{i:03}")).collect();
    for k in [K::Right, K::End, K::Char(' ')] {
        key(&mut a, k)?;
    }
    assert!(view(&a, 52, 14).contains("> [ ] model-199"));
    key(&mut a, K::PageUp)?;
    assert!(view(&a, 80, 24).contains("> [x] model-189"));
    key(&mut a, K::Home)?;
    assert!(view(&a, 80, 24).contains("> [x] model-000"));
    key(&mut a, K::Esc)?;
    key(&mut a, K::Esc)?;
    assert_eq!(a.screen, Screen::Menu);
    for i in [0, 1, 2, 4, 5, 6] {
        a.model_target = ModelTarget::Route(i);
        assert_eq!(a.list().len(), 199);
        assert!(!a.list().contains(&"model-199".into()));
    }
    a.cfg.providers[0].auto = false;
    assert!(a.list().is_empty());
    for target in [
        ModelTarget::Route(3),
        ModelTarget::AllTasks,
        ModelTarget::NewTask,
        ModelTarget::Task,
    ] {
        a.model_target = target;
        assert!(!a.list().contains(&"model-199".into()));
        assert!(a.list().contains(&"model-198".into()));
    }
    Ok(())
}

#[test]
fn review_and_agent_pickers_respect_claude_checks_with_harness_off() -> Result<()> {
    let mut a = App::new(Workspace::fixture()?)?;
    a.cfg.providers.truncate(2);
    let p = &mut a.cfg.providers[1];
    p.auto = false;
    p.models = [
        "default",
        "opus",
        "fable",
        "sonnet",
        "haiku",
        "claude-opus-5",
    ]
    .map(String::from)
    .into();
    p.harness_excluded = ["default", "sonnet", "haiku", "claude-opus-5"]
        .map(String::from)
        .into();
    a.cfg.routes[3] = Model {
        provider: 1,
        name: "fable".into(),
        ..Default::default()
    };
    a.cfg.providers[0]
        .harness_excluded
        .insert("gpt-5-mini".into());
    for code in [K::Char('m'), K::End, K::Up, K::Enter] {
        key(&mut a, code)?;
    }
    assert!(matches!(a.model_target, ModelTarget::Route(3)));
    assert_eq!(a.list(), ["gpt-5.3-codex", "gpt-5.4", "opus", "fable"]);
    let review = view(&a, 90, 26);
    assert!(review.contains("Codex   CLI") && review.contains("Claude Code   CLI"));
    assert!(review.contains("> fable") && !review.contains("sonnet"));
    key(&mut a, K::Esc)?;
    key(&mut a, K::Home)?;
    key(&mut a, K::Enter)?;
    assert!(matches!(a.model_target, ModelTarget::AllTasks));
    assert!(!a.list().contains(&"gpt-5-mini".into()));
    assert_eq!(
        a.list(),
        ["Disabled", "gpt-5.3-codex", "gpt-5.4", "opus", "fable"]
    );
    for c in "sonnet".chars() {
        key(&mut a, K::Char(c))?;
    }
    assert_eq!(a.list().len(), 5);
    assert!(!view(&a, 90, 26).contains("sonnet"));
    assert!(a.cfg.agent_override.is_none());
    key(&mut a, K::Left)?;
    key(&mut a, K::Right)?;
    assert_eq!(a.menu, 0);
    for _ in 0..3 {
        key(&mut a, K::Down)?;
    }
    assert!(view(&a, 90, 26).contains("> opus"));
    key(&mut a, K::Enter)?;
    let choice = a.cfg.agent_override.as_ref().unwrap();
    assert_eq!((choice.provider, choice.name.as_str()), (1, "opus"));
    assert!(!a.cfg.providers[1].auto);
    assert_eq!(a.cfg.routes[3].name, "fable");
    Ok(())
}

#[test]
fn all_models_unchecked_keeps_override_reset_available_and_subscriptions_editable() -> Result<()> {
    let mut a = App::new(Workspace::fixture()?)?;
    for p in &mut a.cfg.providers {
        p.harness_excluded = p.models.iter().cloned().collect();
    }
    a.screen = Screen::Picker;
    for target in [
        ModelTarget::NewTask,
        ModelTarget::Task,
        ModelTarget::AllTasks,
        ModelTarget::Route(3),
    ] {
        a.model_target = target;
        let frame = view(&a, 80, 24);
        assert!(frame.contains("No models checked"));
        assert!(!frame.contains("gpt-5-mini"));
        match target {
            ModelTarget::NewTask | ModelTarget::Task => assert_eq!(a.list(), ["Use Settings"]),
            ModelTarget::AllTasks => assert_eq!(a.list(), ["Disabled"]),
            _ => assert!(a.list().is_empty()),
        }
    }
    a.screen = Screen::Connections;
    key(&mut a, K::Right)?;
    assert!(view(&a, 80, 24).contains("[ ] gpt-5-mini"));
    key(&mut a, K::Down)?;
    key(&mut a, K::Char(' '))?;
    assert_eq!(a.list(), ["gpt-5-mini"]);
    Ok(())
}

#[test]
fn provider_groups_are_skipped_by_arrows_and_duplicates_keep_their_own_effort() -> Result<()> {
    let mut a = App::new(Workspace::fixture()?)?;
    let shared = "shared-model";
    for (i, p) in a.cfg.providers.iter_mut().enumerate() {
        p.models = vec![shared.into()];
        p.auto = i == 0 || i == 2;
        p.preferred_efforts
            .insert(shared.into(), if i == 0 { "low" } else { "high" }.into());
    }
    a.cfg.routes[0] = Model {
        provider: 0,
        name: shared.into(),
        effort: "medium".into(),
    };
    for k in [K::Char('m'), K::Enter] {
        key(&mut a, k)?;
    }
    assert_eq!(a.list(), [shared, shared]);
    let frame = view(&a, 52, 14);
    assert!(frame.contains("Codex   CLI") && frame.contains("OpenAI   API"));
    assert!(!frame.contains("Claude Code") && !frame.contains("Anthropic"));
    key(&mut a, K::Down)?;
    key(&mut a, K::Enter)?;
    let m = &a.cfg.routes[0];
    assert_eq!(
        (m.provider, m.name.as_str(), m.effort.as_str()),
        (2, shared, "high")
    );
    key(&mut a, K::Home)?;
    key(&mut a, K::Enter)?;
    assert_eq!(a.list().len(), 5);
    key(&mut a, K::End)?;
    let frame = view(&a, 52, 14);
    assert!(frame.contains("Anthropic   API") && frame.contains("> shared-model"));
    key(&mut a, K::Home)?;
    key(&mut a, K::Down)?;
    key(&mut a, K::Tab)?;
    assert_eq!(a.model_choices()[a.menu].provider, Some(1));
    key(&mut a, K::BackTab)?;
    assert_eq!(a.model_choices()[a.menu].provider, Some(0));
    key(&mut a, K::BackTab)?;
    assert_eq!(a.model_choices()[a.menu].provider, Some(3));
    let frame = view(&a, 80, 24);
    assert!(frame.contains("Codex   CLI"));
    assert!(frame.contains("Anthropic   API"));
    key(&mut a, K::Enter)?;
    assert_eq!(a.cfg.agent_override.unwrap().provider, 3);
    Ok(())
}
