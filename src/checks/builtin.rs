//! One bounded pass over the captured files. These are intentionally narrow
//! lexical checks, not substitutes for a language server or advisory database.
use super::*;
use regex::Regex;
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    sync::LazyLock,
};

#[derive(Default)]
struct Scan {
    seen: usize,
    findings: usize,
    lines: Vec<String>,
    skipped: usize,
}
impl Scan {
    fn flag(&mut self, file: &Change, line: usize, reason: impl AsRef<str>) {
        self.findings += 1;
        if self.lines.len() < 20 {
            let diagnostic = format!("- {}:{line}   {}", file.path, reason.as_ref());
            self.lines.push(
                diagnostic
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(384)
                    .collect(),
            );
        }
    }
    fn result(self, scope: &str) -> ResultLine {
        let status = if self.findings > 0 {
            Outcome::Flag
        } else if self.seen == 0 || self.skipped > 0 {
            Outcome::Gap
        } else {
            Outcome::Pass
        };
        let mut label = format!(
            "{scope}   {} checked   {} findings",
            self.seen, self.findings
        );
        if self.skipped > 0 {
            label.push_str(&format!("   {} skipped", self.skipped));
        }
        if self.findings > self.lines.len() {
            label.push_str("   First 20 shown");
        }
        ResultLine {
            exit: None,
            status,
            label,
            detail: self.lines.join("\n"),
        }
    }
}

static FUNCTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?:\b(?:fn|func|def|function)\s+(?:\([^)]*\)\s*)?[\w$]+|=>\s*\{|\b[\w$]+\s*\([^;{}]*\)\s*(?:const\s*)?\{\s*$)"
).unwrap()
});
static BRANCH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:if|elif|while|for|case|catch|except|and|or)\b|&&|\|\|").unwrap()
});
static EXIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:return|throw|raise|break|continue)\b").unwrap());

// Strip common strings and comments before counting branches. Preserve offsets
// for diagnostics and use original text (including literals) for duplication.
fn code(line: &str, python: bool, block: &mut bool) -> String {
    let mut output = String::new();
    let mut chars = line.chars().peekable();
    let mut quote = None;
    while let Some(c) = chars.next() {
        if *block {
            if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                *block = false;
                output.push(' ');
            }
        } else if let Some(end) = quote {
            if c == '\\' {
                chars.next();
            } else if c == end {
                quote = None;
            }
        } else if (python && c == '#') || (!python && c == '/' && chars.peek() == Some(&'/')) {
            break;
        } else if !python && c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            *block = true;
        } else if matches!(c, '\'' | '"' | '\u{60}') {
            output.push('s');
            quote = Some(c);
        } else {
            output.push(c)
        }
    }
    output
}

#[derive(Default)]
struct Duplicates {
    blocks: HashMap<u64, (usize, usize)>,
}
impl Duplicates {
    fn visit(&mut self, lines: &[(usize, &str)], file: usize, files: &[&Change], scan: &mut Scan) {
        let mut next = 0;
        for (offset, window) in lines.windows(8).enumerate() {
            if offset < next {
                continue;
            }
            let mut hash = DefaultHasher::new();
            for (_, line) in window {
                line.hash(&mut hash);
            }
            let first = window[0].0;
            if let Some(&(other, line)) = self.blocks.get(&hash.finish()) {
                if other != file || line + 8 <= first {
                    scan.flag(
                        files[file],
                        first,
                        format!("8 repeated lines from {}:{line}", files[other].path),
                    );
                    next = offset + 8;
                }
            } else if self.blocks.len() < 100_000 {
                self.blocks.insert(hash.finish(), (file, first));
            } else {
                scan.skipped += 1;
                break;
            }
        }
    }
}

fn dependencies(file: &Change, scan: &mut Scan) {
    if file.status == "D" {
        scan.flag(file, 1, "Lockfile removed");
        return;
    }
    if !file.new.note.is_empty() {
        scan.skipped += 1;
        return;
    }
    let text = &file.new.text;
    if file.path.ends_with("Cargo.lock") {
        // Inspect registry packages only. Local and Git packages use different metadata.
        if !text.lines().any(|l| l.trim() == "[[package]]") {
            scan.skipped += 1;
            return;
        }
        let mut checksum = false;
        let mut registry = None;
        for (n, line) in text.lines().chain(["[[package]]"]).enumerate() {
            let line = line.trim();
            if line == "[[package]]" {
                if let Some(i) = registry.take()
                    && !checksum
                {
                    scan.flag(file, i, "Missing or malformed registry checksum");
                }
                checksum = false;
            } else if line.starts_with("source = \"registry+") {
                registry = Some(n + 1);
            } else if let Some(value) = line.strip_prefix("checksum = ") {
                let value = value.trim_matches('"');
                checksum = value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit());
            }
        }
    } else {
        let Ok(lock) = serde_json::from_str::<serde_json::Value>(text) else {
            scan.flag(file, 1, "Invalid JSON lockfile");
            return;
        };
        let Some(packages) = lock["packages"].as_object() else {
            scan.skipped += 1;
            return;
        };
        for (name, pkg) in packages {
            let url = pkg["resolved"].as_str().unwrap_or_default();
            if url.starts_with("http://") {
                scan.flag(file, 1, format!("Insecure source for {name}"));
            }
            if url.starts_with("https://registry.npmjs.org/")
                && pkg["integrity"].as_str().unwrap_or_default().is_empty()
            {
                scan.flag(file, 1, format!("Missing integrity metadata for {name}"));
            }
        }
    }
    scan.seen += 1;
}

// A source-only edit can still depend on the repository's original lockfile.
// Limit extra reads to these two root files, never traverse the checkout.
fn root_locks(repo: &vcs::Repo, files: &[&Change], scan: &mut Scan) {
    for name in ["Cargo.lock", "package-lock.json"] {
        if files.iter().any(|f| f.repo == repo.name && f.path == name) {
            continue;
        }
        let path = repo.path.join(name);
        if !path.exists() {
            continue;
        }
        let mut raw = Vec::new();
        if vcs::linked(&path)
            || !path.is_file()
            || std::fs::File::open(&path)
                .and_then(|f| f.take(1_048_577).read_to_end(&mut raw))
                .is_err()
        {
            scan.skipped += 1;
            continue;
        }
        dependencies(
            &Change {
                path: name.into(),
                new: capture::Content::new(raw),
                ..Default::default()
            },
            scan,
        );
    }
}

pub(super) fn marker(line: &str) -> bool {
    line.starts_with("<<<<<<< ") || line.starts_with(">>>>>>> ")
}

pub(super) fn scan(
    repo: &vcs::Repo,
    files: &[&Change],
    cfg: &Settings,
    cancel: &mut impl FnMut() -> bool,
) -> Option<BTreeMap<Check, ResultLine>> {
    let enabled = |kind| {
        cfg.tools
            .get(&kind)
            .is_none_or(|t| t.enabled && t.command.is_empty())
    };
    let (mut lint, mut complexity, mut dead, mut duplication, mut deps) = (
        Scan::default(),
        Scan::default(),
        Scan::default(),
        Scan::default(),
        Scan::default(),
    );
    let mut duplicates = Duplicates::default();
    let mut budget = 16 * 1024 * 1024;
    if enabled(Dependencies) {
        root_locks(repo, files, &mut deps);
    }
    let source = [Lint, Complexity, DeadCode, Duplication]
        .into_iter()
        .any(enabled);
    for (idx, &file) in files.iter().enumerate() {
        if cancel() {
            return None;
        }
        if file.repo != repo.name {
            continue;
        }
        let path = Path::new(&file.path);
        if enabled(Dependencies)
            && matches!(
                path.file_name().and_then(|s| s.to_str()),
                Some("Cargo.lock" | "package-lock.json")
            )
        {
            if file.new.text.len() > budget {
                deps.skipped += 1;
            } else {
                budget -= file.new.text.len();
                dependencies(file, &mut deps);
            }
            continue;
        }
        if !source || file.status == "D" {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if !matches!(
            ext,
            "rs" | "js"
                | "jsx"
                | "ts"
                | "tsx"
                | "mjs"
                | "cjs"
                | "py"
                | "go"
                | "c"
                | "h"
                | "cc"
                | "cpp"
                | "hpp"
                | "cs"
                | "java"
                | "kt"
                | "swift"
        ) {
            continue;
        }
        if !file.new.note.is_empty() || file.new.text.len() > budget {
            for s in [&mut lint, &mut complexity, &mut dead, &mut duplication] {
                s.skipped += 1;
            }
            continue;
        }
        budget -= file.new.text.len();
        lint.seen += 1;
        dead.seen += 1;
        duplication.seen += 1;
        let python = ext == "py";
        let mut block = false;
        let mut exit_indent = None;
        let mut function = None;
        let mut lines = Vec::new();
        let mut depth = 0_usize;
        let finish = |(start, _, score): (usize, usize, usize), scan: &mut Scan| {
            scan.seen += 1;
            if score > 10 {
                scan.flag(
                    file,
                    start,
                    format!("Estimated complexity {score} (limit 10)"),
                );
            }
        };
        for (index, raw) in file.new.text.lines().enumerate() {
            if index % 1024 == 0 && cancel() {
                return None;
            }
            let n = index + 1;
            let trim = raw.trim_start();
            let indent = raw.len() - trim.len();
            if enabled(Lint) {
                if marker(trim) {
                    lint.flag(file, n, "Conflict marker");
                }
                if raw.ends_with([' ', '\t']) {
                    lint.flag(file, n, "Trailing whitespace");
                }
                if raw[..indent].contains(' ') && raw[..indent].contains('\t') {
                    lint.flag(file, n, "Mixed indentation");
                }
            }
            let clean = code(raw, python, &mut block);
            let text = clean.trim();
            if text.is_empty() {
                continue;
            }
            if enabled(Duplication) && text.len() > 2 {
                lines.push((n, raw.trim()));
            }
            if enabled(DeadCode) {
                if exit_indent == Some(indent)
                    && !text.starts_with(['}', ')', ']', '#'])
                    && !text.ends_with(':')
                    && !text.starts_with("case ")
                    && !text.starts_with("else")
                {
                    dead.flag(
                        file,
                        n,
                        "Possible unreachable statement after unconditional exit",
                    );
                }
                exit_indent = (EXIT.is_match(text)
                    && (python || text.ends_with(';') || ext == "go")
                    && !text.ends_with(['(', '[', '{', '\\']))
                .then_some(indent);
            }
            if !enabled(Complexity) {
                continue;
            }
            if python && function.is_some_and(|(_, level, _)| indent <= level) {
                finish(function.take().unwrap(), &mut complexity);
            }
            if function.is_none()
                && !BRANCH.is_match(text.split('(').next().unwrap_or(""))
                && FUNCTION.is_match(text)
            {
                function = Some((n, if python { indent } else { depth }, 1));
            }
            if let Some((_, _, score)) = &mut function {
                *score += BRANCH.find_iter(text).count();
                if ext == "rs" {
                    *score += text.matches("=>").count();
                }
            }
            if !python {
                for c in text.chars() {
                    match c {
                        '{' => depth += 1,
                        '}' => {
                            depth = depth.saturating_sub(1);
                            if function.is_some_and(|(_, level, _)| depth <= level) {
                                finish(function.take().unwrap(), &mut complexity);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some(f) = function {
            finish(f, &mut complexity);
        }
        if enabled(Duplication) {
            duplicates.visit(&lines, idx, files, &mut duplication);
        }
    }
    Some(BTreeMap::from([
        (Lint, lint.result("Source files")),
        (Complexity, complexity.result("Estimated functions")),
        (DeadCode, dead.result("Exit flow files")),
        (Duplication, duplication.result("8-line blocks by file")),
        (Dependencies, deps.result("Cargo/npm lockfiles")),
    ]))
}
