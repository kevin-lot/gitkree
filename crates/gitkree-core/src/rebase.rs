//! Rebases a local branch onto a different branch. The new commits are made in memory: a conflict
//! changes nothing.

use std::collections::BTreeSet;
use std::path::{
    Path,
    PathBuf,
};

use git2::{
    Commit,
    ErrorCode,
    Index,
    Oid,
    Repository,
    Signature,
    Sort,
    Transaction,
};
use gitkree_exit::OrError as _;

use crate::changes::{
    self,
    FilesError,
};
use crate::checkout::{
    self,
    SwitchError,
};
use crate::git::{
    self,
    OpenError,
};
use crate::names::{
    BranchName,
    RefName,
};
use crate::settings;
use crate::squash::{
    self,
    Skipped,
};

/// Why a rebase is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("cannot write the files: {0}")]
    Checkout(#[source] SwitchError),
    #[error("{commit} has a conflict in: {}", .files.join(", "))]
    Conflict { commit: String, files: Vec<String> },
    #[error(transparent)]
    Files(#[from] FilesError),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    /// The operation of git that is not finished in the worktree of the branch.
    #[error("a {0} is in progress: finish it first")]
    InProgress(&'static str),
    #[error("the branch has merge commits: rebase it with git")]
    Merges,
    #[error("a branch moved after the confirmation: start again")]
    Moved,
    #[error(transparent)]
    Open(#[from] OpenError),
    /// libgit2 does not sign: the new commits would lose their signature.
    #[error("commit.gpgsign is on, and gitkree does not sign: rebase the branch with git")]
    Signed,
    #[error("the worktree {} has changes that are not committed", .0.display())]
    Uncommitted(PathBuf),
    #[error("the two branches have no common commit")]
    Unrelated,
    /// libgit2 does not know this: the rebase would write wrong files.
    #[error("the repository uses {0}: rebase the branch with git")]
    Unsupported(&'static str),
    #[error("the branch already has all the commits of the other one")]
    UpToDate,
}

/// What a rebase does. The user confirms it, then [`apply`] refuses to do something different.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub branch: BranchName,
    /// The full name of the branch that gets the commits.
    pub onto: RefName,
    pub onto_tip: Oid,
    /// The number of the commits of the branch that a remote branch has.
    pub pushed: usize,
    /// The first commits of the branch, when `onto` already has their changes: the rebase leaves them out.
    pub skipped: Vec<Skipped>,
    /// The last commit of the branch before the rebase.
    pub tip: Oid,
    /// The summaries of the commits to write again, the oldest first. Empty when the branch only moves forward.
    pub written: Vec<String>,
}

/// What a rebase did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rebased {
    /// The number of the new commits.
    pub commits: usize,
    /// The last commit of the branch after the rebase.
    pub new_tip: Oid,
}

/// Does the rebase that the user confirmed. A commit whose changes are already there is dropped.
///
/// # Errors
/// When a commit has a conflict, or when a branch moved after the plan. Nothing changes then.
/// An error of the disk can stop the write of the files halfway.
pub fn apply(project: &Path, confirmed: &Plan) -> Result<Rebased, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let current = make_plan(&repo, &confirmed.branch, &confirmed.onto).or_error()?;
    if current != *confirmed {
        return Err(Refusal::Moved);
    }
    let rebased = replay(&repo, confirmed).or_error()?;
    let message = format!("rebase: onto {} ({})", confirmed.onto, confirmed.onto_tip);
    let tips = [confirmed.tip, rebased.new_tip];
    finish(&repo, &confirmed.branch, tips, &message).or_error()?;
    return Ok(rebased);
}

/// Refuses a branch whose commits gitkree cannot write again: it does not sign, and the worktree must
/// have no change. `onto` is a commit whose files the worktree gets.
pub(crate) fn check_branch(
    repo: &Repository,
    branch: &BranchName,
    onto: Oid,
) -> Result<(), Refusal> {
    if signs(repo) {
        return Err(Refusal::Signed);
    }
    if settings::is_in_progress(repo, branch) {
        return Err(Refusal::InProgress("rebase or a bisect"));
    }
    match checkout::worktree_of(repo, branch) {
        None => return Ok(()),
        Some(folder) => return check_worktree(&folder, onto),
    }
}

/// Refuses the files of a commit that has a conflict.
pub(crate) fn check_index(index: &Index, commit: &Commit<'_>) -> Result<(), Refusal> {
    if !index.has_conflicts() {
        return Ok(());
    }
    return Err(Refusal::Conflict {
        commit: title(commit),
        files: conflicts(index).map_err(Refusal::Git).or_error()?,
    });
}

/// Refuses a worktree whose state does not permit a write of its files.
pub(crate) fn check_state(folder: &Path, onto: Oid) -> Result<(), Refusal> {
    let repo = git::open(folder).or_error()?;
    match checkout::operation(repo.state()) {
        None => {}
        Some(name) => return Err(Refusal::InProgress(name)),
    }
    if checkout::is_sparse(&repo) {
        return Err(Refusal::Unsupported("a sparse checkout"));
    }
    let commit = repo.find_commit(onto).map_err(Refusal::Git).or_error()?;
    if checkout::uses_filter(&repo, &commit) {
        return Err(Refusal::Unsupported("a filter of files, such as Git LFS"));
    }
    return Ok(());
}

/// Refuses a worktree that the rebase cannot write without a loss.
pub(crate) fn check_worktree(folder: &Path, onto: Oid) -> Result<(), Refusal> {
    check_state(folder, onto).or_error()?;
    if !changes::uncommitted_files(folder).or_error()?.is_empty() {
        return Err(Refusal::Uncommitted(folder.to_path_buf()));
    }
    return Ok(());
}

/// Puts the new files in the worktree of the branch, when it has one, then moves the branch from
/// `old_tip` to `new_tip`. `message` goes in the reflog.
pub(crate) fn finish(
    repo: &Repository,
    branch: &BranchName,
    [old_tip, new_tip]: [Oid; 2],
    message: &str,
) -> Result<(), Refusal> {
    let folder = match checkout::worktree_of(repo, branch) {
        None => {
            let lock = lock_branch(repo, branch, old_tip).or_error()?;
            return move_branch(lock, branch, new_tip, message).map_err(Refusal::Git);
        }
        Some(folder) => folder,
    };
    let linked = git::open(&folder).or_error()?;
    let commit = linked
        .find_commit(new_tip)
        .map_err(Refusal::Git)
        .or_error()?;
    // Before the files: a branch that cannot move must not leave the new files behind
    let lock = lock_branch(&linked, branch, old_tip).or_error()?;
    checkout::checkout(&linked, &commit)
        .map_err(Refusal::Checkout)
        .or_error()?;
    return move_branch(lock, branch, new_tip, message).map_err(Refusal::Git);
}

/// Locks a ref: git cannot move it until the transaction ends.
pub(crate) fn lock_ref<'repo>(
    repo: &'repo Repository,
    full: &RefName,
) -> Result<Transaction<'repo>, git2::Error> {
    let mut lock = repo.transaction().or_error()?;
    lock.lock_ref(full.as_str()).or_error()?;
    return Ok(lock);
}

/// The commits that the branch has and that `onto` does not have, the oldest first. `is_local` leaves
/// out the ones that a remote branch has.
pub(crate) fn own_commits(
    repo: &Repository,
    tip: Oid,
    onto: Oid,
    is_local: bool,
) -> Result<Vec<Oid>, git2::Error> {
    let mut walk = repo.revwalk().or_error()?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::REVERSE)
        .or_error()?;
    walk.push(tip).or_error()?;
    walk.hide(onto).or_error()?;
    if is_local {
        walk.hide_glob("refs/remotes/*").or_error()?;
    }
    return walk.collect();
}

/// Writes a commit again after `parent`. It gives none when its changes are already there.
pub(crate) fn pick<'repo>(
    repo: &'repo Repository,
    commit: &Commit<'_>,
    parent: &Commit<'_>,
    committer: &Signature<'_>,
) -> Result<Option<Commit<'repo>>, Refusal> {
    let mut index = repo
        .cherrypick_commit(commit, parent, 0, None)
        .map_err(Refusal::Git)
        .or_error()?;
    check_index(&index, commit).or_error()?;
    return write(repo, commit, parent, committer, &mut index).map_err(Refusal::Git);
}

/// Tells what the rebase of a local branch onto the full name of a branch does.
///
/// # Errors
/// When the rebase is not possible, or not safe: see [`Refusal`].
pub fn plan(project: &Path, branch: &BranchName, onto: &RefName) -> Result<Plan, Refusal> {
    let repo = git::open_main(project).or_error()?;
    return make_plan(&repo, branch, onto);
}

/// True when git signs the commits of this repository.
pub(crate) fn signs(repo: &Repository) -> bool {
    return repo
        .config()
        .and_then(|config| return config.get_bool("commit.gpgsign"))
        .unwrap_or(false);
}

/// The last commits of the two branches.
pub(crate) fn tips(
    repo: &Repository,
    branch: &BranchName,
    onto: &RefName,
) -> Result<[Oid; 2], git2::Error> {
    let local = repo.find_reference(branch.full().as_str()).or_error()?;
    let other = repo.find_reference(onto.as_str()).or_error()?;
    return Ok([
        local.peel_to_commit().or_error()?.id(),
        other.peel_to_commit().or_error()?.id(),
    ]);
}

/// The files in conflict of an index.
fn conflicts(index: &Index) -> Result<Vec<String>, git2::Error> {
    let mut files = BTreeSet::new();
    for conflict in index.conflicts().or_error()? {
        let sides = conflict.or_error()?;
        let entry = sides.our.or(sides.their).or(sides.ancestor);
        files.extend(entry.map(|side| return String::from_utf8_lossy(&side.path).into_owned()));
    }
    return Ok(files.into_iter().collect());
}

fn has_merge(repo: &Repository, commits: &[Oid]) -> Result<bool, git2::Error> {
    for oid in commits {
        if repo.find_commit(*oid).or_error()?.parent_count() > 1 {
            return Ok(true);
        }
    }
    return Ok(false);
}

/// Locks the branch: git cannot move it until the end. It must still have the commit `tip`.
fn lock_branch<'repo>(
    repo: &'repo Repository,
    branch: &BranchName,
    tip: Oid,
) -> Result<Transaction<'repo>, Refusal> {
    let full = branch.full();
    let lock = lock_ref(repo, &full).map_err(Refusal::Git).or_error()?;
    let current = repo
        .refname_to_id(full.as_str())
        .map_err(Refusal::Git)
        .or_error()?;
    if current != tip {
        return Err(Refusal::Moved);
    }
    return Ok(lock);
}

fn make_plan(repo: &Repository, branch: &BranchName, onto: &RefName) -> Result<Plan, Refusal> {
    if settings::is_in_progress(repo, branch) {
        return Err(Refusal::InProgress("rebase or a bisect"));
    }
    let [tip, onto_tip] = tips(repo, branch, onto).map_err(Refusal::Git).or_error()?;
    match repo.merge_base(tip, onto_tip) {
        Err(error) if error.code() == ErrorCode::NotFound => return Err(Refusal::Unrelated),
        Err(error) => return Err(Refusal::Git(error)),
        Ok(base) if base == onto_tip => return Err(Refusal::UpToDate),
        Ok(_) => {}
    }
    match checkout::worktree_of(repo, branch) {
        None => {}
        Some(folder) => check_worktree(&folder, onto_tip).or_error()?,
    }
    let commits = own_commits(repo, tip, onto_tip, false)
        .map_err(Refusal::Git)
        .or_error()?;
    let skipped = squash::skipped(repo, &commits, onto_tip);
    let left = commits.get(skipped.len()..).unwrap_or_default();
    let written = summaries(repo, left).map_err(Refusal::Git).or_error()?;
    // A branch that only moves forward gets no new commit to sign
    if !written.is_empty() && signs(repo) {
        return Err(Refusal::Signed);
    }
    if has_merge(repo, left).map_err(Refusal::Git).or_error()? {
        return Err(Refusal::Merges);
    }
    let local = own_commits(repo, tip, onto_tip, true)
        .map_err(Refusal::Git)
        .or_error()?;
    return Ok(Plan {
        branch: branch.clone(),
        onto: onto.clone(),
        onto_tip,
        pushed: commits.len().saturating_sub(local.len()),
        skipped,
        tip,
        written,
    });
}

/// Moves the branch that `lock` holds, and writes the reflog.
fn move_branch(
    mut lock: Transaction<'_>,
    branch: &BranchName,
    new_tip: Oid,
    message: &str,
) -> Result<(), git2::Error> {
    lock.set_target(branch.full().as_str(), new_tip, None, message)
        .or_error()?;
    return lock.commit();
}

/// Writes the commits of the plan again, without the skipped ones.
fn replay(repo: &Repository, plan: &Plan) -> Result<Rebased, Refusal> {
    let own = own_commits(repo, plan.tip, plan.onto_tip, false)
        .map_err(Refusal::Git)
        .or_error()?;
    let commits = own.get(plan.skipped.len()..).unwrap_or_default();
    // No commit to write: git needs no user name to move a branch forward
    if commits.is_empty() {
        return Ok(Rebased {
            commits: 0,
            new_tip: plan.onto_tip,
        });
    }
    let committer = repo.signature().map_err(Refusal::Git).or_error()?;
    let mut last = repo
        .find_commit(plan.onto_tip)
        .map_err(Refusal::Git)
        .or_error()?;
    let mut count = 0_usize;
    for oid in commits {
        let commit = repo.find_commit(*oid).map_err(Refusal::Git).or_error()?;
        match pick(repo, &commit, &last, &committer).or_error()? {
            None => {}
            Some(new) => {
                last = new;
                count = count.saturating_add(1);
            }
        }
    }
    return Ok(Rebased {
        commits: count,
        new_tip: last.id(),
    });
}

fn summaries(repo: &Repository, commits: &[Oid]) -> Result<Vec<String>, git2::Error> {
    return commits
        .iter()
        .map(|oid| {
            let commit = repo.find_commit(*oid).or_error()?;
            return Ok(squash::summary(&commit));
        })
        .collect();
}

/// The short id and the summary of a commit.
fn title(commit: &Commit<'_>) -> String {
    return format!(
        "{} \"{}\"",
        git::short_id(commit.id()),
        squash::summary(commit)
    );
}

/// Writes the new commit: it keeps the author and the message. A commit that was empty stays.
fn write<'repo>(
    repo: &'repo Repository,
    commit: &Commit<'_>,
    parent: &Commit<'_>,
    committer: &Signature<'_>,
    index: &mut Index,
) -> Result<Option<Commit<'repo>>, git2::Error> {
    let tree = repo
        .find_tree(index.write_tree_to(repo).or_error()?)
        .or_error()?;
    let was_empty = commit.parent(0).or_error()?.tree_id() == commit.tree_id();
    if tree.id() == parent.tree_id() && !was_empty {
        return Ok(None);
    }
    let oid = repo
        .commit(
            None,
            &commit.author(),
            committer,
            commit.message_raw().or_error()?,
            &tree,
            &[parent],
        )
        .or_error()?;
    return repo.find_commit(oid).map(Some);
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::build::CheckoutBuilder;
    use git2::{
        BranchType,
        Time,
    };
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::{
        TestFile,
        TestRepository,
        branch_name,
        ref_name,
        text_file,
    };

    const FEATURE: &str = "refs/heads/feature";
    const MAIN: &str = "refs/heads/main";

    #[test]
    fn a_branch_without_a_commit_of_its_own_moves_forward() {
        let TestRepository { dir, repo } = repository();
        let old = commit(
            &repo,
            MAIN,
            "two",
            &[text_file("a", "1"), text_file("b", "2")],
            &[tip(&repo, MAIN)],
        );
        repo.branch("late", &repo.find_commit(old).unwrap(), false)
            .unwrap();
        let new = commit(&repo, MAIN, "three", &[text_file("a", "3")], &[old]);
        // No signature and no user name: there is no new commit
        let mut config = repo.config().unwrap();
        config.set_bool("commit.gpgsign", true).unwrap();
        config.set_str("user.name", "").unwrap();
        assert_eq!(rebase(&dir, "late", MAIN).unwrap(), 0);
        assert_eq!(tip(&repo, "refs/heads/late"), new);
    }

    #[test]
    fn a_commit_that_is_already_there_is_dropped_and_an_empty_one_stays() {
        let TestRepository { dir, repo } = repository();
        let root = tip(&repo, MAIN);
        let same = commit(&repo, FEATURE, "same", &[text_file("a", "2")], &[root]);
        commit(&repo, FEATURE, "empty", &[text_file("a", "2")], &[same]);
        commit(
            &repo,
            MAIN,
            "main",
            &[text_file("a", "2"), text_file("b", "b")],
            &[root],
        );
        assert_eq!(rebase(&dir, "feature", MAIN).unwrap(), 1);
        assert_eq!(messages(&repo, FEATURE), ["empty", "main", "root"]);
    }

    #[test]
    fn a_conflict_changes_nothing() {
        let TestRepository { dir, repo } = diverged();
        let root = repo
            .find_commit(tip(&repo, MAIN))
            .unwrap()
            .parent_id(0)
            .unwrap();
        commit(
            &repo,
            "refs/heads/other",
            "other",
            &[text_file("a", "other")],
            &[root],
        );
        let next = tip(&repo, "refs/heads/other");
        commit(
            &repo,
            "refs/heads/rival",
            "rival",
            &[text_file("a", "rival")],
            &[root],
        );
        repo.set_head("refs/heads/other").unwrap();
        repo.checkout_head(Some(CheckoutBuilder::new().force()))
            .unwrap();
        let error = rebase(&dir, "other", "refs/heads/rival").unwrap_err();
        assert!(
            matches!(&error, Refusal::Conflict { commit: title, files } if title.ends_with("\"other\"") && files == &["a"]),
            "{error}"
        );
        assert_eq!(tip(&repo, "refs/heads/other"), next);
        assert_eq!(fs::read_to_string(dir.path().join("a")).unwrap(), "other");
        assert!(changes::uncommitted_files(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn a_locked_branch_keeps_its_files() {
        let TestRepository { dir, repo } = diverged();
        repo.set_head(FEATURE).unwrap();
        repo.checkout_head(Some(CheckoutBuilder::new().force()))
            .unwrap();
        let old = tip(&repo, FEATURE);
        fs::write(repo.path().join("refs/heads/feature.lock"), "").unwrap();
        let error = rebase(&dir, "feature", MAIN).unwrap_err();
        assert!(matches!(error, Refusal::Git(_)), "{error}");
        assert_eq!(tip(&repo, FEATURE), old);
        assert!(!dir.path().join("m").exists(), "a file of main");
        assert!(changes::uncommitted_files(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn a_missing_old_file_does_not_prevent_the_rebase() {
        let TestRepository { dir, repo } = repository();
        let root = tip(&repo, MAIN);
        commit(
            &repo,
            FEATURE,
            "own",
            &[text_file("a", "ten\n"), text_file("b", "b")],
            &[root],
        );
        // Only this commit has the file with "old"
        let old = commit(
            &repo,
            MAIN,
            "old",
            &[text_file("a", "old\n"), text_file("b", "c")],
            &[root],
        );
        commit(&repo, MAIN, "new", &[text_file("m", "main")], &[old]);
        let tree = repo.find_commit(old).unwrap().tree_id().to_string();
        let (folder, file) = tree.split_at(2);
        fs::remove_file(dir.path().join(".git/objects").join(folder).join(file)).unwrap();
        drop(repo);
        let found = plan(dir.path(), &branch_name("feature"), &ref_name(MAIN)).unwrap();
        assert_eq!((found.skipped.len(), found.written.len()), (0, 1));
    }

    #[test]
    fn a_plan_counts_the_commits_that_a_remote_branch_has() {
        let TestRepository { dir, repo } = diverged();
        let found = plan(dir.path(), &branch_name("feature"), &ref_name(MAIN)).unwrap();
        assert_eq!((found.written.len(), found.pushed), (2, 0));
        let first = repo.find_commit(found.tip).unwrap().parent_id(0).unwrap();
        repo.reference("refs/remotes/origin/feat/x", first, false, "test")
            .unwrap();
        let pushed = plan(dir.path(), &branch_name("feature"), &ref_name(MAIN)).unwrap();
        assert_eq!((pushed.written.len(), pushed.pushed), (2, 1));
    }

    #[test]
    fn a_plan_that_is_old_is_refused() {
        let TestRepository { dir, repo } = diverged();
        let old = plan(dir.path(), &branch_name("feature"), &ref_name(MAIN)).unwrap();
        let files = [text_file("a", "1"), text_file("f", "3")];
        let next = commit(&repo, FEATURE, "next", &files, &[old.tip]);
        let error = apply(dir.path(), &old).unwrap_err();
        assert!(matches!(error, Refusal::Moved), "{error}");
        assert_eq!(tip(&repo, FEATURE), next);
    }

    #[test]
    fn a_rebase_keeps_the_authors_and_updates_the_worktree() {
        let TestRepository { dir, repo } = diverged();
        repo.set_head(FEATURE).unwrap();
        repo.checkout_head(Some(CheckoutBuilder::new().force()))
            .unwrap();
        let before = repo.find_commit(tip(&repo, FEATURE)).unwrap();
        assert_eq!(rebase(&dir, "feature", MAIN).unwrap(), 2);
        assert_eq!(messages(&repo, FEATURE), ["f2", "f1", "main", "root"]);
        let after = repo.find_commit(tip(&repo, FEATURE)).unwrap();
        assert_eq!(after.author().when(), before.author().when());
        assert_eq!(after.author().name().unwrap(), "Ann");
        assert_eq!(after.committer().name().unwrap(), "Test");
        let text = |name: &str| return fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!([text("f"), text("m")], ["2", "main"]);
        assert!(changes::uncommitted_files(dir.path()).unwrap().is_empty());
        let log = repo.reflog(FEATURE).unwrap();
        assert_eq!(log.get(0).unwrap().id_old(), before.id(), "to undo it");
    }

    #[test]
    fn a_rebase_updates_the_worktree_of_a_bare_repository() {
        let TestRepository { dir, repo } = diverged();
        repo.set_head(FEATURE).unwrap();
        repo.config().unwrap().set_bool("core.bare", true).unwrap();
        let bare = Repository::open(repo.path()).unwrap();
        let folder = dir.path().join(".git/linked");
        // The same HEAD as the bare repository: git permits it, libgit2 does not create it
        let worktree = bare.worktree("linked", &folder, None).unwrap();
        let linked = Repository::open_from_worktree(&worktree).unwrap();
        fs::write(linked.path().join("HEAD"), format!("ref: {FEATURE}\n")).unwrap();
        linked
            .checkout_head(Some(CheckoutBuilder::new().force()))
            .unwrap();
        assert_eq!(rebase(&dir, "feature", MAIN).unwrap(), 2);
        assert_eq!(fs::read_to_string(folder.join("m")).unwrap(), "main");
        assert!(changes::uncommitted_files(&folder).unwrap().is_empty());
    }

    #[test]
    fn a_rebase_updates_the_worktree_that_has_the_branch() {
        let TestRepository { dir, repo } = diverged();
        let folder = dir.path().join(".git/linked");
        let reference = repo.find_reference(FEATURE).unwrap();
        let mut options = git2::WorktreeAddOptions::new();
        repo.worktree("linked", &folder, Some(options.reference(Some(&reference))))
            .unwrap();
        fs::write(folder.join("new"), "mine").unwrap();
        let error = rebase(&dir, "feature", MAIN).unwrap_err();
        assert!(matches!(error, Refusal::Uncommitted(_)), "{error}");
        fs::remove_file(folder.join("new")).unwrap();
        assert_eq!(rebase(&dir, "feature", MAIN).unwrap(), 2);
        assert_eq!(fs::read_to_string(folder.join("m")).unwrap(), "main");
        assert!(changes::uncommitted_files(&folder).unwrap().is_empty());
        assert!(!dir.path().join("f").exists(), "the main worktree stays");
        assert!(changes::uncommitted_files(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn a_squash_merge_of_the_first_commits_is_skipped() {
        let TestRepository { dir, repo } = squashed();
        let login = tip(&repo, FEATURE);
        let cart = "refs/heads/cart";
        let files = [
            text_file("a", "TEN\n"),
            text_file("c", "cart"),
            text_file("m", "main"),
        ];
        commit(&repo, cart, "cart", &files, &[login]);
        let found = plan(dir.path(), &branch_name("cart"), &ref_name(MAIN)).unwrap();
        let skipped: Vec<&str> = found
            .skipped
            .iter()
            .map(|commit| return commit.summary.as_str())
            .collect();
        assert_eq!(skipped, ["login", "fix"]);
        assert_eq!(found.written, ["cart"]);
        assert_eq!(apply(dir.path(), &found).unwrap().commits, 1);
        assert_eq!(messages(&repo, cart), ["cart", "after", "squash", "root"]);
    }

    #[test]
    fn a_squash_merge_of_the_whole_branch_moves_it_forward() {
        let TestRepository { dir, repo } = squashed();
        // No signature: there is no new commit
        let mut config = repo.config().unwrap();
        config.set_bool("commit.gpgsign", true).unwrap();
        let found = plan(dir.path(), &branch_name("feature"), &ref_name(MAIN)).unwrap();
        assert_eq!((found.skipped.len(), found.written.len()), (2, 0));
        let squash = repo.find_commit(tip(&repo, MAIN)).unwrap().parent_id(0);
        assert_eq!(found.skipped[0].into, squash.unwrap());
        assert_eq!(rebase(&dir, "feature", MAIN).unwrap(), 0);
        assert_eq!(tip(&repo, FEATURE), tip(&repo, MAIN));
    }

    #[test]
    fn an_impossible_rebase_is_refused() {
        let TestRepository { dir, repo } = diverged();
        let refused = |branch: &str, onto: &str| {
            return plan(dir.path(), &branch_name(branch), &ref_name(onto)).unwrap_err();
        };
        let [main, feature] = [MAIN, FEATURE].map(|name| return tip(&repo, name));
        let root = repo.find_commit(main).unwrap().parent_id(0).unwrap();
        repo.branch("root", &repo.find_commit(root).unwrap(), false)
            .unwrap();
        let error = refused("feature", "refs/heads/root");
        assert!(matches!(error, Refusal::UpToDate), "{error}");
        commit(
            &repo,
            "refs/heads/alone",
            "alone",
            &[text_file("z", "z")],
            &[],
        );
        let unrelated = refused("feature", "refs/heads/alone");
        assert!(matches!(unrelated, Refusal::Unrelated), "{unrelated}");
        commit(
            &repo,
            "refs/heads/merge",
            "merge",
            &[text_file("a", "1")],
            &[feature, root],
        );
        let merge = refused("merge", MAIN);
        assert!(matches!(merge, Refusal::Merges), "{merge}");
        repo.config()
            .unwrap()
            .set_bool("commit.gpgsign", true)
            .unwrap();
        let signed = refused("feature", MAIN);
        assert!(matches!(signed, Refusal::Signed), "{signed}");
    }

    #[test]
    fn an_operation_in_progress_is_refused() {
        let TestRepository { dir, repo } = diverged();
        fs::write(
            repo.path().join("MERGE_HEAD"),
            format!("{}\n", tip(&repo, FEATURE)),
        )
        .unwrap();
        let error = plan(dir.path(), &branch_name("main"), &ref_name(FEATURE)).unwrap_err();
        assert!(matches!(error, Refusal::InProgress("merge")), "{error}");
        plan(dir.path(), &branch_name("feature"), &ref_name(MAIN)).unwrap();
    }

    fn commit(
        repo: &Repository,
        reference: &str,
        message: &str,
        files: &[TestFile<'_>],
        parents: &[Oid],
    ) -> Oid {
        let mut builder = repo.treebuilder(None).unwrap();
        for TestFile { name, text } in files {
            let blob = repo.blob(text.as_bytes()).unwrap();
            builder.insert(name, blob, 0o100_644_i32).unwrap();
        }
        let tree = repo.find_tree(builder.write().unwrap()).unwrap();
        let author = Signature::new("Ann", "ann@example.invalid", &Time::new(1000, 60)).unwrap();
        let commits: Vec<Commit<'_>> = parents
            .iter()
            .map(|parent| return repo.find_commit(*parent).unwrap())
            .collect();
        let links: Vec<&Commit<'_>> = commits.iter().collect();
        let oid = repo
            .commit(Some(reference), &author, &author, message, &tree, &links)
            .unwrap();
        repo.checkout_head(Some(CheckoutBuilder::new().force()))
            .unwrap();
        return oid;
    }

    /// `main` has one commit after the root, and `feature` has two.
    fn diverged() -> TestRepository {
        let TestRepository { dir, repo } = repository();
        let root = tip(&repo, MAIN);
        let first = commit(
            &repo,
            FEATURE,
            "f1",
            &[text_file("a", "1"), text_file("f", "1")],
            &[root],
        );
        commit(
            &repo,
            FEATURE,
            "f2",
            &[text_file("a", "1"), text_file("f", "2")],
            &[first],
        );
        commit(
            &repo,
            MAIN,
            "main",
            &[text_file("a", "1"), text_file("m", "main")],
            &[root],
        );
        return TestRepository { dir, repo };
    }

    /// The messages of a branch, the last commit first.
    fn messages(repo: &Repository, reference: &str) -> Vec<String> {
        let mut walk = repo.revwalk().unwrap();
        walk.set_sorting(Sort::TOPOLOGICAL).unwrap();
        walk.push_ref(reference).unwrap();
        return walk
            .map(|oid| {
                let found = repo.find_commit(oid.unwrap()).unwrap();
                return found.message().unwrap().to_owned();
            })
            .collect();
    }

    fn rebase(dir: &TempDir, branch: &str, onto: &str) -> Result<usize, Refusal> {
        let confirmed = plan(dir.path(), &branch_name(branch), &ref_name(onto)).or_error()?;
        return apply(dir.path(), &confirmed).map(|done| return done.commits);
    }

    /// A repository with a commit, on `main`.
    fn repository() -> TestRepository {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        repo.set_head(MAIN).unwrap();
        let mut config = repo.config().unwrap();
        for (key, value) in [
            ("commit.gpgsign", "false"),
            ("user.email", "test@example.invalid"),
            ("user.name", "Test"),
        ] {
            config.set_str(key, value).unwrap();
        }
        commit(&repo, MAIN, "root", &[text_file("a", "1")], &[]);
        assert!(
            repo.find_branch("main", BranchType::Local)
                .is_ok_and(|main| return main.is_head())
        );
        return TestRepository { dir, repo };
    }

    /// `feature` has two commits, and `main` has them as one commit, then changes the same file.
    fn squashed() -> TestRepository {
        let TestRepository { dir, repo } = repository();
        let root = tip(&repo, MAIN);
        let first = commit(&repo, FEATURE, "login", &[text_file("a", "ten\n")], &[root]);
        commit(&repo, FEATURE, "fix", &[text_file("a", "TEN\n")], &[first]);
        let squash = commit(&repo, MAIN, "squash", &[text_file("a", "TEN\n")], &[root]);
        commit(
            &repo,
            MAIN,
            "after",
            &[text_file("a", "TEN\n"), text_file("m", "main")],
            &[squash],
        );
        return TestRepository { dir, repo };
    }

    fn tip(repo: &Repository, reference: &str) -> Oid {
        return repo.refname_to_id(reference).unwrap();
    }
}
