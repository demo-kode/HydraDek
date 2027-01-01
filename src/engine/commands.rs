use super::*;
use crate::commands::{self, Action, Entry};

pub(super) fn skill_roots(p: &Provider) -> Vec<PathBuf> {
    if !p.builtin_codex() {
        return Vec::new();
    }
    crate::codex_home::desktop_home()
        .ok()
        .map(|p| p.join("skills"))
        .filter(|p| p.is_dir())
        .into_iter()
        .collect()
}

fn read_claude(data: &Value) -> Vec<Entry> {
    data.as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let name = row["name"]
                .as_str()
                .or_else(|| row.as_str())?
                .trim_start_matches('/');
            if !commands::valid(name) {
                return None;
            }
            let description = format!(
                "{} {}",
                text(&row["argumentHint"]),
                text(&row["description"])
            );
            let mut entry = Entry::new(name, description.trim(), Action::Claude);
            entry.skill = row["builtin"] == false;
            Some(entry)
        })
        .collect()
}

fn read_codex(data: &Value) -> Vec<Entry> {
    let mut out = Vec::new();
    for item in data
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|d| d["skills"].as_array())
        .flatten()
    {
        let name = text(&item["name"]);
        let path = PathBuf::from(text(&item["path"]));
        if !commands::valid(name) || !path.is_absolute() || item["enabled"] == false {
            continue;
        }
        let description = item["shortDescription"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| text(&item["description"]));
        out.push(Entry::new(name, description, Action::Skill(path)))
    }
    out
}

// Initialize only. No agent turn, session, prompt, or API key is needed.
fn discover(home: &Path, cwd: &Path, p: &Provider, key_envs: &[String]) -> Result<Vec<Entry>> {
    let mut cmd = cli(p, home)?;
    remove_key_envs(&mut cmd, key_envs.iter().map(String::as_str));
    cmd.current_dir(cwd);
    if p.claude {
        cmd.args(["--setting-sources", "user", "--no-session-persistence"]);
        if !p.url.is_empty() {
            cmd.arg("--bare");
        }
    } else {
        cmd.args(["-c", "mcp_servers={}", "app-server", "--listen", "stdio://"]);
    }
    let mut proc = Process::spawn(&mut cmd)?;
    if p.claude {
        proc.write(json!({"type":"control_request","request_id":"commands","request":{"subtype":"initialize","hooks":null}}))?;
    } else {
        proc.initialize()?;
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(22) {
        let Some(v) = proc.packet()? else { continue };
        if p.claude {
            if v["response"]["request_id"] == "commands" {
                let commands = &v["response"]["response"]["commands"];
                ensure!(commands.is_array(), "No command list");
                return Ok(read_claude(commands));
            }
        } else {
            match v["id"].as_u64() {
                Some(1) => {
                    proc.write(json!({"method":"initialized","params":{}}))?;
                    let roots = skill_roots(p);
                    if !roots.is_empty() {
                        proc.rpc("skills/extraRoots/set", json!({"extraRoots":roots}), 2)?;
                        continue;
                    }
                }
                Some(2) => {}
                Some(3) => {
                    let rows = &v["result"]["data"];
                    ensure!(rows.is_array(), "No skill list");
                    return Ok(read_codex(rows));
                }
                _ => continue,
            }
            proc.rpc("skills/list", json!({"cwds":[cwd]}), 3)?;
        }
    }
    bail!("Command discovery timed out")
}

pub(crate) fn catalog(
    home: &Path,
    cwd: &Path,
    p: &Provider,
    key_envs: &[String],
) -> (Vec<Entry>, bool) {
    let mut extra = Vec::new();
    if p.builtin_codex()
        && let Ok(root) = crate::codex_home::desktop_home()
    {
        extra = commands::prompts(&root.join("prompts"));
    }
    let result = discover(home, cwd, p, key_envs);
    let failed = result.is_err();
    extra.extend(result.unwrap_or_default());
    extra.sort_by(|a, b| a.name.cmp(&b.name));
    extra.dedup_by(|a, b| a.name == b.name);
    (extra, failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_metadata_is_provider_specific() {
        let rows = read_claude(
            &json!([{"name":"plugin:summarize","description":"Explain","argumentHint":"<file>"},{"name":"bad\nname"}]),
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].description, "<file> Explain");
        let path = std::env::temp_dir().join("SKILL.md");
        let rows = read_codex(&json!([{"skills":[{"name":"a","enabled":false,"path":path},
            {"name":"b","enabled":true,"path":path,"description":"text"}]}]));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].action, Action::Skill(path));
    }
}
