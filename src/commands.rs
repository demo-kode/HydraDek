//! Only a command explicitly entered at the beginning of a prompt can run.
//! CLI metadata is descriptive. Never build a shell command from it.
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    Local,
    Plan,
    Compact,
    Review,
    Claude,
    Skill(PathBuf),
    Template(PathBuf),
}

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub name: String,
    pub original: Option<String>,
    pub skill: bool,
    pub description: String,
    pub action: Action,
}

#[derive(Clone, Debug)]
pub(crate) struct Invocation {
    pub provider: String,
    pub entry: Entry,
    pub args: String,
}

impl Entry {
    pub fn new(name: &str, description: &str, action: Action) -> Self {
        let description = description
            .chars()
            .filter(|c| !c.is_control())
            .take(180)
            .collect();
        Self {
            name: name.into(),
            original: None,
            skill: matches!(action, Action::Skill(_)),
            description,
            action,
        }
    }

    pub fn source(&self) -> &'static str {
        match self.action {
            Action::Local | Action::Plan => "HydraDek",
            Action::Claude => "Claude",
            Action::Skill(_) => "skill",
            Action::Template(_) => "prompt",
            Action::Compact | Action::Review => "Codex",
        }
    }
}

pub(crate) fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 160
        && name.chars().next().is_some_and(char::is_alphanumeric)
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || "-_:.".contains(c))
}

pub(crate) fn split(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix('/')?;
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let (name, tail) = rest.split_at(end);
    (name.is_empty() && tail.is_empty() || valid(name)).then(|| (name, tail.trim_start()))
}

// Slash prompts are user-authored Markdown. Interpolate arguments as literal
// text once. Never expand shell expressions, file inclusions or environment variables.
fn template(path: &Path) -> Result<String> {
    let info = fs::symlink_metadata(path)?;
    ensure!(
        info.is_file() && info.len() <= 256 * 1024,
        "Invalid or oversized prompt"
    );
    Ok(fs::read_to_string(path)?.replace("\r\n", "\n"))
}
fn parts(text: &str) -> (&str, &str) {
    text.strip_prefix("---\n")
        .and_then(|s| s.split_once("\n---\n"))
        .unwrap_or(("", text))
}
pub(crate) fn prompts(dir: &Path) -> Vec<Entry> {
    let mut entries = Vec::new();
    for item in fs::read_dir(dir).into_iter().flatten().flatten().take(512) {
        let path = item.path();
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let Some(name) = path
            .file_stem()
            .and_then(|v| v.to_str())
            .filter(|n| valid(n))
        else {
            continue;
        };
        let Ok(text) = template(&path) else { continue };
        let desc = parts(&text)
            .0
            .lines()
            .find_map(|line| line.strip_prefix("description:"))
            .map(|s| s.trim().trim_matches(['"', '\'']))
            .unwrap_or("Custom Codex prompt");
        entries.push(Entry::new(
            &format!("prompts:{name}"),
            desc,
            Action::Template(path),
        ));
    }
    entries
}
pub(crate) fn expand(path: &Path, args: &str) -> Result<String> {
    let source = template(path)?;
    let body = parts(&source).1.trim();
    ensure!(!body.is_empty(), "Empty prompt");
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    for c in args.chars() {
        match quote {
            Some(q) if q == c => quote = None,
            None if c == '"' || c == '\'' && word.is_empty() => quote = Some(c),
            None if c.is_whitespace() => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word))
                }
            }
            _ => word.push(c),
        }
    }
    if !word.is_empty() {
        words.push(word)
    }
    let mut used = false;
    let mut output = String::new();
    static FIELD: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\$(\$|[1-9]|[A-Z_][A-Z_0-9]*)").unwrap());
    let mut from = 0;
    for field in FIELD.find_iter(body) {
        output.push_str(&body[from..field.start()]);
        let key = &field.as_str()[1..];
        let value = match key {
            "$" => Some("$"),
            "ARGUMENTS" => Some(args),
            n if n.parse::<usize>().is_ok() => {
                words.get(n.parse::<usize>()? - 1).map(String::as_str)
            }
            k => words
                .iter()
                .filter_map(|s| s.split_once('='))
                .find_map(|(name, v)| (name == k).then_some(v)),
        };
        output.push_str(value.with_context(|| format!("Missing prompt argument {key}"))?);
        used |= key != "$";
        from = field.end();
        ensure!(output.len() <= 512 * 1024, "Expanded prompt is too long");
    }
    output.push_str(&body[from..]);
    if !used && !args.is_empty() {
        output.push_str("\n\n");
        output.push_str(args)
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_and_embedded_slashes_are_literal() {
        for text in [
            "//example",
            "/usr/bin/a",
            "/tmp/doc.md",
            "C:/a",
            "plain /compact",
            "a\n/compact",
            "/ test",
        ] {
            assert!(split(text).is_none(), "{text}");
        }
        assert_eq!(
            split("/plugin:test-x  abc\ndef"),
            Some(("plugin:test-x", "abc\ndef"))
        );
    }
    #[test]
    fn prompts_are_local_and_substitution_is_literal() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("check.md");
        fs::write(
            &file,
            "---\ndescription: Inspect\n---\n$1 / $ITEM / $$ / $ARGUMENTS",
        )?;
        let list = prompts(dir.path());
        assert_eq!(list[0].name, "prompts:check");
        assert_eq!(list[0].description, "Inspect");
        assert_eq!(
            expand(&file, "a ITEM=\"b $1\"")?,
            "a / b $1 / $ / a ITEM=\"b $1\""
        );
        assert!(expand(&file, "a").is_err());
        Ok(())
    }
}
