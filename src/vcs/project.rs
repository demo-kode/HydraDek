//! One private local feature branch per project and repository. Only the small membership record
//! lives outside the board, so MCP servers can resolve peers without reading
//! chats, attachments, plans or an unrelated workspace.
use super::*;

#[derive(Serialize, Deserialize, PartialEq)]
struct Group {
    #[serde(default)]
    hydradek: bool,
    anchor: String,
    active: Vec<String>,
    #[serde(default)]
    legacy: Vec<String>,
}

fn valid(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|c| c.is_ascii_hexdigit())
}

fn group(dir: &Path) -> Result<Option<Group>> {
    let file = dir.join("project.json");
    if !file.try_exists()? {
        return Ok(None);
    }
    ensure!(!linked(&file) && !linked(dir), "Linked project metadata");
    let g: Group = read(&file)?;
    ensure!(
        valid(&g.anchor) && g.active.iter().chain(&g.legacy).all(|id| valid(id)),
        "Invalid project membership"
    );
    Ok(Some(g))
}

pub(crate) fn bind(ws: &Workspace, project: &Project) -> Result<()> {
    if project.tasks.is_empty() {
        return Ok(());
    }
    let mut legacy = vec![];
    let mut anchor = None;
    let mut hydradek = true;
    for task in &project.tasks {
        ensure!(valid(&task.uid), "Invalid project task ID");
        if let Some(g) = group(&ws.task_dir(&task.uid))? {
            ensure!(
                anchor.as_ref().is_none_or(|a| a == &g.anchor),
                "Different project memberships"
            );
            hydradek = g.hydradek;
            legacy = g.legacy;
            anchor = Some(g.anchor);
        }
    }
    if anchor.is_none() {
        legacy = project
            .tasks
            .iter()
            .filter(|t| {
                !t.research() && !t.cancelled && ws.task_dir(&t.uid).join("repos.json").is_file()
            })
            .map(|t| t.uid.clone())
            .collect();
    }
    let record = Group {
        hydradek,
        legacy,
        anchor: anchor.unwrap_or_else(|| project.tasks[0].uid.clone()),
        active: project
            .tasks
            .iter()
            .filter(|t| !t.finished())
            .map(|t| t.uid.clone())
            .collect(),
    };
    for task in &project.tasks {
        let dir = ws.task_dir(&task.uid);
        if group(&dir)?.as_ref() == Some(&record) {
            continue;
        }
        private(&dir)?;
        ensure!(!linked(&dir), "Linked task directory");
        save(&dir.join("project.json"), &record)?;
    }
    Ok(())
}

pub(super) fn lock_dir(dir: &Path) -> Result<PathBuf> {
    let Some(g) = group(dir)? else {
        return Ok(dir.into());
    };
    let anchor = dir.parent().context("Missing task root")?.join(g.anchor);
    ensure!(!linked(&anchor), "Missing project root");
    Ok(anchor)
}

fn peer_dirs(dir: &Path) -> Result<Vec<PathBuf>> {
    let Some(g) = group(dir)? else {
        return Ok(vec![]);
    };
    let mut peers = Vec::new();
    for id in &g.active {
        let peer = dir.parent().context("Missing task root")?.join(id);
        if peer != dir && group(&peer)?.is_some_and(|p| p.anchor == g.anchor) {
            peers.push(peer);
        }
    }
    Ok(peers)
}

pub(super) fn raw(dir: &Path) -> Result<Vec<Repo>> {
    let file = dir.join("repos.json");
    if !file.try_exists()? {
        return Ok(vec![]);
    }
    ensure!(!linked(&file), "Linked checkout manifest");
    read(&file)
}

pub(crate) fn available(dir: &Path) -> Result<Vec<Repo>> {
    let mut repos = manifest(dir)?;
    for peer in peer_dirs(dir)? {
        for r in manifest(&peer)? {
            if !repos.iter().any(|item| item.origin == r.origin) && r.path.try_exists()? {
                ensure!(
                    !linked(&r.path) && !linked(r.path.parent().unwrap()),
                    "Linked project path"
                );
                repos.push(r);
            }
        }
    }
    Ok(repos)
}

pub(super) fn feature(dir: &Path) -> Result<Option<String>> {
    Ok(group(dir)?.map(|g| {
        format!(
            "refs/heads/{}/feature-{}-dev",
            if g.hydradek { "hydradek" } else { "cdesk" },
            g.anchor
        )
    }))
}

/// Existing tasks may predate the project branch. Prefer a single known
/// checkout over the original clone. Never silently pick between divergent
/// legacy tasks, or snapshot an in-flight worker on a new board.
pub(super) fn base(dir: &Path, origin: &Path) -> Result<String> {
    let Some(g) = group(dir)? else {
        return git(origin, &["rev-parse", "--verify", "HEAD^{commit}"]);
    };
    let name = feature(dir)?.unwrap();
    let tip = git(origin, &["for-each-ref", "--format=%(objectname)", &name])?;
    if !tip.is_empty() {
        return Ok(tip);
    }
    let mut inherited = None;
    for id in &g.legacy {
        let path = dir.parent().context("Task root missing")?.join(id);
        if !group(&path)?.is_some_and(|p| p.anchor == g.anchor) {
            continue;
        }
        for r in manifest(&path)?
            .into_iter()
            .filter(|r| r.origin == origin && r.path.is_dir())
        {
            verify(&r)?;
            let tree = integration::tree(&r)?;
            if let Some((previous, _)) = &inherited {
                ensure!(
                    previous == &tree,
                    "Different pre-upgrade checkouts for {}. Select a starting point before integration.",
                    r.name
                );
            } else {
                let head = git(&r.path, &["rev-parse", "HEAD"])?;
                let seed = integration::snapshot(&r, &head, &tree)?;
                inherited = Some((tree, seed));
            }
        }
    }
    let seed = match inherited {
        Some((_, id)) => id,
        None => git(origin, &["rev-parse", "--verify", "HEAD^{commit}"])?,
    };
    integration::advance(origin, &name, &seed, "")?;
    Ok(seed)
}
