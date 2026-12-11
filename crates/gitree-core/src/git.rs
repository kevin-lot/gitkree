//! Reads a git repository: worktrees, refs, history, and which commits
//! each worktree contains. All of this runs in the worker thread, never
//! in the render loop.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use git2::{Oid, Repository, Sort, StatusOptions};

use crate::graph::{self, GraphLayout};
use crate::tree::{self, Link};

/// The membership mask is a u64: 64 worktrees maximum for each repository.
pub const MAX_WORKTREES: usize = 64;

#[derive(Clone, Debug)]
pub struct WorktreeInfo {
    /// "main" for the main worktree, or the git name of the worktree
    pub name: String,
    pub path: PathBuf,
    pub branch: Option<String>,
    pub head: Option<Oid>,
    pub is_main: bool,
    pub dirty: bool,
    pub locked: bool,
    pub prunable: bool,
}

/// A node of the branch tree: a local branch, or a worktree without a branch.
#[derive(Clone, Debug)]
pub struct BranchNode {
    /// The branch name, "detached HEAD", or the name of a missing worktree
    pub name: String,
    /// The worktree that has this branch, if one has it
    pub worktree: Option<usize>,
    pub link: Link,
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
    /// Indices of the worktrees whose HEAD points to this commit
    pub heads_of: Vec<usize>,
    /// bit i = commit is reachable from the HEAD of worktree i
    pub wt_mask: u64,
}

pub struct RepoSnapshot {
    /// Root of the main worktree
    pub path: PathBuf,
    pub name: String,
    /// Common .git folder (to watch)
    pub git_dir: PathBuf,
    /// Index 0 = main worktree
    pub worktrees: Vec<WorktreeInfo>,
    /// The tree of the local branches and of the worktrees
    pub branches: Vec<BranchNode>,
    pub commits: Vec<CommitRow>,
    pub index: HashMap<Oid, usize>,
    pub graph: GraphLayout,
    /// true if the history stops at `max_commits`
    pub truncated: bool,
}

/// Opens the main repository, also if `path` is a linked worktree.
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
                Some("detached HEAD".to_owned())
            };
            (oid, branch)
        }
        // Empty repository or branch with no commit
        Err(_) => (None, None),
    }
}

fn collect_worktrees(main: &Repository) -> Result<Vec<WorktreeInfo>, git2::Error> {
    let main_path = main
        .workdir()
        .unwrap_or_else(|| main.path())
        .components()
        .collect::<PathBuf>(); // removes the trailing '/' that libgit2 returns
    let (head, branch) = head_info(main);
    let mut out = vec![WorktreeInfo {
        name: "main".into(),
        path: main_path,
        branch,
        head,
        is_main: true,
        dirty: is_dirty(main),
        locked: false,
        prunable: false,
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
        };
        if !prunable && let Ok(wt_repo) = Repository::open_from_worktree(&wt) {
            let (head, branch) = head_info(&wt_repo);
            info.head = head;
            info.branch = branch;
            info.dirty = is_dirty(&wt_repo);
        }
        out.push(info);
    }
    Ok(out)
}

/// The local branches as (name, tip), sorted by name.
fn local_branches(repo: &Repository) -> Result<Vec<(String, Oid)>, git2::Error> {
    let mut out = Vec::new();
    for b in repo.branches(Some(git2::BranchType::Local))?.flatten() {
        let (branch, _) = b;
        let name = branch.name().ok().flatten().map(str::to_owned);
        let tip = branch.get().peel_to_commit().ok().map(|c| c.id());
        if let (Some(name), Some(tip)) = (name, tip) {
            out.push((name, tip));
        }
    }
    out.sort();
    Ok(out)
}

/// Builds the tree of the local branches, with the worktrees that have them. A worktree without
/// a branch (detached or missing) is a node too, but it cannot have children.
fn branch_tree(
    repo: &Repository,
    worktrees: &[WorktreeInfo],
) -> Result<Vec<BranchNode>, git2::Error> {
    let mut names = Vec::new();
    let mut tips: Vec<Option<Oid>> = Vec::new();
    let mut wts = Vec::new();
    let mut can_parent = Vec::new();
    for (name, tip) in local_branches(repo)? {
        let wt = worktrees
            .iter()
            .position(|w| w.head.is_some() && w.branch.as_deref() == Some(name.as_str()));
        names.push(name);
        tips.push(Some(tip));
        wts.push(wt);
        can_parent.push(true);
    }
    for (wi, w) in worktrees.iter().enumerate() {
        if wts.contains(&Some(wi)) {
            continue;
        }
        let name = match (w.prunable, &w.branch) {
            (true, _) => w.name.clone(),
            (false, Some(b)) => b.clone(),
            (false, None) => "no commit".to_owned(),
        };
        names.push(name);
        tips.push(w.head);
        wts.push(Some(wi));
        can_parent.push(false);
    }
    if names.is_empty() {
        return Ok(Vec::new());
    }

    let main_branch = worktrees[0].branch.as_deref();
    let root = ["main", "master"]
        .iter()
        .find_map(|n| names.iter().position(|x| x == n))
        .or_else(|| main_branch.and_then(|m| names.iter().position(|x| x == m)))
        .unwrap_or(0);

    // The counts of each pair, one time: the tree reads them more than one time
    let n = names.len();
    let mut counts = vec![vec![None; n]; n];
    for b in 0..n {
        for p in 0..n {
            if let (true, Some(tb), Some(tp)) = (b != p, tips[b], tips[p])
                && repo.merge_base(tb, tp).is_ok()
            {
                counts[b][p] = repo.graph_ahead_behind(tb, tp).ok();
            }
        }
    }
    let links = tree::build(n, root, &can_parent, |b, p| counts[b][p]);

    Ok(names
        .into_iter()
        .zip(wts)
        .zip(links)
        .map(|((name, worktree), link)| BranchNode {
            name,
            worktree,
            link,
        })
        .collect())
}

pub fn load(path: &Path, max_commits: usize) -> Result<RepoSnapshot, git2::Error> {
    let repo = open_main(path)?;
    let worktrees = collect_worktrees(&repo)?;
    let branches = branch_tree(&repo, &worktrees)?;
    let root = worktrees[0].path.clone();
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string());

    // --- Refs: labels + start points of the walk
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

    // --- History walk, topological order (children before parents)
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

    // --- Worktree membership: mark the HEADs, then propagate
    // to the parents. The topological order makes sure that one pass is sufficient.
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
        branches,
        commits,
        index,
        graph,
        truncated,
    })
}
