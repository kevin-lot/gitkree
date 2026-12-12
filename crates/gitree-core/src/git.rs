//! Reads a git repository: worktrees, refs, history, and which commits
//! each worktree contains. All of this runs in the worker thread, never
//! in the render loop.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use git2::{Oid, Repository, Sort, StatusOptions};

use crate::graph::{self, GraphLayout};

/// The membership mask is a u64: 64 worktrees maximum for each repository.
pub const MAX_WORKTREES: usize = 64;

#[derive(Clone, Debug)]
pub struct CommitRow {
    pub author: String,
    pub email: String,
    /// Indices of the worktrees whose HEAD points to this commit
    pub heads_of: Vec<usize>,
    pub message: String,
    pub oid: Oid,
    pub parents: Vec<Oid>,
    pub refs: Vec<RefLabel>,
    pub short: String,
    pub summary: String,
    pub time: i64,
    /// bit i = commit is reachable from the HEAD of worktree i
    pub wt_mask: u64,
}

/// An item that the user can select to see its history: a branch or a worktree.
#[derive(Clone, Debug)]
pub struct Item {
    /// The key that stays the same between two loads: the full ref name, or
    /// "worktree:<path>" for a worktree without a branch
    pub key: String,
    pub kind: ItemKind,
    pub name: String,
    pub tip: Oid,
    /// The worktree that has this item, if one has it
    pub worktree: Option<usize>,
}

/// What a selectable item of the sidebar is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    LocalBranch,
    RemoteBranch,
    /// A worktree: a local branch that a worktree has, or a worktree without a branch
    Worktree,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefKind {
    LocalBranch,
    RemoteBranch,
    Tag,
}

#[derive(Clone, Debug)]
pub struct RefLabel {
    pub kind: RefKind,
    pub name: String,
}

pub struct RepoSnapshot {
    pub commits: Vec<CommitRow>,
    /// Common .git folder
    pub git_dir: PathBuf,
    pub graph: GraphLayout,
    pub index: HashMap<Oid, usize>,
    /// The branches and the worktrees, sorted by name
    pub items: Vec<Item>,
    pub name: String,
    /// Root of the main worktree
    pub path: PathBuf,
    /// true if the history stops at `max_commits`
    pub truncated: bool,
    /// Index 0 = main worktree
    pub worktrees: Vec<WorktreeInfo>,
}

#[derive(Clone, Debug)]
pub struct WorktreeInfo {
    pub branch: Option<String>,
    pub dirty: bool,
    pub head: Option<Oid>,
    pub is_main: bool,
    pub locked: bool,
    /// "main" for the main worktree, or the git name of the worktree
    pub name: String,
    pub path: PathBuf,
    pub prunable: bool,
}

/// The common .git folder of a project (to watch), also if `path` is a linked worktree.
pub fn git_dir(path: &Path) -> Result<PathBuf, git2::Error> {
    Ok(open_main(path)?.commondir().to_path_buf())
}

pub fn load(path: &Path, max_commits: usize) -> Result<RepoSnapshot, git2::Error> {
    let repo = open_main(path)?;
    let worktrees = collect_worktrees(&repo)?;
    let root = worktrees[0].path.clone();
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string());

    // --- Refs: labels + start points of the walk
    let mut labels: HashMap<Oid, Vec<RefLabel>> = HashMap::new();
    let mut tips: Vec<Oid> = Vec::new();
    let mut branches = Vec::new();
    for r in repo.references()?.flatten() {
        let full = match r.name() {
            Err(_) => continue,
            Ok(full) => full,
        };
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
        let commit = match r.peel_to_commit() {
            Err(_) => continue,
            Ok(commit) => commit,
        };
        let oid = commit.id();
        if kind != RefKind::Tag {
            tips.push(oid);
            branches.push((full.to_owned(), short.to_owned(), kind.clone(), oid));
        }
        labels.entry(oid).or_default().push(RefLabel {
            name: short.to_owned(),
            kind,
        });
    }
    tips.extend(worktrees.iter().filter_map(|w| w.head));
    let items = collect_items(branches, &worktrees);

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

    // --- Worktree membership
    let wt_tips: Vec<Option<Oid>> = worktrees.iter().map(|w| w.head).collect();
    let masks = reach_masks(&commits, &index, &wt_tips);
    for (c, m) in commits.iter_mut().zip(masks) {
        c.wt_mask = m;
    }
    for (wi, wt) in worktrees.iter().enumerate() {
        if let Some(&i) = wt.head.as_ref().and_then(|h| index.get(h)) {
            commits[i].heads_of.push(wi);
        }
    }

    let graph = graph::layout(commits.iter().map(|c| (c.oid, c.parents.as_slice())));

    Ok(RepoSnapshot {
        commits,
        git_dir: repo.commondir().to_path_buf(),
        graph,
        index,
        items,
        name,
        path: root,
        truncated,
        worktrees,
    })
}

/// Gives, for each commit, a mask: bit k is set when the commit is reachable from `tips[k]`. The
/// commits must be in topological order (children first): one pass is then sufficient. Only the
/// first 64 tips count.
pub fn reach_masks(
    commits: &[CommitRow],
    index: &HashMap<Oid, usize>,
    tips: &[Option<Oid>],
) -> Vec<u64> {
    let mut masks = vec![0u64; commits.len()];
    for (k, tip) in tips.iter().enumerate().take(64) {
        if let Some(&i) = tip.as_ref().and_then(|t| index.get(t)) {
            masks[i] |= 1 << k;
        }
    }
    for i in 0..commits.len() {
        let mask = masks[i];
        if mask == 0 {
            continue;
        }
        for p in &commits[i].parents {
            if let Some(&pi) = index.get(p) {
                masks[pi] |= mask;
            }
        }
    }
    masks
}

/// The selectable items: the local and the remote branches, and the worktrees without a branch.
/// A local branch that a worktree has is a worktree item.
fn collect_items(
    branches: Vec<(String, String, RefKind, Oid)>,
    worktrees: &[WorktreeInfo],
) -> Vec<Item> {
    let mut items: Vec<Item> = branches
        .into_iter()
        .map(|(key, name, kind, tip)| {
            let worktree = match kind {
                RefKind::LocalBranch => worktrees
                    .iter()
                    .position(|w| w.head.is_some() && w.branch.as_deref() == Some(name.as_str())),
                RefKind::RemoteBranch | RefKind::Tag => None,
            };
            let kind = match (kind, worktree) {
                (_, Some(_)) => ItemKind::Worktree,
                (RefKind::RemoteBranch, None) => ItemKind::RemoteBranch,
                (_, None) => ItemKind::LocalBranch,
            };
            Item {
                key,
                kind,
                name,
                tip,
                worktree,
            }
        })
        .collect();
    // The worktrees without a branch (detached HEAD)
    for (wi, w) in worktrees.iter().enumerate() {
        let has_item = items.iter().any(|it| it.worktree == Some(wi));
        if let (false, Some(tip)) = (has_item, w.head) {
            items.push(Item {
                key: format!("worktree:{}", w.path.display()),
                name: format!("{} (detached)", w.name),
                kind: ItemKind::Worktree,
                tip,
                worktree: Some(wi),
            });
        }
    }
    items.sort_by_key(|it| it.name.to_lowercase());
    items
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
        let wt = match main.find_worktree(name) {
            Err(_) => continue,
            Ok(wt) => wt,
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

fn head_info(repo: &Repository) -> (Option<Oid>, Option<String>) {
    match repo.head() {
        // Empty repository or branch with no commit
        Err(_) => (None, None),
        Ok(head) => {
            let oid = head.peel_to_commit().ok().map(|c| c.id());
            let branch = if head.is_branch() {
                head.shorthand().ok().map(str::to_owned)
            } else {
                Some("detached HEAD".to_owned())
            };
            (oid, branch)
        }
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

/// Opens the main repository, also if `path` is a linked worktree.
fn open_main(path: &Path) -> Result<Repository, git2::Error> {
    let repo = Repository::discover(path)?;
    if repo.is_worktree() {
        Repository::open(repo.commondir())
    } else {
        Ok(repo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(n: u8, parents: &[u8]) -> CommitRow {
        CommitRow {
            oid: oid(n),
            short: String::new(),
            summary: String::new(),
            message: String::new(),
            author: String::new(),
            email: String::new(),
            time: 0,
            parents: parents.iter().map(|&p| oid(p)).collect(),
            refs: Vec::new(),
            heads_of: Vec::new(),
            wt_mask: 0,
        }
    }

    #[test]
    fn items_are_sorted_and_a_checked_out_branch_is_a_worktree() {
        let branches = vec![
            (
                "refs/remotes/origin/main".to_owned(),
                "origin/main".to_owned(),
                RefKind::RemoteBranch,
                oid(1),
            ),
            (
                "refs/heads/main".to_owned(),
                "main".to_owned(),
                RefKind::LocalBranch,
                oid(1),
            ),
            (
                "refs/heads/Fix".to_owned(),
                "Fix".to_owned(),
                RefKind::LocalBranch,
                oid(2),
            ),
        ];
        let worktrees = [
            worktree("main", Some("main"), Some(1)),
            worktree("spike", Some("detached HEAD"), Some(3)),
        ];
        let items = collect_items(branches, &worktrees);
        let got: Vec<(&str, ItemKind, Option<usize>)> = items
            .iter()
            .map(|it| (it.name.as_str(), it.kind, it.worktree))
            .collect();
        assert_eq!(
            got,
            [
                ("Fix", ItemKind::LocalBranch, None),
                ("main", ItemKind::Worktree, Some(0)),
                ("origin/main", ItemKind::RemoteBranch, None),
                ("spike (detached)", ItemKind::Worktree, Some(1)),
            ]
        );
        assert_eq!(items[3].key, "worktree:/wt/spike");
    }

    fn oid(n: u8) -> Oid {
        Oid::from_bytes(&[n; 20]).expect("20 bytes make an oid")
    }

    #[test]
    fn reach_masks_follow_the_parents_of_each_tip() {
        // 3 and 4 are two branches on 2, and 2 is on 1 (children first)
        let commits = [
            commit(4, &[2]),
            commit(3, &[2]),
            commit(2, &[1]),
            commit(1, &[]),
        ];
        let index = commits
            .iter()
            .enumerate()
            .map(|(i, c)| (c.oid, i))
            .collect();
        let masks = reach_masks(&commits, &index, &[Some(oid(3)), Some(oid(4)), None]);
        assert_eq!(masks, [0b10, 0b01, 0b11, 0b11]);
    }

    fn worktree(name: &str, branch: Option<&str>, head: Option<u8>) -> WorktreeInfo {
        WorktreeInfo {
            name: name.to_owned(),
            path: PathBuf::from(format!("/wt/{name}")),
            branch: branch.map(str::to_owned),
            head: head.map(oid),
            is_main: name == "main",
            dirty: false,
            locked: false,
            prunable: false,
        }
    }
}
