use super::*;
use crate::metrics::WeeklyUsage;

// Use the ordinary account bucket. A second window may be shorter than a
// week, and a model-specific allowance can arrive after the account update.
pub(super) fn codex(payload: &Value) -> Option<WeeklyUsage> {
    let limits = payload["rateLimitsByLimitId"]
        .get("codex")
        .unwrap_or(&payload["rateLimits"]);
    if limits["limitId"].as_str().is_some_and(|id| id != "codex") {
        return None;
    }
    ["primary", "secondary"].into_iter().find_map(|window| {
        let row = &limits[window];
        if row["windowDurationMins"].as_u64()? != 7 * 24 * 60 {
            return None;
        }
        WeeklyUsage::new(row["usedPercent"].as_f64()?, row["resetsAt"].as_u64())
    })
}

pub(super) fn claude(info: &Value) -> Option<WeeklyUsage> {
    if info["rateLimitType"] != "seven_day" {
        return None;
    }
    let fraction = info["utilization"].as_f64()?;
    if !(0.0..=1.0).contains(&fraction) {
        return None;
    }
    WeeklyUsage::new(fraction * 100.0, info["resetsAt"].as_u64())
}

// The /usage report can have several weekly quotas. The "active" one may
// be model-specific. WK always represents the entire subscription.
pub(super) fn claude_report(report: &Value) -> Option<WeeklyUsage> {
    let row = report["rate_limits"]["limits"]
        .as_array()?
        .iter()
        .find(|r| {
            r["kind"] == "weekly_all"
                && r["scope"]["model"].is_null()
                && r["scope"]["surface"].is_null()
        })?;
    let percent = row["percent"].as_f64()?;
    if !(0.0..=100.0).contains(&percent) {
        return None;
    }
    let reset = match &row["resets_at"] {
        Value::Null => None,
        // Reuse the bundled SQLite ISO-8601 parser, including UTC offsets.
        Value::String(iso) => Some(
            rusqlite::Connection::open_in_memory()
                .ok()?
                .query_row("SELECT unixepoch(?1)", [iso], |r| r.get::<_, u64>(0))
                .ok()?,
        ),
        _ => return None,
    };
    WeeklyUsage::new(percent, reset)
}

// Use a separate, ephemeral CLI with no project settings, tools, or user
// content. Only invoke /usage when the CLI explicitly lists it as built-in.
fn read_claude(cmd: &mut Command) -> Result<Option<WeeklyUsage>> {
    let dir = tempfile::tempdir()?;
    cmd.current_dir(dir.path()).args([
        "--safe-mode",
        "--no-session-persistence",
        "--setting-sources",
        "user",
        "--tools",
        "",
    ]);
    remove_key_envs(cmd, ["ANTHROPIC_API_KEY", "OPENAI_API_KEY"].into_iter());
    let mut proc = Process::spawn(cmd)?;
    proc.write(json!({"type":"control_request","request_id":"weekly","request":{"subtype":"initialize","hooks":null}}))?;
    let mut sent = false;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(35) {
        let Some(v) = proc.packet()? else { continue };
        if !sent && v["response"]["request_id"] == "weekly" {
            let built_in = v["response"]["response"]["commands"]
                .as_array()
                .is_some_and(|commands| {
                    commands
                        .iter()
                        .any(|c| c["name"] == "usage" && c["builtin"] == true)
                });
            if !built_in {
                return Ok(None);
            }
            proc.write(claude_message("/usage", &[], "")?)?;
            sent = true;
        } else if sent && v["type"] == "assistant" && v["parent_tool_use_id"].is_null() {
            if let Some(usage) = claude_report(&v["usage_report"]) {
                return Ok(Some(usage));
            }
        } else if v["type"] == "result" {
            return Ok(None);
        }
    }
    Ok(None)
}

pub(crate) fn read_weekly(home: &Path, provider: &Provider) -> Result<Option<WeeklyUsage>> {
    ensure!(provider.url.is_empty(), "Subscription required");
    let mut cmd = cli(provider, home)?;
    if provider.claude {
        return read_claude(&mut cmd);
    }
    cmd.current_dir(home)
        .args(["-c", "mcp_servers={}", "app-server", "--listen", "stdio://"]);
    let mut proc = Process::spawn(&mut cmd)?;
    proc.initialize()?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        let Some(v) = proc.packet()? else { continue };
        if !v["method"].is_null() {
            continue;
        }
        if v["id"] == 1 && v["error"].is_null() {
            proc.write(json!({"method":"initialized","params":{}}))?;
            proc.rpc(
                "account/rateLimits/read",
                json!({"excludeResetCreditDetails":true}),
                2,
            )?;
        } else if v["id"] == 2 {
            return Ok(codex(&v["result"]));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn claude_subscription_skips_scoped_rows_and_honors_reset_dates() {
        let scoped = json!({"kind":"weekly_scoped","percent":85,"is_active":true,"scope":{"model":{"display_name":"Fable"}}});
        let report = |row: Value| json!({"rate_limits":{"limits":[{"kind":"session","percent":22},scoped,row]}});
        assert!(claude_report(&report(Value::Null)).is_none());
        let mut row = json!({"kind":"weekly_all","scope":null,"percent":17,"resets_at":"2099-12-27T18:00:00+00:00"});
        assert_eq!(
            claude_report(&report(row.clone())).unwrap().used(),
            Some(17)
        );
        row["resets_at"] = json!("2020-01-01T15:00:00-05:00");
        assert_eq!(claude_report(&report(row.clone())).unwrap().used(), None);
        row["resets_at"] = json!("bad");
        assert!(claude_report(&report(row)).is_none());
    }

    #[test]
    fn account_window_is_selected_by_duration_and_scope() {
        let week = json!({"windowDurationMins":10080,"usedPercent":32});
        let day = json!({"windowDurationMins":1440,"usedPercent":91});
        let account = json!({"rateLimits":{"primary":day,"secondary":day},"rateLimitsByLimitId":{"codex":{"primary":week}}});
        assert_eq!(codex(&account).unwrap().used(), Some(32));
        assert!(codex(&json!({"rateLimits":{"secondary":day}})).is_none());
        assert!(codex(&json!({"rateLimits":{"limitId":"other-model","secondary":week}})).is_none());
        assert!(codex(&json!({"rateLimits":{"secondary":{"usedPercent":18}}})).is_none());
        assert!(claude(&json!({"rateLimitType":"seven_day"})).is_none());
        assert_eq!(
            claude(&json!({"rateLimitType":"seven_day","utilization":0.0}))
                .unwrap()
                .used(),
            Some(0)
        );
    }
}
