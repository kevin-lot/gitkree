//! Lecture d'un dépôt git : worktrees, refs, historique, appartenance des
//! commits à chaque worktree. Tout ici tourne dans le thread worker, jamais
//! dans la boucle de rendu.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use git2::{Oid, Repository, Sort, StatusOptions};

use crate::graph::{self, GraphLayout};

/// Le masque d'appartenance est un u64 : 64 worktrees max par dépôt.
pub const MAX_WORKTREES: usize = 64;

#[derive(Clone, Debug)]
pub struct WorktreeInfo {
    /// "principal" pour le worktree principal, sinon le nom git du worktree
    pub name: String,
    pub path: PathBuf,
    pub branch: Option<String>,
    pub head: Option<Oid>,
    pub is_main: bool,
    pub dirty: bool,
    pub locked: bool,
    pub prunable: bool,
    /// (en avance, en retard) par rapport au worktree principal
    pub ahead_behind: Option<(usize, usize)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefKind {
    LocalBranch,
    RemoteBranch,
    Tag,
}

#[derive(Clone, Debug)]
pub struct RefLabel {
    pub name: String,
    pub kind: RefKind,
}

#[derive(Clone, Debug)]
pub struct CommitRow {
    pub oid: Oid,
    pub short: String,
    pub summary: String,
    pub message: String,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub parents: Vec<Oid>,
    pub refs: Vec<RefLabel>,
    /// Indices des worktrees dont HEAD pointe sur ce commit
    pub heads_of: Vec<usize>,
    /// bit i = commit atteignable depuis le HEAD du worktree i
    pub wt_mask: u64,
}

pub struct RepoSnapshot {
    /// Racine du worktree principal
    pub path: PathBuf,
    pub name: String,
    /// Dossier .git commun (à surveiller)
    pub git_dir: PathBuf,
    /// Index 0 = worktree principal
    pub worktrees: Vec<WorktreeInfo>,
    pub commits: Vec<CommitRow>,
    pub index: HashMap<Oid, usize>,
    pub graph: GraphLayout,
    /// true si l'historique a été coupé à `max_commits`
    pub truncated: bool,
}

/// Ouvre le dépôt principal, même si `path` désigne un worktree lié.
fn open_main(path: &Path) -> Result<Repository, git2::Error> {
    let repo = Repository::discover(path)?;
    if repo.is_worktree() {
        Repository::open(repo.commondir())
    } else {
        Ok(repo)
    }
}

fn is_dirty(repo: &Repository) -> bool {
    if repo.is_bare() {
        return false;
    }
    let mut opts = StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(false)
        .exclude_submodules(true);
    repo.statuses(Some(&mut opts))
        .map(|s| !s.is_empty())
        .unwrap_or(false)
}

fn head_info(repo: &Repository) -> (Option<Oid>, Option<String>) {
    match repo.head() {
        Ok(head) => {
            let oid = head.peel_to_commit().ok().map(|c| c.id());
            let branch = if head.is_branch() {
                head.shorthand().ok().map(str::to_owned)
            } else {
                Some("HEAD détachée".to_owned())
            };
            (oid, branch)
        }
        // Dépôt vide ou branche sans commit
        Err(_) => (None, None),
    }
}

fn collect_worktrees(main: &Repository) -> Result<Vec<WorktreeInfo>, git2::Error> {
    let main_path = main
        .workdir()
        .unwrap_or_else(|| main.path())
        .components()
        .collect::<PathBuf>(); // retire le '/' final renvoyé par libgit2
    let (head, branch) = head_info(main);
    let mut out = vec![WorktreeInfo {
        name: "principal".into(),
        path: main_path,
        branch,
        head,
        is_main: true,
        dirty: is_dirty(main),
        locked: false,
        prunable: false,
        ahead_behind: None,
    }];

    let names = main.worktrees()?;
    for name in names.iter().flatten().flatten() {
        if out.len() >= MAX_WORKTREES {
            break;
        }
        let Ok(wt) = main.find_worktree(name) else {
            continue;
        };
        let prunable = wt.validate().is_err();
        let locked = matches!(wt.is_locked(), Ok(git2::WorktreeLockStatus::Locked(_)));
        let mut info = WorktreeInfo {
            name: name.to_owned(),
            path: wt.path().to_path_buf(),
            branch: None,
            head: None,
            is_main: false,
            dirty: false,
            locked,
            prunable,
            ahead_behind: None,
        };
        if !prunable && let Ok(wt_repo) = Repository::open_from_worktree(&wt) {
            let (head, branch) = head_info(&wt_repo);
            info.head = head;
            info.branch = branch;
            info.dirty = is_dirty(&wt_repo);
        }
        out.push(info);
    }

    // Avance / retard par rapport au principal
    if let Some(main_head) = out[0].head {
        for wt in out.iter_mut().skip(1) {
            if let Some(h) = wt.head {
                wt.ahead_behind = main.graph_ahead_behind(h, main_head).ok();
            }
        }
    }
    Ok(out)
}

pub fn load(path: &Path, max_commits: usize) -> Result<RepoSnapshot, git2::Error> {
    let repo = open_main(path)?;
    let worktrees = collect_worktrees(&repo)?;
    let root = worktrees[0].path.clone();
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string());

    // --- Refs : étiquettes + points de départ du parcours
    let mut labels: HashMap<Oid, Vec<RefLabel>> = HashMap::new();
    let mut tips: Vec<Oid> = Vec::new();
    for r in repo.references()?.flatten() {
        let Ok(full) = r.name() else { continue };
        let (kind, short) = if let Some(s) = full.strip_prefix("refs/heads/") {
            (RefKind::LocalBranch, s)
        } else if let Some(s) = full.strip_prefix("refs/remotes/") {
            if s.ends_with("/HEAD") {
                continue;
            }
            (RefKind::RemoteBranch, s)
        } else if let Some(s) = full.strip_prefix("refs/tags/") {
            (RefKind::Tag, s)
        } else {
            continue; // stash, notes, etc.
        };
        let Ok(commit) = r.peel_to_commit() else {
            continue;
        };
        let oid = commit.id();
        if kind != RefKind::Tag {
            tips.push(oid);
        }
        labels.entry(oid).or_default().push(RefLabel {
            name: short.to_owned(),
            kind,
        });
    }
    tips.extend(worktrees.iter().filter_map(|w| w.head));

    // --- Parcours de l'historique, ordre topologique (enfants avant parents)
    let mut walk = repo.revwalk()?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
    for t in &tips {
        walk.push(*t)?;
    }

    let mut commits = Vec::new();
    let mut truncated = false;
    for oid in walk {
        let oid = oid?;
        if commits.len() >= max_commits {
            truncated = true;
            break;
        }
        let c = repo.find_commit(oid)?;
        let author = c.author();
        let s = oid.to_string();
        commits.push(CommitRow {
            oid,
            short: s[..8].to_owned(),
            summary: c.summary().ok().flatten().unwrap_or("").to_owned(),
            message: c.message().unwrap_or("").to_owned(),
            author: author.name().unwrap_or("?").to_owned(),
            email: author.email().unwrap_or("").to_owned(),
            time: c.time().seconds(),
            parents: c.parent_ids().collect(),
            refs: labels.remove(&oid).unwrap_or_default(),
            heads_of: Vec::new(),
            wt_mask: 0,
        });
    }

    let index: HashMap<Oid, usize> = commits
        .iter()
        .enumerate()
        .map(|(i, c)| (c.oid, i))
        .collect();

    // --- Appartenance aux worktrees : on marque les HEAD, puis on propage
    // vers les parents. L'ordre topologique garantit qu'un seul passage suffit.
    for (wi, wt) in worktrees.iter().enumerate() {
        if let Some(&i) = wt.head.as_ref().and_then(|h| index.get(h)) {
            commits[i].wt_mask |= 1 << wi;
            commits[i].heads_of.push(wi);
        }
    }
    for i in 0..commits.len() {
        let mask = commits[i].wt_mask;
        if mask == 0 {
            continue;
        }
        for p in commits[i].parents.clone() {
            if let Some(&pi) = index.get(&p) {
                commits[pi].wt_mask |= mask;
            }
        }
    }

    let graph = graph::layout(commits.iter().map(|c| (c.oid, c.parents.as_slice())));

    Ok(RepoSnapshot {
        path: root,
        name,
        git_dir: repo.commondir().to_path_buf(),
        worktrees,
        commits,
        index,
        graph,
        truncated,
    })
}
