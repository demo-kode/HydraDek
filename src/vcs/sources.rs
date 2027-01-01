use super::*;

/// The MCP server lives across many tool calls. Re-scan the workspace at call
/// time, including repos acquired by another task while this agent was busy.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Sources {
    Workspace { workspace: Scope },
    Research { research: Catalog },
    Snapshot(Catalog),
}

#[derive(Serialize, Deserialize)]
pub(super) struct Scope {
    root: PathBuf,
    home: PathBuf,
}

pub(crate) fn save_sources(path: &Path, root: &Path, home: &Path) -> Result<()> {
    save(
        path,
        &Sources::Workspace {
            workspace: Scope {
                root: root.to_owned(),
                home: home.to_owned(),
            },
        },
    )
}

pub(crate) fn research_sources(path: &Path, root: &Path, home: &Path, dir: &Path) -> Result<()> {
    let mut research = discover(root, home);
    for repo in project::available(dir)? {
        for value in research.values_mut().filter(|p| **p == repo.origin) {
            value.clone_from(&repo.path);
        }
    }
    save(path, &Sources::Research { research })
}

impl Sources {
    pub(super) fn list(&self) -> Catalog {
        match self {
            Self::Workspace {
                workspace: Scope { root, home },
            } => discover(root, home),
            Self::Research { research: items } | Self::Snapshot(items) => items.clone(),
        }
    }

    pub(super) fn checkout(&self, dir: &Path, ids: Vec<String>) -> Result<Vec<String>> {
        ensure!((1..=50).contains(&ids.len()), "Select 1–50 repository IDs");
        if let Self::Research { research } = self {
            return ids
                .iter()
                .map(|key| {
                    research
                        .get(key)
                        .map(|p| p.display().to_string())
                        .context("Research can inspect listed local repositories only")
                })
                .collect();
        }
        let mut catalog = self.list();
        let mut keys = Vec::new();
        for id in ids {
            let key = if catalog.contains_key(&id) {
                id
            } else {
                let Self::Workspace {
                    workspace: Scope { root, home },
                } = self
                else {
                    bail!("Unknown repository ID")
                };
                let slug = github_slug(&id).or_else(|| valid_slug(&id)).context(
                    "Unknown ID. Retry use_repositories with the GitHub owner/repo or refresh list_repositories."
                )?;
                acquire(root, home, &mut catalog, slug)?
            };
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        attach(dir, &catalog, &keys)
    }
}

fn valid_slug(value: &str) -> Option<&str> {
    let (owner, name) = value.split_once('/')?;
    [owner, name]
        .iter()
        .all(|s| {
            !s.is_empty()
                && !s.starts_with(['-', '.'])
                && !s.ends_with('.')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
        .then_some(value)
}

pub(crate) fn github_slug(remote: &str) -> Option<&str> {
    let slug = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .iter()
    .find_map(|prefix| remote.strip_prefix(prefix))?
    .trim_end_matches('/');
    valid_slug(slug.strip_suffix(".git").unwrap_or(slug))
}

fn origin_matches(path: &Path, slug: &str) -> bool {
    git(path, &["config", "--local", "--get", "remote.origin.url"])
        .ok()
        .is_some_and(|url| github_slug(&url).is_some_and(|s| s.eq_ignore_ascii_case(slug)))
}

fn existing(catalog: &Catalog, slug: &str, name: &str) -> Option<String> {
    // Fast path for an ordinary clone. Only start Git for possible matches
    // when looking for an existing clone under a different directory name.
    if let Some((id, _)) = catalog
        .iter()
        .find(|(id, p)| id.eq_ignore_ascii_case(name) && origin_matches(p, slug))
    {
        return Some(id.clone());
    }
    let needle = slug.to_ascii_lowercase();
    catalog.iter().find_map(|(id, p)| {
        let cfg = p.join(".git/config");
        if linked(&cfg) || fs::metadata(&cfg).ok()?.len() > 1024 * 1024 {
            return None;
        }
        let text = fs::read_to_string(cfg).ok()?;
        (text.to_ascii_lowercase().contains(&needle) && origin_matches(p, slug)).then(|| id.clone())
    })
}

fn acquire(root: &Path, home: &Path, catalog: &mut Catalog, slug: &str) -> Result<String> {
    let (owner, name) = slug.split_once('/').context("Expected owner/repo")?;
    if let Some(key) = existing(catalog, slug, name) {
        return Ok(key);
    }
    let root = root.canonicalize()?;
    let private_dir = crate::data::workspace_dir(&root);
    ensure!(
        !linked(&private_dir) && private_dir.is_dir(),
        "Missing or linked workspace state directory"
    );
    // Serialize the final lookup and clone across task processes. Each task
    // acquires its own worktree lock only after releasing this one.
    let _lock = guard(&private_dir)?;
    *catalog = discover(&root, home);
    if let Some(key) = existing(catalog, slug, name) {
        return Ok(key);
    }
    let parent = if root.join(".git").exists() {
        let p = private_dir.join("repositories");
        private(&p)?;
        ensure!(!linked(&p), "Linked repository cache");
        p
    } else {
        root
    };
    let mut key = name.to_owned();
    if excluded(name)
        || name.eq_ignore_ascii_case(crate::workflow::SPEC)
        || name.eq_ignore_ascii_case("PLAN.md")
        || catalog.keys().any(|k| k.eq_ignore_ascii_case(name))
        || parent.join(name).symlink_metadata().is_ok()
    {
        key = format!("{owner}--{name}");
    }
    let target = parent.join(&key);
    ensure!(
        !catalog.keys().any(|k| k.eq_ignore_ascii_case(&key))
            && !target.try_exists()?
            && !target.is_symlink(),
        "Repository destination {} is already occupied. No files changed.",
        target.display()
    );
    let staging = tempfile::Builder::new()
        .prefix(".hydradek-clone-")
        .tempdir_in(&parent)?;
    let checkout = staging.path().join("checkout");
    let url = format!("https://github.com/{slug}.git");
    // Download into an unlisted staging directory. No partial catalog entries,
    // submodule recursion, prompts or tokens embedded in the origin URL.
    let result = command(staging.path())
        .env("GCM_INTERACTIVE", "never")
        .env("GH_PROMPT_DISABLED", "1")
        .args([
            "-c",
            &format!(
                "core.hooksPath={}",
                staging.path().join("no-hooks").display()
            ),
            "-c",
            "credential.https://github.com.helper=!gh auth git-credential",
            "clone",
            "--quiet",
            "--no-recurse-submodules",
            "--",
            &url,
            "checkout",
        ])
        .output()
        .context("Starting Git clone")?;
    ensure!(
        result.status.success(),
        "Could not download {slug}. Check the GitHub name, network and Git or gh sign-in, then retry use_repositories."
    );
    ensure!(origin_matches(&checkout, slug), "GitHub origin mismatch");
    git(&checkout, &["rev-parse", "--verify", "HEAD^{commit}"]).context(
        "No default commit. Initialize a README if authorized, then retry use_repositories.",
    )?;
    ensure!(
        !target.try_exists()? && !target.is_symlink(),
        "Repository destination is now occupied"
    );
    fs::rename(&checkout, &target).context("Saving the downloaded repository in the workspace")?;
    catalog.insert(key.clone(), target);
    Ok(key)
}
