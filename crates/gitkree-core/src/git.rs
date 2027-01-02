//! Reads a git repository: its worktrees, its branches and its history.
//! The worker thread runs it: a read in the render loop would stop the window.

use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt;
use std::fmt::Display;
use std::fmt::Formatter;
use std::hash::BuildHasher;
use std::path::Path;
use std::path::PathBuf;

use git2::BranchType;
use git2::Oid;
use git2::Reference;
use git2::Repository;
use git2::Sort;
use git2::Worktree;
use git2::WorktreeLockStatus;
use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;

use crate::changes;
use crate::changes::WorktreeStatus;
use crate::colors;
use crate::graph;
use crate::graph::Layout;
use crate::graph::Node;
use crate::names::BranchName;
use crate::names::RefName;
use crate::names::WorktreeName;
use crate::paths::GitFolder;
use crate::paths::ProjectPath;
use crate::paths::WorktreePath;
use crate::people;
use crate::people::Person;
use crate::positions::ColorIndex;
use crate::positions::CommitIndex;
use crate::positions::ItemIndex;
use crate::positions::RowIndex;
use crate::positions::WorktreeIndex;
use crate::push;
use crate::resolve;
use crate::resolve::Progress;
use crate::settings;
use crate::settings::Settings;
use crate::stash;
use crate::stash::Stash;

/// The names of the main branch, after the default branch of `origin`.
pub(crate) const MAIN_NAMES: [&str; 2] = ["main", "master"];
/// The membership mask is a u64: 64 worktrees maximum for each repository.
pub const MAX_WORKTREES: usize = 64;

/// The prefix of the branches of `origin`.
const ORIGIN_PREFIX: &str = "refs/remotes/origin/";

/// What tells an item from the others: it stays the same between two loads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemKey {
    /// A branch, also when a worktree has it.
    Ref(RefName),
    /// A worktree without a branch: its folder.
    Worktree(WorktreePath),
}

/// What a selectable item of the sidebar is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    LocalBranch,
    RemoteBranch,
    /// A worktree: a local branch that a worktree has, or a worktree without a branch.
    Worktree,
}

/// Why a repository cannot load.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("the repository has no main worktree")]
    NoMainWorktree,
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("cannot read the history: {}", .0.message())]
    ReadHistory(#[source] git2::Error),
    #[error("cannot read the branches and the tags: {}", .0.message())]
    ReadRefs(#[source] git2::Error),
    #[error("cannot read the worktrees: {}", .0.message())]
    ReadWorktrees(#[source] git2::Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
    LocalBranch,
    RemoteBranch,
    Tag,
}

#[derive(Clone, Debug)]
pub struct CommitRow {
    pub author: Person,
    pub author_time: i64,
    pub co_authors: Vec<Person>,
    pub committer: Person,
    /// The message without its summary and without the trailers of the co-authors.
    pub description: String,
    /// The worktrees whose HEAD points to this commit.
    pub heads_of: Vec<WorktreeIndex>,
    /// The full message, with the trailers.
    pub message: String,
    pub oid: Oid,
    /// The item whose branch the commit is in, in the items of the snapshot: the closest branch
    /// above the commit. A commit of the main branch has none.
    pub owner: Option<ItemIndex>,
    pub parents: Vec<Oid>,
    pub refs: Vec<RefLabel>,
    pub short: ShortId,
    pub summary: String,
    /// The time of the committer.
    pub time: i64,
    /// bit i = commit is reachable from the HEAD of worktree i.
    pub wt_mask: u64,
}

/// How far a local branch is from its upstream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Divergence {
    /// The commits that the branch has and its upstream does not have: the ones to push.
    pub ahead: usize,
    /// The commits that the upstream has and the branch does not have: the ones to pull.
    pub behind: usize,
}

/// An item that the user can select to see its history: a branch or a worktree.
#[derive(Clone, Debug)]
pub struct Item {
    /// The distance to the upstream of a local branch. None without an upstream, or when the
    /// upstream branch is missing.
    pub divergence: Option<Divergence>,
    /// true when only a force push can send the local branch: its pushed commits were written again.
    pub is_rewritten: bool,
    pub key: ItemKey,
    pub kind: ItemKind,
    pub name: String,
    pub tip: Oid,
    /// The worktree that has this item, if one has it.
    pub worktree: Option<WorktreeIndex>,
}

impl Item {
    /// The full name of the branch of the item. None for a worktree without a branch.
    #[must_use = "it only reads a value"]
    pub const fn full_name(&self) -> Option<&RefName> {
        match &self.key {
            ItemKey::Ref(full) => return Some(full),
            ItemKey::Worktree(_) => return None,
        }
    }

    /// The local branch of the item, also when a worktree has it.
    #[must_use = "it only makes a value"]
    pub fn local_branch(&self) -> Option<BranchName> {
        return self.full_name().or_none()?.local_branch();
    }
}

/// Why a repository cannot open.
#[derive(Debug, thiserror::Error)]
#[error("cannot open the repository: {}", .0.message())]
pub struct OpenError(#[source] git2::Error);

#[derive(Clone, Debug)]
pub struct RefLabel {
    pub kind: RefKind,
    pub name: RefName,
}

#[derive(Debug)]
pub struct RepoSnapshot {
    /// For each item, the number of its color: see [`colors::COLOR_COUNT`]. None for an item without a commit
    /// of its own.
    pub colors: Vec<Option<ColorIndex>>,
    pub commits: Vec<CommitRow>,
    /// Common .git folder.
    pub git_dir: GitFolder,
    /// The rows of `uncommitted`, then the rows of `commits`.
    pub graph: Layout,
    /// The position of each commit in `commits`.
    pub index: HashMap<Oid, CommitIndex>,
    /// The branches and the worktrees, sorted by name.
    pub items: Vec<Item>,
    pub name: String,
    /// Root of the main worktree.
    pub path: ProjectPath,
    /// The URL of `origin` and the upstreams of the branches.
    pub settings: Settings,
    /// The stashes, the last one first.
    pub stashes: Vec<Stash>,
    /// true if the history stops at `max_commits`.
    pub truncated: bool,
    /// The worktrees with changes that are not committed, or with an operation in progress.
    pub uncommitted: Vec<Uncommitted>,
    /// Index 0 = main worktree.
    pub worktrees: Vec<WorktreeInfo>,
}

impl RepoSnapshot {
    /// The number of the color of a commit: the one of its branch. A commit of the main branch has none.
    #[must_use = "it only calculates a value"]
    pub fn color(
        &self,
        commit: &CommitRow,
    ) -> Option<ColorIndex> {
        let owner = commit.owner.or_none()?;
        return self.colors.get(owner.get()).copied().flatten();
    }

    /// A commit of the snapshot.
    #[must_use = "it only calculates a value"]
    pub fn commit(
        &self,
        oid: Oid,
    ) -> Option<&CommitRow> {
        let row = self.index.get(&oid).or_none()?;
        return self.commits.get(row.get());
    }

    /// The commits from `tip` to `oldest`, the last one first. None when `oldest` is not in this line, or when
    /// one of them does not have one parent.
    #[must_use = "it only calculates a value"]
    pub fn commit_line(
        &self,
        tip: Oid,
        oldest: Oid,
    ) -> Option<Vec<&CommitRow>> {
        let mut line = Vec::new();
        let mut next = tip;
        loop {
            let commit = self.commit(next).or_none()?;
            line.push(commit);
            match commit.parents.as_slice() {
                [_] if next == oldest => return Some(line),
                [parent] => next = *parent,
                [] | [_, _, ..] => return None,
            }
        }
    }

    /// The commits from `tip` to `oldest` by the first parents, the last one first. A merge can be one of them.
    /// None when `oldest` is not in this line.
    #[must_use = "it only calculates a value"]
    pub fn first_parent_line(
        &self,
        tip: Oid,
        oldest: Oid,
    ) -> Option<Vec<&CommitRow>> {
        let mut line = Vec::new();
        let mut next = tip;
        loop {
            let commit = self.commit(next).or_none()?;
            line.push(commit);
            if next == oldest {
                return Some(line);
            }
            next = *commit.parents.first().or_none()?;
        }
    }

    /// The row of a commit in the graph.
    #[must_use = "it only calculates a value"]
    pub fn graph_row(
        &self,
        oid: Oid,
    ) -> Option<RowIndex> {
        return self.index.get(&oid).map(|row| {
            return RowIndex::new(row.get().saturating_add(self.uncommitted.len()));
        });
    }

    /// The branches and the worktrees that have a commit.
    #[must_use = "it only calculates a value"]
    pub fn items_with(
        &self,
        oid: Oid,
    ) -> Vec<&Item> {
        let end = match self.index.get(&oid) {
            None => return Vec::new(),
            Some(&row) => row,
        };
        // The children are before their parents
        let mut found = HashSet::from([oid]);
        for commit in self.commits.iter().take(end.get()).rev() {
            if commit.parents.iter().any(|parent| return found.contains(parent)) {
                found.insert(commit.oid);
            }
        }
        return self
            .items
            .iter()
            .filter(|item| return found.contains(&item.tip))
            .collect();
    }

    /// The number of the commits that `tip` has, that `base` does not have, and that a remote branch has.
    #[must_use = "it only calculates a value"]
    pub fn pushed_count(
        &self,
        tip: Oid,
        base: Oid,
    ) -> usize {
        let remotes = self
            .items
            .iter()
            .filter(|item| return item.kind == ItemKind::RemoteBranch)
            .map(|item| return item.tip);
        let pushed = self.ancestors(remotes);
        let kept = self.ancestors([base]);
        return self
            .ancestors([tip])
            .iter()
            .filter(|oid| return pushed.contains(*oid) && !kept.contains(*oid))
            .count();
    }

    /// The commits that the `tips` have, and the tips.
    fn ancestors(
        &self,
        tips: impl IntoIterator<Item = Oid>,
    ) -> HashSet<Oid> {
        let mut found: HashSet<Oid> = tips.into_iter().collect();
        // The children are before their parents
        for commit in &self.commits {
            if found.contains(&commit.oid) {
                found.extend(&commit.parents);
            }
        }
        return found;
    }
}

/// The first 8 characters of a commit id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortId(String);

impl ShortId {
    #[must_use = "it only reads a value"]
    pub fn as_str(&self) -> &str {
        return &self.0;
    }
}

impl Display for ShortId {
    fn fmt(
        &self,
        f: &mut Formatter<'_>,
    ) -> fmt::Result {
        return f.pad(&self.0);
    }
}

/// A row of the graph for the changes of a worktree that are not committed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Uncommitted {
    /// The row where the line to the last commit of the worktree ends: see [`graph::line_end`].
    pub line_end: RowIndex,
    pub worktree: WorktreeIndex,
}

#[derive(Clone, Debug)]
pub struct WorktreeInfo {
    /// None for a detached HEAD, and in a repository without a commit.
    pub branch: Option<BranchName>,
    /// The files that are not committed. Empty when the worktree cannot be read.
    pub changes: WorktreeStatus,
    pub head: Option<Oid>,
    pub locked: bool,
    /// "main" for the main worktree, or the git name of the worktree.
    pub name: WorktreeName,
    pub path: WorktreePath,
    /// The operation that is in progress. The HEAD has no branch during a rebase.
    pub progress: Option<Progress>,
    /// The folder is missing. The worktree keeps its branch until git forgets it.
    pub prunable: bool,
    /// The distance of the HEAD of this worktree to the HEAD of the main worktree. None for the main
    /// worktree, and when a HEAD is missing.
    pub versus_main: Option<Divergence>,
}

impl WorktreeInfo {
    /// Tells if the graph has a row for its changes, or for its operation: the user must continue it. Without the
    /// folder, nothing can.
    #[must_use = "it only reads a value"]
    pub const fn has_row(&self) -> bool {
        return !self.prunable && (!self.changes.is_empty() || self.progress.is_some());
    }

    /// The branch of the worktree, or "detached HEAD". None in a repository without a commit.
    #[must_use = "it only reads a value"]
    pub fn head_text(&self) -> Option<&str> {
        return self
            .branch
            .as_ref()
            .map(BranchName::as_str)
            .or_else(|| return self.head.map(|_| return "detached HEAD"));
    }

    /// The branch that the worktree keeps: the one of its HEAD, or the one of its rebase.
    #[must_use = "it only reads a value"]
    pub fn held_branch(&self) -> Option<&BranchName> {
        let rebased = self.progress.as_ref().and_then(|found| return found.branch.as_ref());
        return self.branch.as_ref().or(rebased);
    }
}

/// A local or a remote branch.
struct Branch {
    /// The full ref name.
    full: RefName,
    kind: RefKind,
    tip: Oid,
}

/// A worktree that has changes, and its last commit.
#[derive(Debug, PartialEq, Eq)]
struct ChangedWorktree {
    head: Oid,
    worktree: WorktreeIndex,
}

/// Where HEAD is. A repository without a commit has none of the two, and a detached HEAD has no branch.
#[derive(Default)]
struct HeadInfo {
    branch: Option<BranchName>,
    oid: Option<Oid>,
}

/// The commits that the graph shows, the children before the parents.
struct History {
    commits: Vec<CommitRow>,
    /// The repository has more commits.
    is_truncated: bool,
}

/// The labels of the commits, and the branches.
struct Refs {
    branches: Vec<Branch>,
    labels: HashMap<Oid, Vec<RefLabel>>,
}

/// The common .git folder of a project (to watch), also if `project` is a linked worktree.
///
/// # Errors
/// When `project` is not in a repository.
pub fn common_folder(project: &ProjectPath) -> Result<GitFolder, OpenError> {
    return open_main(project).map(|repo| return GitFolder::new(repo.commondir()));
}

/// The branch of HEAD. A detached HEAD has none.
pub(crate) fn head_branch(head: &Reference<'_>) -> Option<BranchName> {
    if !head.is_branch() {
        return None;
    }
    return BranchName::new(head.shorthand().ok().or_none()?).ok();
}

/// Reads the repository that contains `project`. The history stops at `max_commits`.
///
/// # Errors
/// When `project` is not in a repository, or when the repository cannot be read.
pub fn load(
    project: &ProjectPath,
    max_commits: usize,
) -> Result<RepoSnapshot, LoadError> {
    let repo = open_main(project).or_error()?;
    let mut worktrees = collect_worktrees(&repo).map_err(LoadError::ReadWorktrees).or_error()?;
    set_versus_main(&repo, &mut worktrees);
    let root = match worktrees.first() {
        None => return Err(LoadError::NoMainWorktree),
        Some(main) => ProjectPath::new(main.path.as_path()),
    };
    let name = root.as_path().file_name().map_or_else(
        || return root.to_string(),
        |folder| return folder.to_string_lossy().into_owned(),
    );
    let refs = collect_refs(&repo).map_err(LoadError::ReadRefs).or_error()?;
    let tips: Vec<Oid> = refs
        .branches
        .iter()
        .map(|branch| return branch.tip)
        .chain(worktrees.iter().filter_map(|worktree| return worktree.head))
        .collect();
    let History {
        mut commits,
        is_truncated,
    } = walk(&repo, &tips, refs.labels, max_commits)
        .map_err(LoadError::ReadHistory)
        .or_error()?;
    let origin_head = repo
        .find_reference("refs/remotes/origin/HEAD")
        .ok()
        .and_then(|head| return head.symbolic_target().ok().flatten().map(str::to_owned));
    let main_tip = main_tip(&refs.branches, origin_head.as_deref());
    let mut items = collect_items(refs.branches, &worktrees);
    set_divergences(&repo, &mut items);

    let index: HashMap<Oid, CommitIndex> = commits
        .iter()
        .enumerate()
        .map(|(row, commit)| return (commit.oid, CommitIndex::new(row)))
        .collect();

    set_worktrees(&mut commits, &index, &worktrees);
    let changed = changed_worktrees(&worktrees);
    let heads_of_changes: Vec<Oid> = changed.iter().map(|worktree| return worktree.head).collect();
    let main = first_parents(&commits, &index, main_tip);
    let owners = owners(&commits, &index, &items, &main);
    for (commit, owner) in commits.iter_mut().zip(owners) {
        commit.owner = owner;
    }
    let graph = graph::layout(
        &heads_of_changes,
        &main,
        commits.iter().map(|commit| {
            return Node {
                oid: commit.oid,
                parents: &commit.parents,
            };
        }),
    );
    let uncommitted = changed
        .iter()
        .enumerate()
        .map(|(row, change)| {
            return Uncommitted {
                line_end: graph::line_end(&graph.rows, RowIndex::new(row)),
                worktree: change.worktree,
            };
        })
        .collect();

    let settings = settings::read(&repo);
    let with_commits = commits.iter().filter_map(|commit| return commit.owner).collect();

    return Ok(RepoSnapshot {
        colors: colors::assign(&items, &with_commits, &settings),
        commits,
        git_dir: GitFolder::new(repo.commondir()),
        graph,
        index,
        items,
        name,
        path: root,
        settings,
        stashes: stash::list(&repo).unwrap_or_default(),
        truncated: is_truncated,
        uncommitted,
        worktrees,
    });
}

/// The folder of the main worktree. Without one, the folder of git.
pub(crate) fn main_root(main: &Repository) -> PathBuf {
    // The components remove the '/' that libgit2 puts at the end
    return main
        .workdir()
        .unwrap_or_else(|| return main.path())
        .components()
        .collect();
}

/// The bit of a tip in a mask. A position after the 64 bits has no bit.
#[must_use = "it only calculates a value"]
pub fn mask_bit(position: usize) -> u64 {
    return u32::try_from(position)
        .ok()
        .and_then(|shift| return 1_u64.checked_shl(shift))
        .unwrap_or(0);
}

/// Opens the repository of a worktree: its HEAD and its index are the ones of the worktree.
pub(crate) fn open(worktree: &WorktreePath) -> Result<Repository, OpenError> {
    return Repository::open(worktree.as_path()).map_err(OpenError);
}

/// Opens the main repository, also if `project` is a linked worktree.
pub(crate) fn open_main(project: &ProjectPath) -> Result<Repository, OpenError> {
    let repo = Repository::discover(project.as_path()).map_err(OpenError).or_error()?;
    if repo.is_worktree() {
        return Repository::open(repo.commondir()).map_err(OpenError);
    }
    return Ok(repo);
}

/// Gives a mask for each commit: bit k is set when `tips[k]` can reach it, for the first 64 tips.
/// The children come before the parents: one pass is then sufficient.
#[must_use = "it only calculates a value"]
pub fn reach_masks<S>(
    commits: &[CommitRow],
    index: &HashMap<Oid, CommitIndex, S>,
    tips: &[Option<Oid>],
) -> Vec<u64>
where
    S: BuildHasher,
{
    let mut masks = vec![0_u64; commits.len()];
    for (position, tip) in tips.iter().enumerate() {
        match tip
            .and_then(|oid| return index.get(&oid))
            .and_then(|&row| return masks.get_mut(row.get()))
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
                .and_then(|&parent_row| return masks.get_mut(parent_row.get()))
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

#[must_use = "it only calculates a value"]
pub fn short_id(oid: Oid) -> ShortId {
    return ShortId(oid.to_string().chars().take(8).collect());
}

/// The worktrees that have changes or an operation in progress, with their last commit. The changes before the first
/// commit of a repository have no row: the graph has no commit to link them to.
fn changed_worktrees(worktrees: &[WorktreeInfo]) -> Vec<ChangedWorktree> {
    return worktrees
        .iter()
        .enumerate()
        .filter(|(_, worktree)| return worktree.has_row())
        .filter_map(|(position, worktree)| {
            return worktree.head.map(|head| {
                return ChangedWorktree {
                    head,
                    worktree: WorktreeIndex::new(position),
                };
            });
        })
        .collect();
}

/// The selectable items: the local and the remote branches, and the worktrees without a branch.
/// A local branch that a worktree has is a worktree item.
fn collect_items(
    branches: Vec<Branch>,
    worktrees: &[WorktreeInfo],
) -> Vec<Item> {
    let mut items: Vec<Item> = branches
        .into_iter()
        .map(|branch| {
            let worktree = match branch.kind {
                RefKind::LocalBranch => worktrees
                    .iter()
                    .position(|worktree| {
                        return worktree.head.is_some()
                            && worktree.held_branch().map(BranchName::as_str) == Some(branch.full.short());
                    })
                    .map(WorktreeIndex::new),
                RefKind::RemoteBranch | RefKind::Tag => None,
            };
            let kind = match (branch.kind, worktree) {
                (_, Some(_)) => ItemKind::Worktree,
                (RefKind::RemoteBranch, None) => ItemKind::RemoteBranch,
                (RefKind::LocalBranch | RefKind::Tag, None) => ItemKind::LocalBranch,
            };
            return Item {
                divergence: None,
                is_rewritten: false,
                name: branch.full.short().to_owned(),
                key: ItemKey::Ref(branch.full),
                kind,
                tip: branch.tip,
                worktree,
            };
        })
        .collect();
    // The worktrees without a branch (detached HEAD)
    for (position, worktree) in worktrees.iter().enumerate() {
        let position = WorktreeIndex::new(position);
        let has_item = items.iter().any(|item| return item.worktree == Some(position));
        match (has_item, worktree.head) {
            (false, Some(tip)) => {
                items.push(Item {
                    divergence: None,
                    is_rewritten: false,
                    key: ItemKey::Worktree(worktree.path.clone()),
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
    let references = repo.references().or_error()?;
    let mut labels: HashMap<Oid, Vec<RefLabel>> = HashMap::new();
    let mut branches = Vec::new();
    for reference in references.flatten() {
        let full = match reference.name().ok().map(RefName::new) {
            None | Some(Err(_)) => continue,
            Some(Ok(full)) => full,
        };
        let kind = match ref_kind(&full) {
            None => continue,
            Some(found) => found,
        };
        let tip = match reference.peel_to_commit() {
            Err(_) => continue,
            Ok(commit) => commit.id(),
        };
        if kind != RefKind::Tag {
            branches.push(Branch {
                full: full.clone(),
                kind,
                tip,
            });
        }
        labels.entry(tip).or_default().push(RefLabel { kind, name: full });
    }
    return Ok(Refs { branches, labels });
}

fn collect_worktrees(main: &Repository) -> Result<Vec<WorktreeInfo>, git2::Error> {
    let names = main.worktrees().or_error()?;
    let main_path = WorktreePath::new(main_root(main));
    let main_head = head_info(main);
    let mut out = vec![WorktreeInfo {
        name: WorktreeName::main(),
        changes: changes::uncommitted_files(&main_path).unwrap_or_default(),
        path: main_path,
        branch: main_head.branch,
        head: main_head.oid,
        locked: false,
        prunable: false,
        progress: resolve::progress(main),
        versus_main: None,
    }];

    for name in names.iter().flatten() {
        if out.len() >= MAX_WORKTREES {
            break;
        }
        match main.find_worktree(name) {
            Err(_) => {}
            Ok(worktree) => {
                let git_folder = main.commondir().join("worktrees").join(name);
                out.push(worktree_info(
                    WorktreeName::new(name),
                    &worktree,
                    &git_folder,
                ));
            }
        }
    }
    return Ok(out);
}

/// The distance of a local branch to its upstream, when the upstream branch exists.
fn divergence(
    repo: &Repository,
    name: &BranchName,
    tip: Oid,
) -> Option<Divergence> {
    let branch = repo.find_branch(name.as_str(), BranchType::Local).ok().or_none()?;
    let upstream = branch.upstream().ok().or_none()?;
    let target = upstream.get().target().or_none()?;
    let (ahead, behind) = repo.graph_ahead_behind(tip, target).ok().or_none()?;
    return Some(Divergence { ahead, behind });
}

/// The commit of `tip` and its first parents, in the loaded commits.
fn first_parents<S>(
    commits: &[CommitRow],
    index: &HashMap<Oid, CommitIndex, S>,
    tip: Option<Oid>,
) -> HashSet<Oid>
where
    S: BuildHasher,
{
    let mut chain = HashSet::new();
    let mut next = tip;
    while let Some(commit) = next
        .and_then(|oid| return index.get(&oid))
        .and_then(|&row| return commits.get(row.get()))
    {
        if !chain.insert(commit.oid) {
            break;
        }
        next = commit.parents.first().copied();
    }
    return chain;
}

fn head_info(repo: &Repository) -> HeadInfo {
    match repo.head() {
        // Empty repository or branch with no commit
        Err(_) => return HeadInfo::default(),
        Ok(head) => {
            let oid = head.peel_to_commit().ok().map(|commit| return commit.id());
            return HeadInfo {
                branch: head_branch(&head),
                oid,
            };
        }
    }
}

/// The tip of the main branch: the default branch of `origin` (`origin_head` is its full name), else
/// `main`, else `master`. The local branch comes before the branch of `origin`.
fn main_tip(
    branches: &[Branch],
    origin_head: Option<&str>,
) -> Option<Oid> {
    let default = origin_head.and_then(|full| return full.strip_prefix(ORIGIN_PREFIX));
    let names = default.into_iter().chain(MAIN_NAMES);
    let fulls = names.flat_map(|name| {
        return [
            format!("refs/heads/{name}"),
            format!("{ORIGIN_PREFIX}{name}"),
        ];
    });
    let mut found = fulls.filter_map(|full| {
        return branches
            .iter()
            .find(|branch| return branch.full.as_str() == full)
            .map(|branch| return branch.tip);
    });
    return found.next();
}

/// For each commit, the item whose last commit is the closest above it, along the first parents.
/// So the common commits of two branches have the color of the branch that stops lower.
fn owners<S>(
    commits: &[CommitRow],
    index: &HashMap<Oid, CommitIndex, S>,
    items: &[Item],
    main: &HashSet<Oid>,
) -> Vec<Option<ItemIndex>>
where
    S: BuildHasher,
{
    let mut owners = vec![None; commits.len()];
    let mut distances = vec![usize::MAX; commits.len()];
    for (position, item) in items.iter().enumerate() {
        let mut next = Some(item.tip);
        let mut distance = 0_usize;
        while let Some(row) = next
            .filter(|oid| return !main.contains(oid))
            .and_then(|oid| return index.get(&oid).copied())
        {
            let closer = distances.get(row.get()).is_some_and(|&known| return distance < known);
            if !closer {
                break;
            }
            match (
                owners.get_mut(row.get()),
                distances.get_mut(row.get()),
            ) {
                (Some(owner), Some(known)) => {
                    *owner = Some(ItemIndex::new(position));
                    *known = distance;
                }
                (None, _) | (_, None) => {}
            }
            next = commits
                .get(row.get())
                .and_then(|commit| return commit.parents.first().copied());
            distance = distance.saturating_add(1);
        }
    }
    return owners;
}

/// The kind of a ref. The stash, the notes and the remote HEAD have none.
fn ref_kind(full: &RefName) -> Option<RefKind> {
    if full.local_branch().is_some() {
        return Some(RefKind::LocalBranch);
    }
    return full.remote_branch().map_or_else(
        || return full.is_tag().then_some(RefKind::Tag),
        |name| return (!name.ends_with("/HEAD")).then_some(RefKind::RemoteBranch),
    );
}

/// Gives each local branch its distance to its upstream.
fn set_divergences(
    repo: &Repository,
    items: &mut [Item],
) {
    for item in items {
        let branch = match item.local_branch() {
            None => continue,
            Some(branch) => branch,
        };
        item.divergence = divergence(repo, &branch, item.tip);
        let is_split = item
            .divergence
            .is_some_and(|distance| return distance.ahead > 0 && distance.behind > 0);
        item.is_rewritten = is_split && push::is_rewritten(repo, &branch);
    }
}

/// Gives each linked worktree its distance to the main worktree.
fn set_versus_main(
    repo: &Repository,
    worktrees: &mut [WorktreeInfo],
) {
    let main_head = worktrees.first().and_then(|main| return main.head);
    for worktree in worktrees.iter_mut().skip(1) {
        worktree.versus_main = worktree
            .head
            .zip(main_head)
            .and_then(|(head, main)| return repo.graph_ahead_behind(head, main).ok())
            .map(|(ahead, behind)| return Divergence { ahead, behind });
    }
}

/// Gives each commit the worktrees that have it, and the ones whose last commit it is.
fn set_worktrees(
    commits: &mut [CommitRow],
    index: &HashMap<Oid, CommitIndex>,
    worktrees: &[WorktreeInfo],
) {
    let heads: Vec<Option<Oid>> = worktrees.iter().map(|worktree| return worktree.head).collect();
    let masks = reach_masks(commits, index, &heads);
    for (commit, mask) in commits.iter_mut().zip(masks) {
        commit.wt_mask = mask;
    }
    for (position, head) in heads.iter().enumerate() {
        match head
            .and_then(|oid| return index.get(&oid))
            .and_then(|&row| return commits.get_mut(row.get()))
        {
            None => {}
            Some(commit) => {
                commit.heads_of.push(WorktreeIndex::new(position));
            }
        }
    }
}

/// Reads the history from the tips, the children before the parents. It stops at `max_commits`.
fn walk(
    repo: &Repository,
    tips: &[Oid],
    mut labels: HashMap<Oid, Vec<RefLabel>>,
    max_commits: usize,
) -> Result<History, git2::Error> {
    let mut revwalk = repo.revwalk().or_error()?;
    revwalk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME).or_error()?;
    for tip in tips {
        revwalk.push(*tip).or_error()?;
    }

    let mut commits = Vec::new();
    for step in revwalk {
        let oid = step.or_error()?;
        if commits.len() >= max_commits {
            return Ok(History {
                commits,
                is_truncated: true,
            });
        }
        let commit = repo.find_commit(oid).or_error()?;
        let author = commit.author();
        let people::SplitBody {
            co_authors,
            description,
        } = people::split_co_authors(
            commit.message().unwrap_or(""),
            commit.body().ok().flatten().unwrap_or(""),
        );
        commits.push(CommitRow {
            oid,
            short: short_id(oid),
            summary: commit.summary().ok().flatten().unwrap_or("").to_owned(),
            description,
            message: String::from_utf8_lossy(commit.message_bytes()).into_owned(),
            author: Person::from_signature(&author),
            author_time: author.when().seconds(),
            co_authors,
            committer: Person::from_signature(&commit.committer()),
            time: commit.time().seconds(),
            parents: commit.parent_ids().collect(),
            refs: labels.remove(&oid).unwrap_or_default(),
            heads_of: Vec::new(),
            owner: None,
            wt_mask: 0,
        });
    }
    return Ok(History {
        commits,
        is_truncated: false,
    });
}

/// Reads a linked worktree. `git_folder` is its place in the `.git` folder: it stays when the folder is missing.
fn worktree_info(
    name: WorktreeName,
    worktree: &Worktree,
    git_folder: &Path,
) -> WorktreeInfo {
    let prunable = worktree.validate().is_err();
    let mut info = WorktreeInfo {
        name,
        path: WorktreePath::new(worktree.path()),
        branch: None,
        changes: WorktreeStatus::default(),
        head: None,
        locked: matches!(
            worktree.is_locked(),
            Ok(WorktreeLockStatus::Locked(_))
        ),
        prunable,
        progress: None,
        versus_main: None,
    };
    // Without its folder, libgit2 does not open the worktree itself
    let opened = Repository::open_from_worktree(worktree).or_else(|_| return Repository::open(git_folder));
    match opened {
        Err(_) => {}
        Ok(repo) => {
            let head = head_info(&repo);
            info.head = head.oid;
            info.branch = head.branch;
            info.changes = changes::uncommitted_files(&info.path).unwrap_or_default();
            info.progress = resolve::progress(&repo);
        }
    }
    return info;
}

#[cfg(test)]
mod tests {
    use crate::paths::RepoFilePath;
    use std::fs;

    use git2::Signature;
    use tempfile::TempDir;

    use super::*;
    use crate::changes::ChangeKind;
    use crate::changes::ChangedFile;
    use crate::fixture::branch_name;
    use crate::fixture::ref_name;
    use crate::resolve::Operation;

    fn branch(
        full: &str,
        tip: u8,
    ) -> Branch {
        let full = ref_name(full);
        return Branch {
            kind: ref_kind(&full).expect("the test gives a branch"),
            full,
            tip: oid(tip),
        };
    }

    #[test]
    fn changed_worktrees_need_a_change_and_a_commit() {
        let change = ChangedFile {
            kind: ChangeKind::Added,
            old_path: None,
            path: RepoFilePath::new("new"),
        };
        let mut worktrees = [
            worktree("clean", None, Some(1)),
            worktree("changed", None, Some(2)),
            worktree("empty", None, None),
        ];
        for changed in worktrees.iter_mut().skip(1) {
            changed.changes.unstaged.push(change.clone());
        }
        assert_eq!(
            changed_worktrees(&worktrees),
            [ChangedWorktree {
                head: oid(2),
                worktree: WorktreeIndex::new(1)
            }]
        );
    }

    fn commit(
        byte: u8,
        parents: &[u8],
    ) -> CommitRow {
        return CommitRow {
            oid: oid(byte),
            short: short_id(oid(byte)),
            summary: String::new(),
            description: String::new(),
            author: Person::default(),
            author_time: 0,
            co_authors: Vec::new(),
            committer: Person::default(),
            time: 0,
            parents: parents.iter().map(|&parent| return oid(parent)).collect(),
            refs: Vec::new(),
            message: String::new(),
            heads_of: Vec::new(),
            owner: None,
            wt_mask: 0,
        };
    }

    #[test]
    fn commit_line_stops_at_a_merge_and_at_the_first_commit() {
        let snap = forked();
        let ids = |tip: u8, oldest: u8| {
            return snap.commit_line(oid(tip), oid(oldest)).map(|line| {
                return line.iter().map(|commit| return commit.oid).collect();
            });
        };
        assert_eq!(ids(4, 2), Some(vec![oid(4), oid(2)]));
        assert_eq!(ids(4, 3), None, "not in the line");
        assert_eq!(
            ids(4, 1),
            None,
            "the first commit has no parent"
        );
        assert_eq!(ids(5, 3), None, "a merge");
    }

    #[test]
    fn first_parent_line_goes_through_a_merge_to_the_first_commit() {
        let snap = forked();
        let ids = |tip: u8, oldest: u8| {
            return snap.first_parent_line(oid(tip), oid(oldest)).map(|line| {
                return line.iter().map(|commit| return commit.oid).collect();
            });
        };
        assert_eq!(
            ids(5, 1),
            Some(vec![oid(5), oid(3), oid(1)])
        );
        assert_eq!(ids(4, 4), Some(vec![oid(4)]));
        assert_eq!(
            ids(5, 2),
            None,
            "the second parent of the merge"
        );
    }

    #[test]
    fn first_parents_follow_the_first_parent_of_the_tip() {
        // 1 merges 3 into 2, and 2 and 3 come from 4
        let commits = [
            commit(1, &[2, 3]),
            commit(2, &[4]),
            commit(3, &[4]),
            commit(4, &[]),
        ];
        let index: HashMap<Oid, CommitIndex> = commits
            .iter()
            .enumerate()
            .map(|(row, row_commit)| return (row_commit.oid, CommitIndex::new(row)))
            .collect();
        let chain = first_parents(&commits, &index, Some(oid(1)));
        assert_eq!(
            chain,
            HashSet::from([oid(1), oid(2), oid(4)])
        );
        assert!(first_parents(&commits, &index, None).is_empty());
        assert!(
            first_parents(&commits, &index, Some(oid(9))).is_empty(),
            "not loaded"
        );
    }

    /// `one` is at 4, after 2. `two` is at 5, a merge of 3 and 2. `origin/two` is at 3. All start from 1.
    fn forked() -> RepoSnapshot {
        let commits = vec![
            commit(5, &[3, 2]),
            commit(4, &[2]),
            commit(3, &[1]),
            commit(2, &[1]),
            commit(1, &[]),
        ];
        let items = [
            (
                "refs/heads/one",
                ItemKind::LocalBranch,
                4,
            ),
            (
                "refs/heads/two",
                ItemKind::LocalBranch,
                5,
            ),
            (
                "refs/remotes/origin/two",
                ItemKind::RemoteBranch,
                3,
            ),
        ]
        .map(|(key, kind, tip)| {
            return Item {
                divergence: None,
                is_rewritten: false,
                key: ItemKey::Ref(ref_name(key)),
                kind,
                name: key.to_owned(),
                tip: oid(tip),
                worktree: None,
            };
        });
        return RepoSnapshot {
            colors: Vec::new(),
            index: commits
                .iter()
                .enumerate()
                .map(|(row, found)| return (found.oid, CommitIndex::new(row)))
                .collect(),
            commits,
            git_dir: GitFolder::new(PathBuf::new()),
            graph: Layout::default(),
            items: items.to_vec(),
            name: String::new(),
            path: ProjectPath::new(PathBuf::new()),
            settings: Settings::default(),
            stashes: Vec::new(),
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: Vec::new(),
        };
    }

    #[test]
    fn has_row_needs_the_folder_and_a_change_or_an_operation() {
        let mut worktree = worktree("linked", None, Some(1));
        assert!(!worktree.has_row(), "no change");
        worktree.progress = Some(Progress {
            branch: None,
            commit: None,
            number: 1,
            onto: None,
            operation: Operation::Revert,
            total: 2,
        });
        assert!(worktree.has_row());
        worktree.prunable = true;
        assert!(
            !worktree.has_row(),
            "nothing can continue the revert"
        );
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
            worktree("spike", None, Some(3)),
        ];
        let items = collect_items(branches, &worktrees);
        let got: Vec<_> = items
            .iter()
            .map(|item| {
                return (
                    item.name.as_str(),
                    item.kind,
                    item.worktree,
                );
            })
            .collect();
        assert_eq!(
            got,
            [
                ("Fix", ItemKind::LocalBranch, None),
                (
                    "main",
                    ItemKind::Worktree,
                    Some(WorktreeIndex::new(0))
                ),
                (
                    "origin/main",
                    ItemKind::RemoteBranch,
                    None
                ),
                (
                    "spike (detached)",
                    ItemKind::Worktree,
                    Some(WorktreeIndex::new(1))
                ),
            ]
        );
        assert_eq!(
            items[3].key,
            ItemKey::Worktree(WorktreePath::new("/wt/spike"))
        );
    }

    #[test]
    fn items_with_a_commit_and_the_commits_that_a_remote_has() {
        let snap = forked();
        let names = |id: u8| -> Vec<&str> {
            return snap
                .items_with(oid(id))
                .iter()
                .map(|item| return item.name.as_str())
                .collect();
        };
        assert_eq!(names(4), ["refs/heads/one"]);
        assert_eq!(
            names(2),
            ["refs/heads/one", "refs/heads/two"]
        );
        assert_eq!(
            names(3),
            [
                "refs/heads/two",
                "refs/remotes/origin/two"
            ]
        );
        assert_eq!(names(9), Vec::<&str>::new());
        assert_eq!(snap.pushed_count(oid(4), oid(2)), 0);
        assert_eq!(snap.pushed_count(oid(5), oid(1)), 1);
        assert_eq!(snap.pushed_count(oid(5), oid(3)), 0);
    }

    #[test]
    fn load_gives_the_distance_of_a_branch_to_its_upstream() {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let tree = repo
            .find_tree(repo.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let commit_at = |reference: &str, parent: Option<Oid>| {
            let author = Signature::now("Test", "test@example.com").unwrap();
            let parents: Vec<_> = parent
                .map(|oid| return repo.find_commit(oid).unwrap())
                .into_iter()
                .collect();
            let parents: Vec<_> = parents.iter().collect();
            return repo
                // The name of the branch as message: two commits never have the same id
                .commit(
                    Some(reference),
                    &author,
                    &author,
                    reference,
                    &tree,
                    &parents,
                )
                .unwrap();
        };
        let root = commit_at("refs/heads/main", None);
        let pushed = commit_at("refs/remotes/origin/main", Some(root));
        commit_at("refs/remotes/origin/main", Some(pushed));
        commit_at("refs/heads/main", Some(root));
        commit_at("refs/heads/alone", Some(root));
        // libgit2 finds the upstream with the fetch refspec of the remote
        repo.remote(
            "origin",
            "https://example.invalid/a.git",
        )
        .unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("branch.main.remote", "origin").unwrap();
        config.set_str("branch.main.merge", "refs/heads/main").unwrap();
        config.set_str("branch.gone.remote", "origin").unwrap();
        config.set_str("branch.gone.merge", "refs/heads/gone").unwrap();
        repo.branch(
            "gone",
            &repo.find_commit(root).unwrap(),
            false,
        )
        .unwrap();
        let snap = load(&ProjectPath::new(dir.path()), 10).unwrap();
        let of = |name: &str| {
            return snap
                .items
                .iter()
                .find(|item| return item.name == name)
                .map(|item| return item.divergence);
        };
        let main = Divergence { ahead: 1, behind: 2 };
        assert_eq!(of("main"), Some(Some(main)));
        assert_eq!(of("alone"), Some(None), "no upstream");
        assert_eq!(
            of("gone"),
            Some(None),
            "the upstream branch is missing"
        );
        assert_eq!(
            of("origin/main"),
            Some(None),
            "a remote branch"
        );
    }

    #[test]
    fn load_gives_the_distance_of_each_worktree_to_the_main_worktree() {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let author = Signature::now("Test", "test@example.com").unwrap();
        let tree = repo
            .find_tree(repo.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let commit_on = |reference: &str, parent: Oid| {
            let parent = repo.find_commit(parent).unwrap();
            // The name of the branch as message: two commits never have the same id
            return repo
                .commit(
                    Some(reference),
                    &author,
                    &author,
                    reference,
                    &tree,
                    &[&parent],
                )
                .unwrap();
        };
        let root = repo
            .commit(
                Some("HEAD"),
                &author,
                &author,
                "root",
                &tree,
                &[],
            )
            .unwrap();
        repo.branch(
            "feature",
            &repo.find_commit(root).unwrap(),
            false,
        )
        .unwrap();
        commit_on("refs/heads/feature", root);
        commit_on("HEAD", root);
        let reference = repo.find_reference("refs/heads/feature").unwrap();
        let mut options = git2::WorktreeAddOptions::new();
        repo.worktree(
            "linked",
            &dir.path().join(".git/linked"),
            Some(options.reference(Some(&reference))),
        )
        .unwrap();
        let snap = load(&ProjectPath::new(dir.path()), 10).unwrap();
        let distances: Vec<Option<Divergence>> = snap
            .worktrees
            .iter()
            .map(|worktree| return worktree.versus_main)
            .collect();
        let feature = Divergence { ahead: 1, behind: 1 };
        assert_eq!(distances, [None, Some(feature)]);
    }

    #[test]
    fn load_keeps_the_branch_of_a_worktree_whose_folder_is_missing() {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let author = Signature::now("Test", "test@example.com").unwrap();
        let tree = repo
            .find_tree(repo.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let root = repo
            .commit(
                Some("HEAD"),
                &author,
                &author,
                "root",
                &tree,
                &[],
            )
            .unwrap();
        let folder = dir.path().join("linked");
        // The branch of the new worktree has its name
        repo.worktree("linked", &folder, None).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        let snap = load(&ProjectPath::new(dir.path()), 10).unwrap();
        let missing = &snap.worktrees[1];
        assert!(missing.prunable);
        assert_eq!(
            missing.branch,
            Some(branch_name("linked"))
        );
        assert_eq!(missing.head, Some(root));
        assert!(missing.changes.is_empty());
        let held = snap.items.iter().find(|item| return item.name == "linked").unwrap();
        assert_eq!(
            held.worktree,
            Some(WorktreeIndex::new(1))
        );
    }

    #[test]
    fn load_keeps_the_default_branch_of_origin_in_lane_0() {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let tree = repo
            .find_tree(repo.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let commit_at = |reference: &str, seconds: i64, parents: &[Oid]| {
            let time = git2::Time::new(seconds, 0);
            let author = Signature::new("Test", "test@example.com", &time).unwrap();
            let parents: Vec<_> = parents
                .iter()
                .map(|&parent| return repo.find_commit(parent).unwrap())
                .collect();
            let parents: Vec<_> = parents.iter().collect();
            return repo
                .commit(
                    Some(reference),
                    &author,
                    &author,
                    "test",
                    &tree,
                    &parents,
                )
                .unwrap();
        };
        let root = commit_at("refs/heads/trunk", 100, &[]);
        let trunk = commit_at("refs/heads/trunk", 200, &[root]);
        // The branch is newer than the main branch: without the main lane, it takes lane 0
        let feature = commit_at("refs/heads/feature", 300, &[root]);
        repo.reference(
            "refs/remotes/origin/trunk",
            trunk,
            false,
            "test",
        )
        .unwrap();
        repo.reference_symbolic(
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/trunk",
            false,
            "test",
        )
        .unwrap();
        let snap = load(&ProjectPath::new(dir.path()), 10).unwrap();
        let lane = |oid: Oid| {
            return snap
                .graph_row(oid)
                .and_then(|row| return snap.graph.rows.get(row.get()))
                .map(|row| return row.lane.get());
        };
        assert_eq!(
            [trunk, root, feature].map(lane),
            [Some(0), Some(0), Some(1)]
        );
    }

    #[test]
    fn load_puts_the_uncommitted_changes_before_the_commits() {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let author = Signature::now("Test", "test@example.com").unwrap();
        let tree = repo
            .find_tree(repo.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let head = repo
            .commit(
                Some("HEAD"),
                &author,
                &author,
                "test",
                &tree,
                &[],
            )
            .unwrap();
        let linked = dir.path().join(".git/linked");
        repo.worktree("linked", &linked, None).unwrap();
        let clean = load(&ProjectPath::new(dir.path()), 10).unwrap();
        assert_eq!(
            (
                clean.uncommitted.len(),
                clean.graph_row(head)
            ),
            (0, Some(RowIndex::new(0)))
        );
        // The files of a linked worktree are not the ones of the main worktree
        fs::write(linked.join("new"), "new").unwrap();
        let changed = load(&ProjectPath::new(dir.path()), 10).unwrap();
        assert_eq!(
            changed.uncommitted,
            [Uncommitted {
                line_end: RowIndex::new(1),
                worktree: WorktreeIndex::new(1)
            }]
        );
        assert_eq!(
            changed.graph_row(head),
            Some(RowIndex::new(1))
        );
        assert_eq!(changed.graph.rows.len(), 2);
    }

    #[test]
    fn main_tip_takes_the_default_branch_of_origin_then_main_then_master() {
        let branches = [
            branch("refs/heads/master", 1),
            branch("refs/remotes/origin/main", 2),
            branch("refs/heads/develop", 3),
            branch("refs/remotes/origin/develop", 4),
        ];
        let origin_head = Some("refs/remotes/origin/develop");
        assert_eq!(
            main_tip(&branches, origin_head),
            Some(oid(3)),
            "local first"
        );
        assert_eq!(
            main_tip(&branches, None),
            Some(oid(2)),
            "main before master"
        );
        assert_eq!(
            main_tip(&branches[..1], None),
            Some(oid(1))
        );
        assert_eq!(main_tip(&branches[2..], None), None);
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
    fn owners_give_the_shared_commits_to_the_branch_that_stops_lower() {
        // feat-b has 2 commits more than feat-a, and feat-a has 1 commit on main
        let commits = [
            commit(1, &[2]),
            commit(2, &[3]),
            commit(3, &[4]),
            commit(4, &[5]),
            commit(5, &[]),
        ];
        let index: HashMap<Oid, CommitIndex> = commits
            .iter()
            .enumerate()
            .map(|(row, row_commit)| return (row_commit.oid, CommitIndex::new(row)))
            .collect();
        let tip = |name: &str, id: u8| {
            return Item {
                divergence: None,
                is_rewritten: false,
                key: ItemKey::Ref(branch_name(name).full()),
                kind: ItemKind::LocalBranch,
                name: name.to_owned(),
                tip: oid(id),
                worktree: None,
            };
        };
        let items = [
            tip("feat-b", 1),
            tip("feat-a", 3),
            tip("main", 4),
        ];
        let main = HashSet::from([oid(4), oid(5)]);
        let found = owners(&commits, &index, &items, &main);
        let [first, second] = [0, 1].map(|item| return Some(ItemIndex::new(item)));
        assert_eq!(
            found,
            [first, first, second, None, None]
        );
        // The order of the items does not change the result
        let reversed = [
            tip("feat-a", 3),
            tip("feat-b", 1),
            tip("main", 4),
        ];
        let reversed_owners = owners(&commits, &index, &reversed, &main);
        assert_eq!(
            reversed_owners,
            [second, second, first, None, None]
        );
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
        let index: HashMap<Oid, CommitIndex> = commits
            .iter()
            .enumerate()
            .map(|(row, commit)| return (commit.oid, CommitIndex::new(row)))
            .collect();
        let masks = reach_masks(
            &commits,
            &index,
            &[Some(oid(3)), Some(oid(4)), None],
        );
        assert_eq!(masks, [0b10, 0b01, 0b11, 0b11]);
    }

    #[test]
    fn ref_kind_keeps_only_the_branches_and_the_tags() {
        for (full, kind) in [
            (
                "refs/heads/main",
                Some(RefKind::LocalBranch),
            ),
            ("refs/remotes/origin/HEAD", None),
            (
                "refs/remotes/origin/main",
                Some(RefKind::RemoteBranch),
            ),
            ("refs/stash", None),
            ("refs/tags/v1", Some(RefKind::Tag)),
        ] {
            assert_eq!(
                ref_kind(&ref_name(full)),
                kind,
                "{full}"
            );
        }
    }

    fn worktree(
        name: &str,
        branch: Option<&str>,
        head: Option<u8>,
    ) -> WorktreeInfo {
        return WorktreeInfo {
            name: WorktreeName::new(name.to_owned()),
            path: WorktreePath::new(format!("/wt/{name}")),
            branch: branch.map(branch_name),
            changes: WorktreeStatus::default(),
            head: head.map(oid),
            locked: false,
            prunable: false,
            progress: None,
            versus_main: None,
        };
    }
}
