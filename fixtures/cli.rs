//! Offline JSON protocol peer. Compiled only for the fixtures test feature.
use serde_json::{Value, json};
use std::io::{self, BufRead};
const REPORT: &str = "Checks completed.\n\n- Tests passed\n- Build blocked\n\nNEEDS_INPUT\r\nHow should I create the new repository?\r\nA) Create locally\r\nB) I will create it\r\nC) Keep the plan";
fn discussion(msg: &str) -> String {
    let pending = msg
        .split_once("Pending on snapshot #")
        .unwrap()
        .1
        .split_once("\n\n")
        .unwrap()
        .0;
    let (thread, kind, body) = if msg.contains("Review the timeout instead") {
        assert!(msg.contains("PrePR  Which retry?"));
        assert!(msg.contains("You    Review the timeout instead"));
        assert!(!pending.contains("Thread #1 "));
        (2, "answer", "The timeout is five seconds.")
    } else if msg.contains("Single retry for missing replies") {
        assert!(!pending.contains("Thread #1 "));
        assert!(pending.contains("Thread #2 "));
        (2, "clarify", "Which retry?")
    } else if pending.contains("Thread #1 ") {
        assert!(!pending.contains("Thread #2 "));
        (1, "answer", "The original key prevents duplicates.")
    } else {
        assert!(pending.contains("Thread #2 ") && pending.contains("Thread #3 "));
        (3, "answer", "One charge is recorded.")
    };
    format!(
        "HYDRADEK_REVIEW {}",
        json!({"thread":thread,"kind":kind,"body":body})
    )
}
fn submit_text(msg: &str) -> String {
    assert!(msg.contains("+new UI"));
    assert!(msg.contains("-old UI"));
    assert!(msg.contains("caveman style"));
    assert!(!msg.contains("Private conversation"));
    json!({"changes":[{"repo":"web","part":"preserve saved carts","bullets":["Restore saved items","Test checkout retries"]}]}).to_string()
}
fn wait_for_release_steer(dir: &str) {
    let dir = std::path::Path::new(dir);
    if !dir.join("pause-suite").exists() {
        return;
    }
    std::fs::write(dir.join("suite-waiting"), "").unwrap();
    for _ in 0..800 {
        if dir.join("finish-suite").exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    panic!("Timed out waiting for steering");
}
// Test-only rendezvous outside each worker checkout. Repository files stay
// isolated until the harness merges the completed wave.
fn flow_marker(path: &str) -> std::path::PathBuf {
    let cwd = std::env::current_dir().unwrap();
    if !path.starts_with("web/") && cwd.join("../lane.json").is_file() {
        return cwd.join("../../../work").join(path);
    }
    cwd.join(path)
}
fn flow_reply(msg: &str, resumed: bool) -> Option<&'static str> {
    use std::fs;
    let exists = |path: &str| flow_marker(path).exists();
    let mark = |path: &str| fs::write(flow_marker(path), "").unwrap();
    const WORK: &str = r#"HYDRADEK_SPECIALIST [{"operation":"Coder","goal":"flow production"},{"operation":"Tester","name":"Cases","goal":"flow tests"},{"operation":"Reviewer","goal":"flow audit"}]"#;
    if msg.ends_with("flow-parallel") {
        fs::write(
            "spec.md",
            if exists("exercise-ui"){
                "## Planned blast radius\nWidget text only. No settings, installer or platform changes.\nRisk: low\nVerify: UI open the widget and inspect label.\n"
            }else if exists("follow-up") {
                "## Planned blast radius\nWidget text only.\nRisk: low\n"
            } else {
                "## Planned blast radius\nWidget update. No settings, capture, installer or other platform changes. Check labels.\nRisk: normal\n"
            },
        )
        .unwrap();
        mark("flow-started");
        return Some(WORK);
    }
    if !exists("flow-started") {
        return None;
    }
    if msg.contains("EARLY REVIEW.") {
        mark("early-read");
        return Some("Widget inspected first");
    }
    if msg.contains("Your assigned operation is Verifier.") {
        assert!(exists("tested") && !exists("reviewed") && msg.contains("inspect label"));
        mark("verified-ui");
        if exists("no-window") {
            return Some("Verdict: BLOCK\nWindow unavailable.");
        }
        return Some("Verdict: READY\nObserved widget label in isolation.");
    }
    if msg.starts_with("Restate the outcome")
        || msg.contains("Complete the same read-only review.") && exists("audit-block")
    {
        return Some("No verdict supplied.");
    }
    if msg.contains("Verify these helper results") && exists("audit-block") {
        return Some("Leader finishing.");
    }
    if msg.contains("Revalidate the changed candidate") {
        if msg.contains("Your assigned operation is Reviewer.") {
            mark("rechecked");
        }
        return Some("Verdict: READY\nBlast radius unchanged. Rechecked.");
    }
    if msg.ends_with("deploy without marker audit") {
        return Some("HYDRADEK_REGRESSION");
    }
    if msg.ends_with("flow-deploy") {
        assert!(msg.contains("HYDRADEK_REGRESSION"));
        return Some("HYDRADEK_REGRESSION");
    }
    if msg.ends_with("deploy without marker") {
        assert!(!msg.contains("Focused tests only."));
        return Some("HYDRADEK_REGRESSION");
    }
    if msg.ends_with("This is not approval to deploy or publish.") {
        assert!(exists("regression"));
        return Some("Ready for approval.");
    }
    if msg.ends_with("No edits, remote deployment, push or publication.") {
        assert!(resumed && exists("regression") && !exists("local-install"));
        mark("local-install");
        return Some("Local installation verified.");
    }
    if exists("follow-up")
        && (msg.contains("FOCUSED VALIDATION")
            || msg.contains("Your assigned operation is Reviewer"))
    {
        assert!(
            msg.contains("request_paths")
                && msg.contains("web/main.txt")
                && msg.contains("web/test_widget.txt")
                && !msg.contains("old-66")
        );
    }
    if msg.contains("HYDRADEK_LIVE_CHECK_IN") {
        if exists("suite-waiting") {
            assert!(resumed && msg.contains("Active workers:"));
            return Some(if msg.ends_with("Status?") {
                "HYDRADEK_ANSWER\nTesting the release."
            } else {
                "HYDRADEK_REPLAN\nWill adjust after regression."
            });
        }
        assert!(resumed && msg.contains("Active workers:") && msg.contains("flow production"));
        return Some(if msg.ends_with("Status?") {
            "HYDRADEK_ANSWER\nCoder still editing."
        } else {
            "HYDRADEK_REPLAN\nWill adjust at handoff."
        });
    }
    if msg.contains("PARALLEL TEST DESIGN") {
        assert!(!exists("reviewed"));
        mark("web/test_widget.txt");
        mark("draft-ready");
        if exists("exercise-ui") {
            return Some("Independent draft ready\nValidation: READY");
        }
        return Some("Independent draft ready");
    }
    if msg.contains("FOCUSED VALIDATION") {
        assert!(resumed && exists("web/test_widget.txt") && exists("production-ready"));
        if exists("exercise-ui") {
            for _ in 0..300 {
                if exists("early-read") {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(exists("early-read"));
        }
        if exists("fault-tester") {
            return Some("NEEDS_INPUT\nCannot run tests.");
        }
        mark("tested");
        return Some("Focused checks passed\nVerdict: READY");
    }
    if msg.contains("FINAL REGRESSION") {
        wait_for_release_steer(".");
        assert!(resumed && exists("reviewed") && !exists("run-profile"));
        if exists("follow-up") {
            let mut attempts = fs::read_to_string("runs").unwrap_or_default();
            attempts.push('x');
            fs::write("runs", attempts).unwrap();
            if exists("failed-suite") {
                return Some("Verdict: BLOCK\nFailed a release check");
            }
            if exists("dirty-suite") {
                mark("web/late.txt");
            }
            mark("regression");
            if exists("entire-suite") {
                return Some("Verdict: READY\nCoverage: release\nAll release checks passed");
            }
            return Some("Verdict: READY\nAll release checks passed");
        }
        mark("regression");
        return Some("Full suite passed\nVerdict: READY");
    }
    if msg.contains("Your assigned operation is Coder") {
        if !exists("coder-waiting") {
            mark("coder-waiting");
            for _ in 0..600 {
                if exists("release-coder") && exists("draft-ready") {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            assert!(exists("release-coder") && exists("draft-ready"));
        } else {
            assert!(exists("need-repair") && !exists("regression"));
            mark("repaired");
        }
        fs::write(
            "web/main.txt",
            if exists("need-repair") && !exists("repaired") {
                "first"
            } else {
                "repaired"
            },
        )
        .unwrap();
        mark("production-ready");
        return Some("Finished widget change");
    }
    if msg.contains("Your assigned operation is Reviewer") {
        assert!(exists("tested") && !exists("regression") && msg.contains("Focused checks passed"));
        if exists("late-edit") {
            mark("web/late.txt")
        }
        if exists("exercise-ui") {
            assert!(resumed && exists("verified-ui") && msg.contains("Widget inspected first"));
            assert!(msg.contains("Observed widget label") || msg.contains("Window unavailable"));
        }
        mark("reviewed");
        if exists("report-block") {
            return Some(
                "## Summary\nDefect. Blast radius web.\n## Full report\nVerdict: BLOCK\nA defect remains.",
            );
        }
        if exists("ambiguous") {
            return Some("Blast radius web. No verdict.");
        }
        if exists("explicit-block") {
            return Some("Verdict: BLOCK\nBlast radius web. A defect remains.");
        }
        if exists("wide-impact") {
            return Some(
                "Verdict: READY\nRegression: FULL\nBlast radius includes downstream consumers.",
            );
        }
        if exists("need-repair") {
            if !exists("repaired") {
                return Some("Verdict: BLOCK\nWidget missing.\nBlast radius web");
            }
            assert!(
                msg.contains("Incremental review")
                    && msg.contains("Widget missing.")
                    && msg.contains("web/main.txt")
            );
            mark("incremental");
        }
        return Some("Verdict: OPTIONAL\nCould rename widget.\nBlast radius web");
    }
    if msg.contains("Verify these helper results") {
        if msg.contains("New direction from the user") {
            return Some("Replanned.");
        }
        if exists("need-repair") && !exists("repaired") {
            return Some(WORK);
        }
        if exists("late-edit") {
            return Some("Stale candidate");
        }
        if exists("follow-up") && !exists("required-suite") && !exists("wide-impact") {
            assert!(msg.contains("Full regression deferred") && !exists("regression"));
            return Some("Focused checks and independent review complete.");
        }
        assert!(exists("regression"));
        return Some(r#"HYDRADEK_SPECIALIST {"operation":"Coder","goal":"optional polish"}"#);
    }
    assert!(msg.contains("List optional improvements separately"));
    Some("Complete. Optional rename deferred.")
}

fn gate_reply(msg: &str) -> Option<&'static str> {
    if msg.ends_with("gate-workflow") {
        std::fs::write("spec.md", "## Planned blast radius\nweb only.").unwrap();
        return Some(
            r#"HYDRADEK_SPECIALIST [{"operation":"Coder","goal":"gate code"},{"operation":"Tester","goal":"gate test"},{"operation":"Reviewer","goal":"gate review"}]"#,
        );
    }
    if msg.ends_with("gate-direct") || msg.contains(r#""goal":"gate code""#) {
        std::fs::write("web/main.txt", "broken").unwrap();
        return Some("Implementation complete");
    }
    if msg.contains(r#""goal":"gate test""#) {
        return Some("All tests passed (fixture)\nVerdict: READY");
    }
    if msg.contains(r#""goal":"gate review""#) {
        if std::path::Path::new("late-edit").exists() {
            std::fs::write("web/after.txt", "late").unwrap();
        }
        return Some("Verdict: READY\nBlast radius web only.");
    }
    if msg.contains("Verification repair") {
        if std::path::Path::new("fix-on-repair").exists() {
            std::fs::write("web/main.txt", "repaired").unwrap();
        }
        if std::path::Path::new("change-on-repair").exists() {
            let mut data = std::fs::read("web/main.txt").unwrap();
            data.push(b'x');
            std::fs::write("web/main.txt", data).unwrap();
        }
        return Some("Done despite failure");
    }
    msg.contains("All tests passed (fixture)")
        .then_some("Done despite failure")
}
fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["pair-check"] {
        let cwd = std::env::current_dir().unwrap();
        let name = cwd.file_name().unwrap().to_str().unwrap();
        let sibling = if name == "web" { "api" } else { "web" };
        std::fs::write(format!("../{name}.started"), "").unwrap();
        for _ in 0..200 {
            if std::path::Path::new(&format!("../{sibling}.started")).exists() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        panic!("independent command never overlapped")
    }
    if args == ["gate-slow"] {
        std::fs::write("../gate-running", "").unwrap();
        std::thread::sleep(std::time::Duration::from_secs(20));
        return;
    }
    if args == ["gate-pass"] {
        return;
    }
    if args == ["gate-test"] {
        if std::path::Path::new("../run-profile").exists() {
            assert!(std::path::Path::new("../reviewed").exists());
            wait_for_release_steer("..");
            std::fs::File::create_new("../regression").unwrap();
        }
        if std::fs::read("main.txt").unwrap() != b"repaired" {
            eprintln!("main.txt failed the independent fixture");
            std::process::exit(1);
        }
        return;
    }
    if args.is_empty() && std::path::Path::new("check-program-launch").is_file() {
        std::fs::rename("check-program-launch", "program-started").unwrap();
        return;
    }
    if args == ["login", "status"] || args == ["auth", "status"] {
        if std::path::Path::new("needs-sign-in").exists() {
            std::process::exit(1);
        }
        return;
    }
    if args == ["login"] || args == ["auth", "login"] {
        std::fs::rename("needs-sign-in", "signed-in").unwrap();
        return;
    }
    let send = |v: Value| println!("{v}");
    let say = |msg: &str| {
        send(
            json!({"method":"item/completed","params":{"item":{"type":"agentMessage","text":msg}}}),
        )
    };
    let finish =
        || send(json!({"method":"turn/completed","params":{"turn":{"status":"completed"}}}));
    let mut resumed = None;
    let mut check_in = false;
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let v: Value = serde_json::from_str(&line).unwrap();
        let id = &v["id"];
        let p = &v["params"];
        if v["type"] == "control_request" {
            if v["request_id"] == "hydradek-context" {
                assert_eq!(v["request"]["subtype"], "get_context_usage");
                assert_eq!(v["request"]["detail"], "summary");
                send(
                    json!({"type":"stream_event","event":{"type":"message_start","message":{"usage":{
                        "input_tokens":8000,"cache_creation_input_tokens":2000,"cache_read_input_tokens":45000
                    }}}}),
                );
                send(
                    json!({"type":"control_response","response":{"request_id":"hydradek-context","response":{
                        "apiUsage":{"input_tokens":200},"maxTokens":1000000
                    }}}),
                );
                send(
                    json!({"type":"assistant","message":{"usage":{"input_tokens":0},"content":[{"type":"text","text":"Local usage"}]},
                    "local_command_run":{"command":"usage"},"usage_report":{"rate_limits":{"limits":[
                        {"kind":"session","percent":70},{"kind":"weekly_scoped","percent":43,"is_active":true},
                        {"kind":"weekly_all","percent":19,"resets_at":null}
                    ]}}}),
                );
                for _ in 0..1000 {
                    if std::path::Path::new("end-sample").exists() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                send(
                    json!({"type":"result","usage":{"input_tokens":4000000},"modelUsage":{"different-alias":{"contextWindow":1000000}}}),
                );
                continue;
            }
            if v["request_id"] == "commands" {
                assert!(args.contains(&"--no-session-persistence".into()));
                send(
                    json!({"response":{"request_id":"commands","response":{"commands":[
                        {"name":"tools:inspect","description":"Inspect the selected item","argumentHint":"<item>"},
                        {"name":"compact","description":"Compact"},
                        {"name":"clear","description":"Discard this thread","builtin":true},
                        {"name":"usage","description":"Usage report","builtin":true},
                        {"name":"user-report","description":"Report"}
                    ]}}}),
                );
                continue;
            }
            send(
                json!({"response":{"request_id":"catalog","response":{"models":[{"value":"claude-mock"}]}}}),
            );
            continue;
        }
        if v["type"] == "user" {
            let content = &v["message"]["content"];
            if content.is_array() {
                use base64::{Engine as _, engine::general_purpose::STANDARD};
                assert!(
                    content[0]["text"]
                        .as_str()
                        .unwrap()
                        .ends_with("  check\n\timage [Image #1]  \n")
                );
                assert_eq!(content[1]["type"], "image");
                assert!(
                    content[0]["text"]
                        .as_str()
                        .unwrap()
                        .contains(".hydradek-attachments/")
                );
                let source = &content[1]["source"];
                assert_eq!(source["type"], "base64");
                assert_eq!(source["media_type"], "image/png");
                assert!(
                    STANDARD
                        .decode(source["data"].as_str().unwrap())
                        .unwrap()
                        .starts_with(b"\x89PNG")
                );
            }
            if content
                .as_str()
                .is_some_and(|s| s.ends_with("live claude meters"))
            {
                assert!(args.iter().any(|s| s == "--include-partial-messages"));
                send(
                    json!({"type":"system","subtype":"init","session_id":"claude-test","model":"claude-mock","claude_code_version":"2.1.322"}),
                );
                continue;
            }
            send(
                json!({"type":"system","subtype":"init","session_id":"claude-test","model":"claude-mock"}),
            );
            if content == "/usage" {
                send(
                    json!({"type":"assistant","message":{"usage":{"input_tokens":0},"content":[{"type":"text","text":"Usage report"}]},
                    "local_command_run":{"command":"usage"}}),
                );
                send(json!({"type":"result","usage":{"input_tokens":0}}));
                continue;
            }
            assert!(!content.as_str().unwrap_or("").starts_with("/clear"));
            let response = match content.as_str() {
                Some(msg) if msg.ends_with("late delivery") => {
                    send(
                        json!({"type":"assistant","message":{"content":[{"type":"text","text":"Closed."}]}}),
                    );
                    wait_for_release_steer(".");
                    send(json!({"type":"result","result":"Closed."}));
                    continue;
                }
                Some(msg) if msg.ends_with("new direction after final") => {
                    assert!(args.windows(2).any(|a| a == ["--resume", "claude-test"]));
                    "Received late direction.".into()
                }
                Some(msg) if msg.ends_with("unsupported claude control") => {
                    send(
                        json!({"type":"control_request","request_id":"approval","request":{"subtype":"unknown"}}),
                    );
                    "Moved on".into()
                }
                Some(msg) if msg.ends_with("question in result") => {
                    send(
                        json!({"type":"assistant","message":{"content":[{"type":"text","text":"Checking the layout."}]}}),
                    );
                    send(
                        json!({"type":"result","result":"NEEDS_INPUT\nWhich layout?\nA) Narrow\nB) Wide"}),
                    );
                    continue;
                }
                Some(msg) if msg.ends_with("question in blocks") => {
                    send(json!({"type":"assistant","message":{"content":[
                        {"type":"text","text":"NEEDS_INPUT"},
                        {"type":"text","text":"Which layout?"},
                        {"type":"text","text":"A) Narrow\nB) Wide"}
                    ]}}));
                    send(json!({"type":"result"}));
                    continue;
                }
                Some(msg) if msg.ends_with("proposal in result") => {
                    send(
                        json!({"type":"assistant","message":{"content":[{"type":"text","text":"Inspecting."}]}}),
                    );
                    send(json!({"type":"result","result":"HYDRADEK_IMPLEMENT Align the fields"}));
                    continue;
                }
                Some(msg) if msg.contains(r#""goal":"review after login""#) => {
                    if std::path::Path::new("../../../needs-sign-in").exists() {
                        send(
                            json!({"type":"result","is_error":true,"result":"Failed to authenticate: OAuth session expired and could not be refreshed"}),
                        );
                        continue;
                    }
                    assert!(args.windows(2).any(|a| a == ["--resume", "claude-test"]));
                    "Verdict: READY\nIndependent review recovered. Blast radius unchanged.".into()
                }
                Some("/tools:inspect hello world") => {
                    assert!(args.windows(2).any(|a| a[0] == "--append-system-prompt"
                        && a[1].contains("Never push directly")
                        && !a[1].contains("hello world")));
                    "Native Claude command received".into()
                }
                Some("/compact" | "/compact retain parser") => {
                    assert!(args.windows(2).any(|a| a == ["--resume", "claude-test"]));
                    send(json!({"type":"system","subtype":"compact_boundary"}));
                    "Summary retained".into()
                }
                Some(msg) if msg.ends_with("context sample") => {
                    send(
                        json!({"type":"user","message":{"content":[{"type":"tool_result","content":[{"type":"text","text":"secret tool answer"}]}]}}),
                    );
                    "Context sample".into()
                }
                Some(msg) if msg.ends_with("inspect layout") => {
                    "HYDRADEK_IMPLEMENT Align the fields".into()
                }
                Some(msg) if msg.ends_with("Align the fields") => {
                    assert!(msg.contains("HydraDek recorded user approval"));
                    assert!(args.windows(2).any(|a| a == ["--resume", "claude-test"]));
                    "Resumed approved change".into()
                }
                Some(msg) if msg.contains("HYDRADEK_RESEARCH") => {
                    assert!(
                        args.windows(2)
                            .any(|p| p == ["--permission-mode", "dontAsk"])
                    );
                    assert!(
                        args.windows(2)
                            .any(|p| p == ["--tools", "Read,Glob,Grep,WebSearch,WebFetch"])
                    );
                    "HYDRADEK_IMPLEMENT Add the proposed panel".into()
                }
                Some(msg) if msg.ends_with("weekly quota") => {
                    for (kind, used) in [
                        ("seven_day", 0.37),
                        ("seven_day_sonnet", 0.73),
                        ("five_hour", 0.09),
                    ] {
                        send(
                            json!({"type":"rate_limit_event","rate_limit_info":{"rateLimitType":kind,"utilization":used}}),
                        );
                    }
                    "Weekly sample".into()
                }
                Some(msg) if msg.ends_with("lose connection") => {
                    assert!(
                        !args.contains(&"--resume".into()),
                        "replayed original request"
                    );
                    send(json!({"type":"system","subtype":"api_retry","error":"connection_error"}));
                    send(
                        json!({"type":"result","is_error":true,"result":"Connection error: ECONNRESET","modelUsage":{"claude-mock":{"contextWindow":200000}}}),
                    );
                    continue;
                }
                Some(msg) if msg.contains("Resume the previous request") => {
                    assert!(args.windows(2).any(|a| a == ["--resume", "claude-test"]));
                    "Reconnected to Claude".into()
                }
                Some(msg) if msg.starts_with("Write a ") => {
                    assert!(args.contains(&"--no-session-persistence".into()));
                    assert!(args.contains(&"--tools".into()));
                    submit_text(msg)
                }
                Some(msg)
                    if msg.contains("HYDRADEK_LIVE_CHECK_IN")
                        || msg.ends_with("flow-parallel")
                        || flow_marker("flow-started").exists() =>
                {
                    if msg.contains("HYDRADEK_LIVE_CHECK_IN") {
                        assert!(args.windows(2).any(|a| a == ["--tools", ""]));
                        assert!(!args.iter().any(|a| a.contains("_repo_tools")));
                    }
                    flow_reply(
                        msg,
                        args.windows(2).any(|a| a == ["--resume", "claude-test"]),
                    )
                    .unwrap()
                    .into()
                }
                Some(msg) if let Some(reply) = gate_reply(msg) => reply.into(),
                Some(msg) if msg.ends_with("remove the old name first") => {
                    assert!(args.windows(2).any(|a| a == ["--resume", "claude-test"]));
                    assert!(msg.contains("No approval or denial was given"));
                    "Rechecking names.".into()
                }
                Some(msg) if msg.ends_with("ship-staged") => {
                    "Ready.\nNEEDS_INPUT\nHYDRADEK_PUSH api".into()
                }
                Some(msg) if msg.ends_with("report-question") => REPORT.into(),
                Some(msg) if msg.contains("Complete only this operation") => {
                    assert!(args.contains(&"--disallowedTools".to_owned()));
                    assert!(msg.contains("inspect docs"));
                    assert!(args.windows(2).any(|p| p == ["--model", "claude-mock"]));
                    "Docs checked".into()
                }
                Some(msg) if msg.contains("Pending on snapshot #") => discussion(msg),
                _ if content.is_array() => "Claude verified image".into(),
                _ => "Claude mock answer".into(),
            };
            let mut blocks = vec![json!({"type":"thinking","thinking":"ignore this"})];
            if response == "Docs checked" {
                blocks.push(json!({"type":"text","text":"## Summary\nDocs checked"}));
                blocks.push(json!({"type":"text","text":"## Full report\nChecked every example."}));
            } else {
                blocks.push(json!({"type":"text","text":response}));
            }
            send(
                json!({"type":"assistant","message":{"usage":{"input_tokens":50,"cache_creation_input_tokens":10,"cache_read_input_tokens":30,"output_tokens":8},"content":blocks}}),
            );
            send(
                json!({"type":"result","usage":{"input_tokens":145,"output_tokens":8},"modelUsage":{"claude-mock":{"contextWindow":200000},"other":{"contextWindow":10000}}}),
            );
            continue;
        }
        if id == "permission" {
            assert_eq!(v["result"]["decision"], "decline");
            say("Denied command");
            finish();
            continue;
        }
        match v["method"].as_str().unwrap_or_default() {
            "initialize" => {
                let home = std::path::PathBuf::from(std::env::var_os("CODEX_HOME").unwrap());
                assert!(home.join("sessions").is_dir());
                assert!(home.join("auth.json").symlink_metadata().is_err());
                assert!(std::env::var_os("CODEX_THREAD_ID").is_none());
                assert!(std::env::var_os("CODEX_SESSION_ID").is_none());
                send(json!({"id":id,"result":{}}))
            }
            "skills/list" => {
                let path = std::env::current_dir().unwrap().join("SKILL.md");
                send(json!({"id":id,"result":{"data":[{"skills":[
                    {"name":"parse-log","path":path,"enabled":true,"description":"Investigate parsing"},
                    {"name":"parse-secret","path":path,"enabled":false,"description":"Hidden skill"}
                ]}]}}))
            }
            "thread/compact/start" => {
                assert_eq!(resumed.as_deref(), Some("lead-session"));
                assert_eq!(p["threadId"], "lead-session");
                send(json!({"id":id,"result":{}}));
                send(json!({"method":"turn/started","params":{"turn":{"id":"compact-test"}}}));
                finish()
            }
            "review/start" => {
                assert_eq!(p["delivery"], "inline");
                assert_eq!(p["target"]["type"], "custom");
                assert!(
                    p["target"]["instructions"]
                        .as_str()
                        .unwrap()
                        .ends_with("focus on retry")
                );
                send(
                    json!({"id":id,"result":{"turn":{"id":"review-test"},"reviewThreadId":"lead-session"}}),
                );
                send(
                    json!({"method":"item/completed","params":{"item":{"type":"exitedReviewMode","review":"No issues in retry."}}}),
                );
                finish()
            }
            "config/read" => send(
                json!({"id":id,"result":{"config":{"model":"mock","model_reasoning_effort":"high"}}}),
            ),
            "model/list" => send(
                json!({"id":id,"result":{"data":[{"model":"mock","isDefault":true,"defaultReasoningEffort":"high","supportedReasoningEfforts":[{"reasoningEffort":"high"}]}]}}),
            ),
            "thread/start" | "thread/resume" => {
                check_in = p["ephemeral"] != true && p["sandbox"] == "read-only";
                let research = check_in
                    && args
                        .iter()
                        .any(|s| s.contains("mcp_servers.hydradek_repos"));
                check_in &= !research;
                if check_in {
                    assert_eq!(v["method"], "thread/resume");
                    assert!(
                        !args
                            .iter()
                            .any(|s| s.contains("mcp_servers.hydradek_repos"))
                    );
                }
                if p["ephemeral"] == true || check_in || research {
                    assert_eq!(p["sandbox"], "read-only");
                    assert_eq!(p["approvalPolicy"], "never");
                } else {
                    assert_eq!(p["sandbox"], "workspace-write");
                    assert_eq!(p["approvalPolicy"], "on-request");
                }
                // The role fixtures honor their configured model. Other requests
                // simulate a provider substituting its own default.
                let model = p["model"]
                    .as_str()
                    .filter(|name| name.ends_with("-model"))
                    .unwrap_or("mock");
                resumed = (v["method"] == "thread/resume")
                    .then(|| p["threadId"].as_str().unwrap().to_owned());
                let thread = if model == "continuity-model" {
                    "review-session"
                } else {
                    "lead-session"
                };
                send(
                    json!({"id":id,"result":{"thread":{"id":thread},"model":model,"reasoningEffort":"high"}}),
                )
            }
            "turn/start" => {
                let msg = p["input"][0]["text"].as_str().unwrap();
                assert_eq!(check_in, msg.contains("HYDRADEK_LIVE_CHECK_IN"));
                if msg.ends_with("reject before start")
                    && !std::path::Path::new("rejected").exists()
                {
                    std::fs::write("rejected", "").unwrap();
                    send(
                        json!({"id":id,"error":{"message":"error sending request: DNS lookup failed"}}),
                    );
                    continue;
                }
                send(json!({"id":id,"result":{"turn":{"id":"active-turn"}}}));
                send(
                    json!({"method":"item/completed","params":{"item":{"type":"reasoning","text":"ignore this"}}}),
                );
                send(
                    json!({"method":"thread/tokenUsage/updated","params":{"threadId":"lead-session","tokenUsage":{"total":{"totalTokens":1100},"last":{"totalTokens":800},"modelContextWindow":128000}}}),
                );
                send(
                    json!({"method":"thread/tokenUsage/updated","params":{"threadId":"lead-session","tokenUsage":{"total":{"totalTokens":1200},"last":{"totalTokens":320},"modelContextWindow":128000}}}),
                );
                send(
                    json!({"method":"thread/tokenUsage/updated","params":{"threadId":"different-thread","tokenUsage":{"total":{"totalTokens":9000},"last":{"totalTokens":5600},"modelContextWindow":32000}}}),
                );
                if msg.contains("HYDRADEK_RESEARCH") {
                    if msg.ends_with("propose worker") {
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Coder","goal":"Add the proposed panel"}"#,
                        )
                    } else if msg.ends_with("idea only") {
                        say("Consider these options.")
                    } else {
                        say("HYDRADEK_IMPLEMENT Add the proposed panel")
                    }
                    finish();
                } else if msg.ends_with("inspect layout") {
                    say("I’ll compare the layout.");
                    say("HYDRADEK_IMPLEMENT Align the fields");
                    finish();
                } else if msg.ends_with("Align the fields") {
                    assert!(msg.contains("HydraDek recorded user approval"));
                    assert_eq!(resumed.as_deref(), Some("lead-session"));
                    say("Resumed approved change");
                    finish();
                } else if msg.ends_with("question in result") {
                    say("Checking the layout.");
                    send(
                        json!({"method":"turn/completed","params":{"turn":{"status":"completed","items":[
                            {"type":"agentMessage","phase":"final_answer","text":"NEEDS_INPUT\nWhich layout?\nA) Narrow\nB) Wide"}
                        ]}}}),
                    );
                } else if msg.ends_with("commentary only") {
                    send(
                        json!({"method":"item/completed","params":{"item":{"type":"agentMessage","phase":"commentary","text":"I will check."}}}),
                    );
                    finish();
                } else if msg.ends_with("empty decision") {
                    say("Finished checking.\nNEEDS_INPUT");
                    finish();
                } else if msg.ends_with("empty native") {
                    send(
                        json!({"method":"item/tool/requestUserInput","id":"empty","params":{"questions":[]}}),
                    );
                    say("Moved on");
                    finish();
                } else if msg.ends_with("colon decision") {
                    say("Checked.\nNEEDS_INPUT: Which layout?\nA) Narrow\nB) Wide");
                    finish();
                } else if msg.ends_with("orphan push") {
                    say("HYDRADEK_PUSH api");
                    finish();
                } else if msg.ends_with("unexpected request") {
                    send(
                        json!({"method":"item/unknown/requestApproval","id":"future","params":{}}),
                    );
                    say("Moved on");
                    finish();
                } else if msg.ends_with("superseded proposal") {
                    say("HYDRADEK_IMPLEMENT Align the fields");
                    say("I will wait.");
                    finish();
                } else if msg.ends_with("late delivery") {
                    send(
                        json!({"method":"item/completed","params":{"item":{"type":"agentMessage","phase":"final_answer","text":"Closed."}}}),
                    );
                    wait_for_release_steer(".");
                    finish();
                } else if msg.ends_with("new direction after final") {
                    assert_eq!(resumed.as_deref(), Some("lead-session"));
                    say("Received late direction.");
                    finish();
                } else if msg.ends_with("empty proposal") {
                    say("HYDRADEK_IMPLEMENT");
                    finish();
                } else if msg.ends_with("expire pair") {
                    say(
                        r#"HYDRADEK_SPECIALIST [{"operation":"Reviewer","name":"Rules","goal":"review after login"},{"operation":"Reviewer","name":"Coverage","fresh":true,"goal":"review after login"}]"#,
                    );
                    finish();
                } else if msg.ends_with("expire reviewer") {
                    say(
                        r#"HYDRADEK_SPECIALIST {"operation":"Reviewer","name":"Rules","goal":"review after login"}"#,
                    );
                    finish();
                } else if msg.contains(r#""goal":"review after login""#)
                    && msg.contains("Your assigned operation is Reviewer.")
                {
                    if std::path::Path::new("../../../needs-sign-in").exists()
                        || std::path::Path::new("../../../reject-again").exists()
                    {
                        send(
                            json!({"method":"turn/completed","params":{"turn":{"status":"failed","error":{"message":"401 Unauthorized","codexErrorInfo":"unauthorized"}}}}),
                        );
                        continue;
                    }
                    assert_eq!(resumed.as_deref(), Some("lead-session"));
                    say("Verdict: READY\nIndependent review recovered. Blast radius unchanged.");
                    finish();
                } else if msg.contains("Subtask results after sign-in.")
                    || msg.contains("Verify these helper results")
                        && msg.contains("Independent review recovered")
                {
                    assert!(msg.contains("Independent review recovered"));
                    say("Leader received review.");
                    finish();
                } else if msg.contains("Verify these helper results")
                    && msg.contains("sign-in deferred")
                {
                    say("Waiting for account.");
                    finish();
                } else if msg.ends_with("Plan the import") {
                    assert!(msg.contains("Plan only. Do not implement") && msg.contains("spec.md"));
                    say("Plan received");
                    finish();
                } else if msg.ends_with("Investigate this log") {
                    assert!(msg.contains("$parse-log") && msg.contains("Never push directly"));
                    assert_eq!(p["input"][1]["type"], "skill");
                    assert_eq!(p["input"][1]["name"], "parse-log");
                    assert!(
                        p["input"][1]["path"]
                            .as_str()
                            .unwrap()
                            .ends_with("SKILL.md")
                    );
                    say("Skill invocation received");
                    finish();
                } else if msg.ends_with("context sample") {
                    send(
                        json!({"method":"item/completed","params":{"item":{"type":"commandExecution","id":"9","aggregatedOutput":"secret tool answer","exitCode":0}}}),
                    );
                    send(
                        json!({"method":"thread/tokenUsage/updated","params":{"threadId":"lead-session","tokenUsage":{"last":{"totalTokens":64000,"inputTokens":60000,"cachedInputTokens":48000,"outputTokens":4000},"modelContextWindow":128000}}}),
                    );
                    say("Context sample");
                    finish();
                } else if msg.ends_with("weekly quota") {
                    send(
                        json!({"method":"account/rateLimits/updated","params":{"rateLimits":{"limitId":"codex","primary":{"usedPercent":7,"windowDurationMins":300},"secondary":{"usedPercent":42,"windowDurationMins":10080}}}}),
                    );
                    say("Weekly sample");
                    finish();
                } else if msg.ends_with("reject before start") {
                    assert!(
                        resumed.is_none(),
                        "tried to resume a thread that never started"
                    );
                    say("Original prompt received");
                    finish();
                } else if msg.ends_with("native retry") {
                    send(
                        json!({"method":"error","params":{"threadId":"lead-session","willRetry":true,"error":{"message":"Reconnecting... 1/5","additionalDetails":"stream disconnected before completion"}}}),
                    );
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    say("Provider recovered");
                    finish();
                } else if msg.ends_with("lose connection") || msg.ends_with("drop during tool") {
                    assert!(resumed.is_none(), "replayed original request");
                    say("Saved partial progress");
                    if msg.ends_with("drop during tool") {
                        send(
                            json!({"method":"item/started","params":{"item":{"type":"commandExecution","id":"busy"}}}),
                        );
                    }
                    send(
                        json!({"method":"turn/completed","params":{"turn":{"status":"failed","error":{"message":"stream disconnected before completion"}}}}),
                    );
                } else if msg.contains("Resume the previous request") {
                    assert_eq!(resumed.as_deref(), Some("lead-session"));
                    assert_eq!(p["input"].as_array().unwrap().len(), 1);
                    assert!(msg.contains("Never repeat"));
                    if !std::path::Path::new("wait-for-steer").exists() {
                        say("Reconnected to Codex");
                        finish();
                    }
                } else if msg.ends_with("invalid auth") {
                    send(
                        json!({"method":"turn/completed","params":{"turn":{"status":"failed","error":{"message":"authentication failed while sending request"}}}}),
                    );
                } else if msg.starts_with("Write a ") {
                    assert_eq!(p["model"], "mock");
                    assert_eq!(p["effort"], "high");
                    say(&submit_text(msg));
                    finish();
                } else if msg.contains("Pending on snapshot #") {
                    say(
                        "HYDRADEK_REVIEW {\"thread\":1,\"kind\":\"fixed\",\"body\":\"intermediate only\"}",
                    );
                    say(&discussion(msg));
                    finish();
                } else if !check_in && msg.ends_with("change tray color [Image #1]") {
                    assert!(resumed.is_some() && msg.contains("New direction from the user"));
                    assert!(msg.contains("Release on hold"));
                    assert_eq!(p["input"].as_array().unwrap().len(), 2);
                    verify_image(&p["input"][1]);
                    say("Replanning with the tray screenshot.");
                    finish();
                } else if msg.ends_with("  check\n\timage [Image #1]  \n") {
                    assert!(msg.contains(".hydradek-attachments/"));
                    verify_image(&p["input"][1]);
                    say("Codex verified image");
                    finish();
                } else if msg.ends_with("observe the serial port") {
                    assert_eq!(p["model"], "watcher-model");
                    assert!(msg.contains("You are the Watcher"));
                    send(
                        json!({"method":"item/started","params":{"item":{"type":"commandExecution","id":"17","command":"echo HYDRADEK_STATUS"}}}),
                    );
                    for s in [
                        "secret line\nHYDRADEK_STA",
                        "TUS Starting VM\nHYDRADEK_STATUS Booted\nHYDRADEK_STATUS Ready",
                    ] {
                        send(
                            json!({"method":"item/commandExecution/outputDelta","params":{"itemId":"17","delta":s}}),
                        );
                    }
                    send(
                        json!({"method":"item/completed","params":{"item":{"type":"commandExecution","id":"17","exitCode":0}}}),
                    );
                } else if msg.ends_with("monitor") {
                    send(
                        json!({"method":"item/started","params":{"item":{"type":"commandExecution","id":"1","command":"echo HYDRADEK_STATUS"}}}),
                    );
                    for s in ["private output\nHYDRADEK_", "STATUS p95 32ms\n"] {
                        send(
                            json!({"method":"item/commandExecution/outputDelta","params":{"itemId":"1","delta":s}}),
                        )
                    }
                } else if msg.ends_with("remove the old name first") {
                    assert_eq!(resumed.as_deref(), Some("lead-session"));
                    assert!(msg.contains("No approval or denial was given"));
                    say("Rechecking names.");
                    finish();
                } else if msg.ends_with("see revised icon [Image #1]") {
                    assert_eq!(resumed.as_deref(), Some("lead-session"));
                    assert!(msg.contains("No approval or denial was given"));
                    assert_eq!(p["input"].as_array().unwrap().len(), 2);
                    verify_image(&p["input"][1]);
                    say("Revised icon received.");
                    finish();
                } else if msg.ends_with("use the second example") {
                    assert!(msg.contains("review the first example"));
                    assert_eq!(msg.matches("use the second example").count(), 1);
                    say("Both messages received.");
                    finish();
                } else if msg.ends_with("already chose local") {
                    assert_eq!(resumed.as_deref(), Some("lead-session"));
                    assert!(msg.contains("Ask again only if"));
                    assert!(
                        msg.contains("Which environment?") || msg.contains("How should I create")
                    );
                    say("Local selected.");
                    finish();
                } else if msg.ends_with("native input now")
                    || msg.contains(r#""goal":"test native question""#)
                {
                    say("Tests found two targets.");
                    send(
                        json!({"method":"item/tool/requestUserInput","id":"question","params":{"questions":[
                            {"id":"env","question":"Which environment?","options":[{"label":"Staging"},{"label":"Local"}]},
                            {"id":"mode","question":"Which mode?","options":[{"label":"Quick"},{"label":"Complete"}]}
                        ]}}),
                    );
                } else if msg.ends_with("watch failing service") {
                    say("Heartbeat missing for five minutes.");
                    send(
                        json!({"method":"turn/completed","params":{"turn":{"status":"failed","error":{"message":"Service log inaccessible"}}}}),
                    );
                } else if msg.ends_with("approval")
                    || msg.contains(r#""goal":"test command consent""#)
                {
                    send(
                        json!({"method":"item/commandExecution/requestApproval","id":"permission","params":{"command":"fixture example"}}),
                    );
                } else {
                    if let Some(answer) =
                        flow_reply(msg, resumed.is_some()).or_else(|| gate_reply(msg))
                    {
                        say(answer)
                    } else if msg.ends_with("ship-staged") {
                        say(
                            "Ready.\nNEEDS_INPUT\nHYDRADEK_PUSH api\nHYDRADEK_COMMIT Add the firmware package",
                        )
                    } else if msg.ends_with("report-question") {
                        say(REPORT);
                        if msg.ends_with("pause after report-question") {
                            wait_for_release_steer(".");
                        }
                    } else if msg.ends_with("check-context") {
                        assert!(!msg.contains("PRIVATE"));
                        if msg.contains("SHARED-SECOND") {
                            assert!(!msg.contains("SHARED-FIRST") && !msg.contains("TEST-GOAL"));
                            say("Delta received")
                        } else if msg.contains("SHARED-FIRST") {
                            assert!(msg.contains("TEST-GOAL"));
                            say("Initial context received")
                        } else {
                            assert!(!msg.contains("Task context") && !msg.contains("TEST-GOAL"));
                            say("No update")
                        }
                    } else if msg.ends_with("Evaluation") {
                        assert_eq!(p["model"], "mock");
                        assert_eq!(p["effort"], "high");
                        say(
                            "NEEDS_INPUT\nWhat would you like me to evaluate, and which repository or feature should I focus on?\n\n- Code quality and architecture\n- Bugs and correctness\n- Test coverage and performance\n- Overall project assessment",
                        )
                    } else if msg.ends_with("direct-check") {
                        assert_eq!(p["model"], "mock");
                        assert_eq!(p["effort"], "high");
                        assert!(msg.contains("Do not delegate."));
                        assert!(!msg.contains("HYDRADEK_SPECIALIST"));
                        say("Direct model completed")
                    } else if msg.ends_with("detailed-handoff") {
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Tester","name":"Evidence","goal":"inspect detailed evidence"}"#,
                        )
                    } else if msg.ends_with("watch-handoff") {
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Watcher","name":"Evidence","goal":"observe detailed evidence","wait":true}"#,
                        )
                    } else if msg.ends_with("observe detailed evidence")
                        || msg.contains(r#""goal":"inspect detailed evidence""#)
                    {
                        assert!(msg.contains("## Full report") && msg.contains("## Summary"));
                        say(&format!(
                            "## Summary\nThe last check failed. Hold release.\n\n## Full report\n\n{}\nFINAL EVIDENCE",
                            "Device measurements.\n".repeat(180)
                        ))
                    } else if msg.contains("The last check failed. Hold release.") {
                        assert!(
                            msg.contains("Verify these helper results")
                                || msg.contains("Your monitor finished.")
                        );
                        assert!(
                            !msg.contains("Device measurements.")
                                && !msg.contains("FINAL EVIDENCE")
                        );
                        let link = msg
                            .split_once("[Full report](")
                            .unwrap()
                            .1
                            .split_once(')')
                            .unwrap()
                            .0;
                        assert!(link.starts_with(".hydradek-reports/Evidence-"));
                        let full = std::fs::read_to_string(link).unwrap();
                        assert!(full.len() > 2400 && full.ends_with("FINAL EVIDENCE"));
                        say("Lead read the final evidence")
                    } else if msg.ends_with("mixed-one-slot") {
                        say(
                            r#"HYDRADEK_SPECIALIST [{"operation":"Watcher","name":"Quick","goal":"fast watch success"},{"operation":"Tester","goal":"check code"}]"#,
                        )
                    } else if msg.ends_with("grouped-watchers") {
                        say(
                            r#"HYDRADEK_SPECIALIST [{"operation":"Watcher","name":"Boot","goal":"observe the serial port","wait":true,"wait_group":"boot"},{"operation":"Watcher","name":"Quick","goal":"fast watch success","wait":true,"wait_group":"immediate"}]"#,
                        )
                    } else if msg.ends_with("fast watch success") {
                        say("Ready now")
                    } else if msg.contains("Group immediate finished.")
                        && msg.contains("Your monitor finished.")
                    {
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Reviewer","name":"Next","goal":"read the first result"}"#,
                        )
                    } else if msg.contains("Your assigned operation is Reviewer.")
                        && msg.contains("read the first result")
                    {
                        say("First result reviewed.")
                    } else if msg.contains("Verify these helper results")
                        && msg.contains("First result reviewed.")
                    {
                        say("First group reviewed.")
                    } else if msg.ends_with("parallel-watches") {
                        say(
                            r#"HYDRADEK_SPECIALIST [{"operation":"Watcher","name":"Boot","goal":"observe the serial port","wait":true},{"operation":"Watcher","name":"Logs","goal":"watch undecided service"}]"#,
                        )
                    } else if msg.ends_with("background-question") {
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Watcher","name":"Logs","goal":"watch undecided service","wait":false}"#,
                        )
                    } else if msg.ends_with("background-failure") {
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Watcher","name":"Logs","goal":"watch failing service","wait":true}"#,
                        )
                    } else if msg.ends_with("background-consent") {
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Watcher","name":"Logs","goal":"check approval","wait":true}"#,
                        )
                    } else if msg.ends_with("watch undecided service") {
                        assert!(msg.contains("You were assigned by the Leader"));
                        say("No service selected.\nNEEDS_INPUT\nWhich service?\nA) API\nB) Web")
                    } else if msg.contains("Your monitor finished.") && msg.contains("Blocked.") {
                        assert!(
                            msg.contains("Resolve subtask blockers")
                                && msg.contains("HYDRADEK_SPECIALIST")
                        );
                        assert_eq!(p["model"], "leader-model");
                        if msg.contains("Service log inaccessible") {
                            assert!(msg.contains("Heartbeat missing for five minutes."));
                            say("Lead received service error")
                        } else {
                            assert!(msg.contains("No service selected.") && msg.contains("B) Web"));
                            say("Lead chose the API")
                        }
                    } else if msg.ends_with("boot-and-verify") {
                        assert!(msg.contains("ALWAYS assign monitoring"));
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Watcher","name":"Boot","goal":"observe the serial port","wait":true}"#,
                        )
                    } else if msg.contains("Your monitor finished.") {
                        assert!(msg.contains("Boot  Steering accepted"));
                        assert!(msg.contains("HYDRADEK_SPECIALIST"));
                        assert_eq!(p["model"], "leader-model");
                        say("Boot verified")
                    } else if msg.ends_with("review shared photo") {
                        assert_eq!(p["model"], "leader-model");
                        verify_shared_photo(msg, &p["input"]);
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Reviewer","name":"Photo","goal":"check local picture"}"#,
                        )
                    } else if msg.ends_with("review-retry-flow") {
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Reviewer","name":"Audit","goal":"inspect checkout retries"}"#,
                        )
                    } else if msg.contains("Verify these helper results")
                        && msg.contains("First audit ready")
                    {
                        assert!(msg.contains(
                            r#"["Audit","Reviewer","available","inspect checkout retries"]"#
                        ));
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Reviewer","name":"Verify","goal":"recheck retry logic"}"#,
                        )
                    } else if msg.ends_with("separate-opinion") {
                        assert!(
                            msg.contains(
                                r#"["Audit","Reviewer","available","recheck retry logic"]"#
                            )
                        );
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Reviewer","name":"Safety","goal":"check access controls","fresh":true}"#,
                        )
                    } else if msg.ends_with("pick-earlier-reviewer") {
                        assert!(
                            msg.contains(
                                r#"["Audit","Reviewer","available","recheck retry logic"]"#
                            )
                        );
                        assert!(msg.contains(
                            r#"["Safety","Reviewer","available","check access controls"]"#
                        ));
                        assert!(!msg.contains("PRIVATE"));
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Reviewer","name":"Safety","reuse":"Audit","goal":"confirm retry fix"}"#,
                        )
                    } else if msg.ends_with("blocked-workflow") {
                        std::fs::write(
                            "spec.md",
                            "# Parser\n## Planned blast radius\nParser crate only.",
                        )
                        .unwrap();
                        say(
                            r#"HYDRADEK_SPECIALIST [{"operation":"Reviewer","goal":"review parser"},{"operation":"Tester","goal":"verify parser"},{"operation":"Coder","goal":"blocked parser"}]"#,
                        )
                    } else if msg.ends_with("start-spec-workflow") {
                        assert!(msg.contains("Planned blast radius"));
                        assert!(!std::path::Path::new("spec.md").exists());
                        say(r#"HYDRADEK_SPECIALIST {"operation":"Coder","goal":"build parser"}"#)
                    } else if msg.contains("No jobs started. Write the task plan") {
                        assert_eq!(p["model"], "leader-model");
                        assert!(!std::path::Path::new("web/parser.rs").exists());
                        std::fs::write(
                            "spec.md",
                            "# Parser\n## Planned blast radius\nParser crate only. Low risk.",
                        )
                        .unwrap();
                        say(r#"HYDRADEK_SPECIALIST {"operation":"Coder","goal":"build parser"}"#)
                    } else if msg.ends_with("six-assignments") {
                        let requests: Vec<_> = (1..=6).map(|i| json!({
                            "operation": "Tester", "name": format!("Case{i}"), "goal": format!("batch case {i}")
                        })).collect();
                        say(&format!("HYDRADEK_SPECIALIST {}", json!(requests)))
                    } else if msg.contains("Verify these helper results")
                        && msg.contains("Batch checked")
                    {
                        assert_eq!(msg.matches("Batch checked").count(), 6);
                        assert!(msg.contains(r#""skipped":0"#));
                        say("All six results received")
                    } else if msg.ends_with("retry-until-verified")
                        || msg.ends_with("repeat-without-progress")
                        || (msg.contains("Verify these helper results")
                            && msg.contains("Iteration review"))
                    {
                        assert!(
                            (msg.contains("concurrent subtasks")
                                || msg.contains("End this turn without further delegation"))
                                && msg.contains("Never combine deployment")
                        );
                        assert!(!msg.contains("assignment(s) left"));
                        let retry = msg.contains("Iteration review");
                        if !retry {
                            std::fs::write("spec.md", "## Planned blast radius\nParser only.")
                                .unwrap();
                            if msg.ends_with("repeat-without-progress") {
                                std::fs::write("stuck", "").unwrap();
                            }
                        }
                        if retry && msg.contains("Regression passed") {
                            say(
                                "Verified locally.\nNEEDS_INPUT\nDeploy the parser update to staging?\nA) Deploy to staging\nB) Keep local",
                            )
                        } else {
                            // Deliberately ignore the final stop instruction in the stuck case.
                            say(
                                r#"HYDRADEK_SPECIALIST [{"operation":"Coder","name":"Parser","goal":"iteration code"},{"operation":"Tester","name":"Tests","goal":"iteration tests"},{"operation":"Reviewer","name":"Audit","goal":"iteration review"}]"#,
                            )
                        }
                    } else if msg.ends_with("crew-request") {
                        assert!(msg.contains("Proactively delegate"));
                        std::fs::write(
                            "spec.md",
                            "# Parser\n## Planned blast radius\nParser crate only.",
                        )
                        .unwrap();
                        say(
                            r#"HYDRADEK_SPECIALIST [{"operation":"Tester","goal":"verify changes","name":"Probe","model":"bypass"},{"operation":"Coder","goal":"fix parser","name":"Probe"},{"operation":"Reviewer","name":"two words","goal":"inspect changes"}]"#,
                        )
                    } else if msg.ends_with("cross-provider") {
                        assert!(args.contains(&"features.multi_agent=false".to_owned()));
                        say(
                            r#"HYDRADEK_SPECIALIST [{"operation":"Planner","name":"Docs","goal":"inspect docs"},{"operation":"Tester","name":"Checks","goal":"run unit suite"}]"#,
                        )
                    } else if msg.ends_with("native-question") {
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Tester","name":"Scope","goal":"test native question"}"#,
                        )
                    } else if msg.ends_with("command-consent") {
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Tester","name":"Scope","goal":"test command consent"}"#,
                        )
                    } else if msg.ends_with("child-question") {
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Tester","name":"Scope","goal":"pick coverage"}"#,
                        )
                    } else if msg.ends_with("nested-request") {
                        say(
                            r#"HYDRADEK_SPECIALIST {"operation":"Planner","name":"Sketch","goal":"try nesting"}"#,
                        )
                    } else if msg.ends_with("delegate") {
                        say(
                            "HYDRADEK_SPECIALIST {\"operation\":\"Tester\",\"goal\":\"check code\"}",
                        )
                    } else if msg.contains("Complete the same read-only review") {
                        assert_eq!(p["model"], "reviewer-model");
                        assert!(resumed.is_some());
                        say(
                            "Verdict: READY\nChecks verified. Blast radius was parser only, as planned. No downstream changes.",
                        )
                    } else if msg.contains("Complete only this operation") {
                        assert!(!msg.contains("Proactively delegate"));
                        if msg.contains(r#""goal":"batch case "#) {
                            say("Batch checked")
                        } else if msg.contains(r#""goal":"iteration code""#) {
                            if flow_marker("round-one").exists() {
                                assert!(resumed.is_some());
                                say("Second attempt")
                            } else {
                                std::fs::write(flow_marker("round-one"), "").unwrap();
                                say("First attempt")
                            }
                        } else if msg.contains(r#""goal":"iteration tests""#) {
                            if msg.contains("Second attempt") && !flow_marker("stuck").exists() {
                                say("Regression passed\nVerdict: READY")
                            } else {
                                say("Regression failed\nVerdict: BLOCK")
                            }
                        } else if msg.contains(r#""goal":"iteration review""#) {
                            assert!(msg.contains("Regression") && msg.contains("static_checks"));
                            say(
                                "Verdict: READY\nIteration review. Blast radius matches the parser.",
                            )
                        } else if msg.contains(r#""goal":"blocked parser""#) {
                            say("Cannot find the grammar.\nNEEDS_INPUT\nWhich grammar applies?")
                        } else if msg.contains(r#""goal":"build parser""#) {
                            assert_eq!(p["model"], "coder-model");
                            let spec = std::env::var_os("HYDRADEK_SPEC").unwrap();
                            assert_eq!(spec, std::env::var_os("HYDRADEK_PLAN").unwrap());
                            assert!(std::fs::read_to_string(spec).unwrap().contains("Low risk."));
                            std::fs::write("web/parser.rs", "parser").unwrap();
                            say("Parser written")
                        } else if msg.contains(r#""goal":"Write independent tests"#) {
                            assert!(msg.contains("Parser written"));
                            assert_eq!(p["model"], "tester-model");
                            assert_eq!(std::fs::read_to_string("web/parser.rs").unwrap(), "parser");
                            std::fs::write("web/parser_test.rs", "regression").unwrap();
                            say("Regression covered\nVerdict: READY")
                        } else if msg.contains(r#""goal":"Review the implementation and tests"#) {
                            assert!(msg.contains("static_checks") && msg.contains("Static checks"));
                            assert!(msg.contains("Regression covered"));
                            assert_eq!(p["model"], "reviewer-model");
                            assert_eq!(
                                std::fs::read_to_string("web/parser_test.rs").unwrap(),
                                "regression"
                            );
                            say("Checks verified")
                        } else if p["model"] == "continuity-model" {
                            assert!(!msg.contains("Existing subtasks ["));
                            if msg.contains(r#""goal":"inspect checkout retries""#) {
                                assert!(resumed.is_none());
                                say("First audit ready")
                            } else if msg.contains(r#""goal":"check access controls""#) {
                                assert!(resumed.is_none());
                                say("Independent opinion")
                            } else {
                                assert_eq!(resumed.as_deref(), Some("review-session"));
                                assert!(msg.contains(r#""name":"Audit""#));
                                say("Resumed audit")
                            }
                        } else if msg.contains("pick coverage") {
                            assert!(msg.contains("You were assigned by the Leader"));
                            say("Found a unit suite.\nNEEDS_INPUT\nWhich suite?\nA) Unit\nB) Full")
                        } else if msg.contains("try nesting") {
                            say(r#"HYDRADEK_SPECIALIST {"operation":"Tester","goal":"forbidden"}"#)
                        } else if msg.contains("verify changes") {
                            assert_eq!(p["model"], "tester-model");
                            assert_eq!(p["effort"], "low");
                            say("Tests passed\nVerdict: READY")
                        } else if msg.contains("fix parser") {
                            assert_eq!(p["model"], "coder-model");
                            say("Parsing fixed")
                        } else if msg.contains("check local picture") {
                            assert_eq!(p["model"], "reviewer-model");
                            verify_shared_photo(msg, &p["input"]);
                            say("Read shared photo")
                        } else if msg.contains("inspect changes") {
                            assert_eq!(p["model"], "reviewer-model");
                            say(
                                "Verdict: READY\nReview complete. Blast radius matches the parser crate.",
                            )
                        } else {
                            say("Specialist passed")
                        }
                    } else if msg.contains("Verify these helper results")
                        && msg.contains("Which grammar applies?")
                    {
                        assert!(msg.contains(r#""not_run":["Tester","Reviewer"]"#));
                        say("Parser blocked. Tests and review did not run.")
                    } else if msg.contains("Verify these helper results")
                        && msg.contains("Which suite?")
                    {
                        assert_eq!(p["model"], "leader-model");
                        assert!(
                            msg.contains("Resolve subtask blockers") && msg.contains("Blocked")
                        );
                        assert!(
                            msg.contains("Found a unit suite.")
                                && msg.contains("A) Unit")
                                && msg.contains("B) Full")
                        );
                        say("Lead selected unit tests from the plan")
                    } else if msg.contains("Verify these helper results")
                        && msg.contains("Which environment?")
                    {
                        assert_eq!(p["model"], "leader-model");
                        assert!(
                            msg.contains("Tests found two targets.") && msg.contains("Staging")
                        );
                        assert!(msg.contains("Which mode?") && msg.contains("Complete"));
                        say(
                            "I can infer the mode.\nNEEDS_INPUT\nWhere should I run the tests?\nA) Staging\nB) Local",
                        )
                    } else if msg.contains("Verify these helper results")
                        && msg.contains("Docs checked")
                    {
                        assert!(msg.contains("[Full report]("));
                        assert!(!msg.contains("Checked every example."));
                        assert!(msg.contains("Specialist passed"));
                        assert!(msg.ends_with("Only docs now"));
                        say("Checked both reports and steering")
                    } else if msg.contains("Verify these helper results")
                        && msg.contains("Tests passed")
                    {
                        assert_eq!(p["model"], "leader-model");
                        assert!(msg.contains("Parsing fixed") && msg.contains("Review complete"));
                        assert!(msg.contains("concurrent subtasks"));
                        say("Lead verified crew")
                    } else {
                        say("Lead completed")
                    }
                    finish();
                }
            }
            "turn/steer" => {
                assert_eq!(p["expectedTurnId"], "active-turn");
                if p["input"][0]["text"] != "steer" {
                    let text = p["input"][0]["text"].as_str().unwrap();
                    assert!(text.ends_with("  check\n\timage [Image #1]  \n"));
                    assert!(text.contains(".hydradek-attachments/"));
                    verify_image(&p["input"][1]);
                }
                send(json!({"id":id,"result":{}}));
                say("Steering accepted");
                finish();
            }
            _ => {}
        }
    }
}

fn verify_image(image: &Value) {
    assert_eq!(image["type"], "localImage");
    let data = std::fs::read(image["path"].as_str().unwrap()).unwrap();
    assert!(data.starts_with(b"\x89PNG"));
}

fn verify_shared_photo(prompt: &str, input: &Value) {
    assert!(prompt.contains(".hydradek-attachments/"));
    assert_eq!(input.as_array().unwrap().len(), 1, "no native image replay");
    let mut files = std::fs::read_dir(".hydradek-attachments").unwrap();
    let path = files.next().unwrap().unwrap().path();
    assert_eq!(
        std::fs::read(path).unwrap(),
        b"\x89PNG\r\n\x1a\nfixture photo"
    );
    assert!(files.next().is_none());
}
