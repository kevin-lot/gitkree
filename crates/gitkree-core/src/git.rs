//! Reads a git repository: worktrees, refs, history, and which commits
//! each worktree contains. All of this runs in the worker thread, never
//! in the render loop.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};

use git2::{Oid, Repository, Sort, StatusOptions, Worktree, WorktreeLockStatus};

use crate::graph::{self, Layout};

/// The membership mask is a u64: 64 worktrees maximum for each repository.
pub const MAX_WORKTREES: usize = 64;

#[derive(Clone, Debug)]
pub struct CommitRow {
    pub author: String,
    pub email: String,
    /// Indices of the worktrees whose HEAD points to this commit.
    pub heads_of: Vec<usize>,
    pub message: String,
    pub oid: Oid,
    pub parents: Vec<Oid>,
    pub refs: Vec<RefLabel>,
    pub short: String,
    pub summary: String,
    pub time: i64,
    /// bit i = commit is reachable from the HEAD of worktree i.
    pub wt_mask: u64,
}

/// An item that the user can select to see its history: a branch or a worktree.
#[derive(Clone, Debug)]
pub struct Item {
    /// The key that stays the same between two loads: the full ref name, or
    /// "worktree:<path>" for a worktree without a branch.
    pub key: String,
    pub kind: ItemKind,
    pub name: String,
    pub tip: Oid,
    /// The worktree that has this item, if one has it.
    pub worktree: Option<usize>,
}

/// What a selectable item of the sidebar is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    LocalBranch,
    RemoteBranch,
    /// A worktree: a local branch that a worktree has, or a worktree without a branch.
    Worktree,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

#[derive(Debug)]
pub struct RepoSnapshot {
    pub commits: Vec<CommitRow>,
    /// Common .git folder.
    pub git_dir: PathBuf,
    pub graph: Layout,
    pub index: HashMap<Oid, usize>,
    /// The branches and the worktrees, sorted by name.
    pub items: Vec<Item>,
    pub name: String,
    /// Root of the main worktree.
    pub path: PathBuf,
    /// true if the history stops at `max_commits`.
    pub truncated: bool,
    /// Index 0 = main worktree.
    pub worktrees: Vec<WorktreeInfo>,
}

#[derive(Clone, Debug)]
pub struct WorktreeInfo {
    pub branch: Option<String>,
    pub dirty: bool,
    pub head: Option<Oid>,
    pub locked: bool,
    /// "main" for the main worktree, or the git name of the worktree.
    pub name: String,
    pub path: PathBuf,
    pub prunable: bool,
}

/// A local or a remote branch.
struct Branch {
    /// The full ref name.
    full: String,
    kind: RefKind,
    name: String,
    tip: Oid,
}

/// The labels of the commits, and the branches.
struct Refs {
    branches: Vec<Branch>,
    labels: HashMap<Oid, Vec<RefLabel>>,
}

/// The common .git folder of a project (to watch), also if `path` is a linked worktree.
///
/// # Errors
/// Gives the error of libgit2 when `path` is not in a repository.
pub fn common_folder(path: &Path) -> Result<PathBuf, git2::Error> {
    return open_main(path).map(|repo| return repo.commondir().to_path_buf());
}

/// Reads the repository that contains `path`. The history stops at `max_commits`.
///
/// # Errors
/// Gives the error of libgit2 when `path` is not in a repository, or when the repository cannot be
/// read.
pub fn load(path: &Path, max_commits: usize) -> Result<RepoSnapshot, git2::Error> {
    let repo = match open_main(path) {
        Err(error) => return Err(error),
        Ok(repo) => repo,
    };
    let worktrees = match collect_worktrees(&repo) {
        Err(error) => return Err(error),
        Ok(worktrees) => worktrees,
    };
    let root = match worktrees.first() {
        None => return Err(git2::Error::from_str("the repository has no main worktree")),
        Some(main) => main.path.clone(),
    };
    let name = root.file_name().map_or_else(
        || return root.display().to_string(),
        |folder| return folder.to_string_lossy().into_owned(),
    );
    let refs = match collect_refs(&repo) {
        Err(error) => return Err(error),
        Ok(refs) => refs,
    };
    let tips: Vec<Oid> = refs
        .branches
        .iter()
        .map(|branch| return branch.tip)
        .chain(worktrees.iter().filter_map(|worktree| return worktree.head))
        .collect();
    let (mut commits, truncated) = match walk(&repo, &tips, refs.labels, max_commits) {
        Err(error) => return Err(error),
        Ok(history) => history,
    };
    let items = collect_items(refs.branches, &worktrees);

    let index: HashMap<Oid, usize> = commits
        .iter()
        .enumerate()
        .map(|(row, commit)| return (commit.oid, row))
        .collect();

    // --- Worktree membership
    let heads: Vec<Option<Oid>> = worktrees
        .iter()
        .map(|worktree| return worktree.head)
        .collect();
    let masks = reach_masks(&commits, &index, &heads);
    for (commit, mask) in commits.iter_mut().zip(masks) {
        commit.wt_mask = mask;
    }
    for (position, head) in heads.iter().enumerate() {
        match head
            .and_then(|oid| return index.get(&oid))
            .and_then(|&row| return commits.get_mut(row))
        {
            None => {}
            Some(commit) => {
                commit.heads_of.push(position);
            }
        }
    }

    let graph = graph::layout(
        commits
            .iter()
            .map(|commit| return (commit.oid, commit.parents.as_slice())),
    );

    return Ok(RepoSnapshot {
        commits,
        git_dir: repo.commondir().to_path_buf(),
        graph,
        index,
        items,
        name,
        path: root,
        truncated,
        worktrees,
    });
}

/// The bit of a tip in a mask. A position after the 64 bits has no bit.
#[must_use]
pub fn mask_bit(position: usize) -> u64 {
    return u32::try_from(position)
        .ok()
        .and_then(|shift| return 1_u64.checked_shl(shift))
        .unwrap_or(0);
}

/// Opens the main repository, also if `path` is a linked worktree.
pub(crate) fn open_main(path: &Path) -> Result<Repository, git2::Error> {
    let repo = match Repository::discover(path) {
        Err(error) => return Err(error),
        Ok(repo) => repo,
    };
    if repo.is_worktree() {
        return Repository::open(repo.commondir());
    }
    return Ok(repo);
}

/// Gives a mask for each commit: bit k is set when `tips[k]` can reach the commit.
///
/// The commits must be in topological order (children first): one pass is then sufficient. Only the
/// first 64 tips count.
#[must_use]
pub fn reach_masks<S>(
    commits: &[CommitRow],
    index: &HashMap<Oid, usize, S>,
    tips: &[Option<Oid>],
) -> Vec<u64>
where
    S: BuildHasher,
{
    let mut masks = vec![0_u64; commits.len()];
    for (position, tip) in tips.iter().enumerate() {
        match tip
            .and_then(|oid| return index.get(&oid))
            .and_then(|&row| return masks.get_mut(row))
        {
            None => {}
            Some(mask) => {
                *mask |= mask_bit(position);
            }
        }
    }
    for (row, commit) in commits.iter().enumerate() {
        let reached = masks.get(row).copied().unwrap_or(0);
        for parent in &commit.parents {
            match index
                .get(parent)
                .and_then(|&parent_row| return masks.get_mut(parent_row))
            {
                None => {}
                Some(mask) => {
                    *mask |= reached;
                }
            }
        }
    }
    return masks;
}

/// The first 8 characters of a commit id.
#[must_use]
pub fn short_id(oid: Oid) -> String {
    return oid.to_string().chars().take(8).collect();
}

/// The kind and the short name of a ref. The stash, the notes and the remote HEAD have none.
fn classify_ref(full: &str) -> Option<(RefKind, &str)> {
    match full.strip_prefix("refs/heads/") {
        None => {}
        Some(name) => return Some((RefKind::LocalBranch, name)),
    }
    match full.strip_prefix("refs/remotes/") {
        None => {}
        Some(name) => return (!name.ends_with("/HEAD")).then_some((RefKind::RemoteBranch, name)),
    }
    return full
        .strip_prefix("refs/tags/")
        .map(|name| return (RefKind::Tag, name));
}

/// The selectable items: the local and the remote branches, and the worktrees without a branch.
/// A local branch that a worktree has is a worktree item.
fn collect_items(branches: Vec<Branch>, worktrees: &[WorktreeInfo]) -> Vec<Item> {
    let mut items: Vec<Item> = branches
        .into_iter()
        .map(|branch| {
            let worktree = match branch.kind {
                RefKind::LocalBranch => worktrees.iter().position(|worktree| {
                    return worktree.head.is_some()
                        && worktree.branch.as_deref() == Some(branch.name.as_str());
                }),
                RefKind::RemoteBranch | RefKind::Tag => None,
            };
            let kind = match (branch.kind, worktree) {
                (_, Some(_)) => ItemKind::Worktree,
                (RefKind::RemoteBranch, None) => ItemKind::RemoteBranch,
                (RefKind::LocalBranch | RefKind::Tag, None) => ItemKind::LocalBranch,
            };
            return Item {
                key: branch.full,
                kind,
                name: branch.name,
                tip: branch.tip,
                worktree,
            };
        })
        .collect();
    // The worktrees without a branch (detached HEAD)
    for (position, worktree) in worktrees.iter().enumerate() {
        let has_item = items
            .iter()
            .any(|item| return item.worktree == Some(position));
        match (has_item, worktree.head) {
            (false, Some(tip)) => {
                items.push(Item {
                    key: format!("worktree:{}", worktree.path.display()),
                    name: format!("{} (detached)", worktree.name),
                    kind: ItemKind::Worktree,
                    tip,
                    worktree: Some(position),
                });
            }
            (true, _) | (_, None) => {}
        }
    }
    items.sort_by_key(|item| return item.name.to_lowercase());
    return items;
}

fn collect_refs(repo: &Repository) -> Result<Refs, git2::Error> {
    let references = match repo.references() {
        Err(error) => return Err(error),
        Ok(references) => references,
    };
    let mut labels: HashMap<Oid, Vec<RefLabel>> = HashMap::new();
    let mut branches = Vec::new();
    for reference in references.flatten() {
        let full = match reference.name() {
            Err(_) => continue,
            Ok(full) => full,
        };
        let (kind, name) = match classify_ref(full) {
            None => continue,
            Some(found) => found,
        };
        let tip = match reference.peel_to_commit() {
            Err(_) => continue,
            Ok(commit) => commit.id(),
        };
        if kind != RefKind::Tag {
            branches.push(Branch {
                full: full.to_owned(),
                kind,
                name: name.to_owned(),
                tip,
            });
        }
        labels.entry(tip).or_default().push(RefLabel {
            kind,
            name: name.to_owned(),
        });
    }
    return Ok(Refs { branches, labels });
}

fn collect_worktrees(main: &Repository) -> Result<Vec<WorktreeInfo>, git2::Error> {
    let names = match main.worktrees() {
        Err(error) => return Err(error),
        Ok(names) => names,
    };
    // The components remove the '/' that libgit2 puts at the end
    let main_path: PathBuf = main
        .workdir()
        .unwrap_or_else(|| return main.path())
        .components()
        .collect();
    let (main_head, main_branch) = head_info(main);
    let mut out = vec![WorktreeInfo {
        name: "main".into(),
        path: main_path,
        branch: main_branch,
        head: main_head,
        dirty: is_dirty(main),
        locked: false,
        prunable: false,
    }];

    for name in names.iter().flatten().flatten() {
        if out.len() >= MAX_WORKTREES {
            break;
        }
        match main.find_worktree(name) {
            Err(_) => {}
            Ok(worktree) => {
                out.push(worktree_info(name, &worktree));
            }
        }
    }
    return Ok(out);
}

fn head_info(repo: &Repository) -> (Option<Oid>, Option<String>) {
    match repo.head() {
        // Empty repository or branch with no commit
        Err(_) => return (None, None),
        Ok(head) => {
            let oid = head.peel_to_commit().ok().map(|commit| return commit.id());
            let branch = if head.is_branch() {
                head.shorthand().ok().map(str::to_owned)
            } else {
                Some("detached HEAD".to_owned())
            };
            return (oid, branch);
        }
    }
}

fn is_dirty(repo: &Repository) -> bool {
    if repo.is_bare() {
        return false;
    }
    let mut options = StatusOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(false)
        .exclude_submodules(true);
    return repo
        .statuses(Some(&mut options))
        .is_ok_and(|statuses| return !statuses.is_empty());
}

/// Reads the history from the tips, the children before the parents. The flag is true when the
/// history stops at `max_commits`.
fn walk(
    repo: &Repository,
    tips: &[Oid],
    mut labels: HashMap<Oid, Vec<RefLabel>>,
    max_commits: usize,
) -> Result<(Vec<CommitRow>, bool), git2::Error> {
    let mut revwalk = match repo.revwalk() {
        Err(error) => return Err(error),
        Ok(revwalk) => revwalk,
    };
    match revwalk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME) {
        Err(error) => return Err(error),
        Ok(()) => {}
    }
    for tip in tips {
        match revwalk.push(*tip) {
            Err(error) => return Err(error),
            Ok(()) => {}
        }
    }

    let mut commits = Vec::new();
    for step in revwalk {
        let oid = match step {
            Err(error) => return Err(error),
            Ok(oid) => oid,
        };
        if commits.len() >= max_commits {
            return Ok((commits, true));
        }
        let commit = match repo.find_commit(oid) {
            Err(error) => return Err(error),
            Ok(commit) => commit,
        };
        let author = commit.author();
        commits.push(CommitRow {
            oid,
            short: short_id(oid),
            summary: commit.summary().ok().flatten().unwrap_or("").to_owned(),
            message: commit.message().unwrap_or("").to_owned(),
            author: author.name().unwrap_or("?").to_owned(),
            email: author.email().unwrap_or("").to_owned(),
            time: commit.time().seconds(),
            parents: commit.parent_ids().collect(),
            refs: labels.remove(&oid).unwrap_or_default(),
            heads_of: Vec::new(),
            wt_mask: 0,
        });
    }
    return Ok((commits, false));
}

fn worktree_info(name: &str, worktree: &Worktree) -> WorktreeInfo {
    let prunable = worktree.validate().is_err();
    let mut info = WorktreeInfo {
        name: name.to_owned(),
        path: worktree.path().to_path_buf(),
        branch: None,
        head: None,
        dirty: false,
        locked: matches!(worktree.is_locked(), Ok(WorktreeLockStatus::Locked(_))),
        prunable,
    };
    if !prunable {
        match Repository::open_from_worktree(worktree) {
            Err(_) => {}
            Ok(repo) => {
                let (head, branch) = head_info(&repo);
                info.head = head;
                info.branch = branch;
                info.dirty = is_dirty(&repo);
            }
        }
    }
    return info;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn branch(full: &str, tip: u8) -> Branch {
        let (kind, name) = classify_ref(full).expect("the test gives a branch");
        return Branch {
            full: full.to_owned(),
            kind,
            name: name.to_owned(),
            tip: oid(tip),
        };
    }

    #[test]
    fn classify_ref_keeps_only_the_branches_and_the_tags() {
        assert_eq!(
            classify_ref("refs/tags/v1"),
            Some((RefKind::Tag, "v1")),
            "a tag"
        );
        assert_eq!(
            classify_ref("refs/remotes/origin/HEAD"),
            None,
            "remote HEAD"
        );
        assert_eq!(classify_ref("refs/stash"), None, "stash");
    }

    fn commit(id: u8, parents: &[u8]) -> CommitRow {
        return CommitRow {
            oid: oid(id),
            short: String::new(),
            summary: String::new(),
            message: String::new(),
            author: String::new(),
            email: String::new(),
            time: 0,
            parents: parents.iter().map(|&parent| return oid(parent)).collect(),
            refs: Vec::new(),
            heads_of: Vec::new(),
            wt_mask: 0,
        };
    }

    #[test]
    fn items_are_sorted_and_a_checked_out_branch_is_a_worktree() {
        let branches = vec![
            branch("refs/remotes/origin/main", 1),
            branch("refs/heads/main", 1),
            branch("refs/heads/Fix", 2),
        ];
        let worktrees = [
            worktree("main", Some("main"), Some(1)),
            worktree("spike", Some("detached HEAD"), Some(3)),
        ];
        let items = collect_items(branches, &worktrees);
        let got: Vec<(&str, ItemKind, Option<usize>)> = items
            .iter()
            .map(|item| return (item.name.as_str(), item.kind, item.worktree))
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

    #[test]
    fn mask_bit_is_empty_after_64_positions() {
        assert_eq!(mask_bit(0), 1);
        assert_eq!(mask_bit(63), 1_u64 << 63_u32);
        assert_eq!(mask_bit(64), 0);
    }

    fn oid(byte: u8) -> Oid {
        return Oid::from_bytes(&[byte; 20]).expect("20 bytes make an oid");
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
        let index: HashMap<Oid, usize> = commits
            .iter()
            .enumerate()
            .map(|(row, commit)| return (commit.oid, row))
            .collect();
        let masks = reach_masks(&commits, &index, &[Some(oid(3)), Some(oid(4)), None]);
        assert_eq!(masks, [0b10, 0b01, 0b11, 0b11]);
    }

    fn worktree(name: &str, branch: Option<&str>, head: Option<u8>) -> WorktreeInfo {
        return WorktreeInfo {
            name: name.to_owned(),
            path: PathBuf::from(format!("/wt/{name}")),
            branch: branch.map(str::to_owned),
            head: head.map(oid),
            dirty: false,
            locked: false,
            prunable: false,
        };
    }
}
