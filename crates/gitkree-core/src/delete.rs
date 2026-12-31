//! Deletes a local branch, as `git branch -D`, after a confirmation: the plan tells the commits that no
//! other place has.

use git2::BranchType;
use git2::Oid;
use git2::Repository;
use gitkree_exit::OrError as _;

use crate::checkout;
use crate::git;
use crate::git::OpenError;
use crate::names::BranchName;
use crate::paths::ProjectPath;
use crate::paths::WorktreePath;
use crate::rebase;
use crate::settings;
use crate::squash;
use crate::squash::Skipped;

/// Why a branch stays.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("it is the HEAD of the repository")]
    Head,
    #[error("a rebase or a bisect of the branch is in progress")]
    InProgress,
    #[error("the worktree {0} has the branch")]
    InWorktree(WorktreePath),
    #[error("the branch moved after the confirmation: start again")]
    Moved,
    #[error(transparent)]
    Open(#[from] OpenError),
}

/// The commits of a branch that no other place has, zero or more: the user confirms their loss.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmerged {
    /// The number of the commits that the main worktree and the upstream do not have, without the skipped ones.
    pub count: usize,
    /// True when the main worktree has the changes of all the commits, the skipped ones included.
    pub is_in_main: bool,
    /// The name of the HEAD of the main worktree: its branch, or "HEAD".
    pub main: String,
    /// The commits whose changes the main worktree already has, such as after a squash merge.
    pub skipped: Vec<Skipped>,
    /// The last commit of the branch: a confirmation is for this commit only.
    pub tip: Oid,
}

/// Deletes a local branch, and gives its last commit. The user saw `confirmed` as this commit.
///
/// # Errors
/// When a worktree has the branch, or when the branch moved. Nothing changes then.
pub fn branch(
    project: &ProjectPath,
    branch: &BranchName,
    confirmed: Oid,
) -> Result<Oid, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let tip = deletable(&repo, branch).or_error()?;
    if tip != confirmed {
        return Err(Refusal::Moved);
    }
    let mut local = repo
        .find_branch(branch.as_str(), BranchType::Local)
        .map_err(Refusal::Git)
        .or_error()?;
    // libgit2 also removes the settings of the branch, such as its upstream
    local.delete().map_err(Refusal::Git).or_error()?;
    return Ok(tip);
}

/// Tells what the deletion of a local branch loses.
///
/// # Errors
/// When the deletion is not possible: see [`branch`].
pub fn plan(
    project: &ProjectPath,
    branch: &BranchName,
) -> Result<Unmerged, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let tip = deletable(&repo, branch).or_error()?;
    return unmerged(&repo, branch, tip).map_err(Refusal::Git);
}

/// The last commit of a local branch that git can delete.
fn deletable(
    repo: &Repository,
    branch: &BranchName,
) -> Result<Oid, Refusal> {
    match checkout::worktree_of(repo, branch) {
        None => {}
        Some(folder) => return Err(Refusal::InWorktree(folder)),
    }
    let full = branch.full();
    let is_head = repo.find_reference("HEAD").is_ok_and(|head| {
        return head.symbolic_target().ok().flatten() == Some(full.as_str());
    });
    if is_head {
        return Err(Refusal::Head);
    }
    if settings::is_in_progress(repo, branch) {
        return Err(Refusal::InProgress);
    }
    return repo.refname_to_id(full.as_str()).map_err(Refusal::Git);
}

/// The commits of the branch that the HEAD of the main worktree and the upstream do not have.
fn unmerged(
    repo: &Repository,
    branch: &BranchName,
    tip: Oid,
) -> Result<Unmerged, git2::Error> {
    let head = repo.head().or_error()?;
    let main = head.shorthand().unwrap_or("HEAD").to_owned();
    let head_tip = head.peel_to_commit().or_error()?.id();
    let own = rebase::own_commits(repo, tip, head_tip, false).or_error()?;
    let skipped = squash::skipped(repo, &own, head_tip);
    let mut walk = repo.revwalk().or_error()?;
    walk.push(tip).or_error()?;
    walk.hide(head_tip).or_error()?;
    let upstream = repo
        .find_branch(branch.as_str(), BranchType::Local)
        .and_then(|local| return local.upstream())
        .ok()
        .and_then(|upstream| return upstream.get().target());
    match upstream {
        None => {}
        Some(oid) => walk.hide(oid).or_error()?,
    }
    let mut count = 0_usize;
    for oid in walk {
        let oid = oid.or_error()?;
        if !skipped.iter().any(|commit| return commit.oid == oid) {
            count = count.saturating_add(1);
        }
    }
    return Ok(Unmerged {
        count,
        is_in_main: skipped.len() == own.len(),
        main,
        skipped,
        tip,
    });
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::Commit;
    use git2::Signature;
    use git2::Time;
    use git2::WorktreeAddOptions;
    use git2::build::CheckoutBuilder;
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::TestFile;
    use crate::fixture::TestRepository;
    use crate::fixture::branch_name;
    use crate::fixture::text_file;

    const FEATURE: &str = "refs/heads/feature";
    const MAIN: &str = "refs/heads/main";
    #[test]
    fn a_branch_in_main_loses_nothing() {
        let TestRepository { dir, repo } = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        repo.reference(FEATURE, root, false, "test").unwrap();
        repo.config()
            .unwrap()
            .set_str("branch.feature.remote", "origin")
            .unwrap();
        assert_eq!(
            plan(
                &ProjectPath::new(dir.path()),
                &branch_name("feature")
            )
            .unwrap()
            .count,
            0
        );
        assert_eq!(
            branch(
                &ProjectPath::new(dir.path()),
                &branch_name("feature"),
                root
            )
            .unwrap(),
            root
        );
        assert!(repo.find_reference(FEATURE).is_err());
        let config = repo.config().unwrap().snapshot().unwrap();
        assert!(
            config.get_str("branch.feature.remote").is_err(),
            "its settings go too"
        );
    }

    #[test]
    fn a_branch_of_a_worktree_or_the_head_stays() {
        let TestRepository { dir, repo } = repository();
        let head = plan(
            &ProjectPath::new(dir.path()),
            &branch_name("main"),
        )
        .unwrap_err();
        assert!(
            matches!(head, Refusal::InWorktree(_)),
            "{head}"
        );
        let root = repo.refname_to_id(MAIN).unwrap();
        repo.reference(FEATURE, root, false, "test").unwrap();
        let reference = repo.find_reference(FEATURE).unwrap();
        let mut options = WorktreeAddOptions::new();
        let folder = dir.path().join("linked");
        repo.worktree(
            "linked",
            &folder,
            Some(options.reference(Some(&reference))),
        )
        .unwrap();
        let linked = branch(
            &ProjectPath::new(dir.path()),
            &branch_name("feature"),
            root,
        )
        .unwrap_err();
        assert!(
            matches!(linked, Refusal::InWorktree(_)),
            "{linked}"
        );
        repo.find_reference(FEATURE).unwrap();
    }

    #[test]
    fn a_branch_with_a_squash_merge_loses_nothing() {
        let TestRepository { dir, repo } = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        let first = commit(
            &repo,
            FEATURE,
            "login",
            &[text_file("a", "2")],
            &[root],
        );
        let fix = commit(
            &repo,
            FEATURE,
            "fix",
            &[text_file("a", "3")],
            &[first],
        );
        let squash = commit(
            &repo,
            MAIN,
            "squash",
            &[text_file("a", "3")],
            &[root],
        );
        let found = plan(
            &ProjectPath::new(dir.path()),
            &branch_name("feature"),
        )
        .unwrap();
        assert_eq!(
            (found.count, found.skipped.len()),
            (0, 2)
        );
        assert_eq!(found.skipped[1].into, squash);
        assert!(found.is_in_main);
        let new = commit(
            &repo,
            FEATURE,
            "new",
            &[text_file("a", "4")],
            &[fix],
        );
        let more = plan(
            &ProjectPath::new(dir.path()),
            &branch_name("feature"),
        )
        .unwrap();
        assert_eq!(
            (more.count, more.skipped.len()),
            (1, 2),
            "a later commit"
        );
        // Its upstream has the later commit, and main does not
        repo.remote("origin", "https://example.invalid/shop").unwrap();
        repo.reference(
            "refs/remotes/origin/feature",
            new,
            false,
            "test",
        )
        .unwrap();
        repo.find_branch("feature", BranchType::Local)
            .unwrap()
            .set_upstream(Some("origin/feature"))
            .unwrap();
        let pushed = plan(
            &ProjectPath::new(dir.path()),
            &branch_name("feature"),
        )
        .unwrap();
        assert_eq!(
            (pushed.count, pushed.skipped.len()),
            (0, 2)
        );
        assert!(!pushed.is_in_main);
    }

    #[test]
    fn a_branch_with_commits_of_its_own_tells_what_it_loses() {
        let TestRepository { dir, repo } = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        let own = commit(
            &repo,
            FEATURE,
            "own",
            &[text_file("a", "2")],
            &[root],
        );
        repo.set_head(MAIN).unwrap();
        assert_eq!(
            plan(
                &ProjectPath::new(dir.path()),
                &branch_name("feature")
            )
            .unwrap(),
            Unmerged {
                count: 1,
                is_in_main: false,
                main: "main".to_owned(),
                skipped: Vec::new(),
                tip: own
            }
        );
        let moved = branch(
            &ProjectPath::new(dir.path()),
            &branch_name("feature"),
            root,
        )
        .unwrap_err();
        assert!(
            matches!(moved, Refusal::Moved),
            "{moved}"
        );
        assert_eq!(
            branch(
                &ProjectPath::new(dir.path()),
                &branch_name("feature"),
                own
            )
            .unwrap(),
            own
        );
        assert!(repo.find_reference(FEATURE).is_err());
    }

    #[test]
    fn a_missing_file_does_not_prevent_the_deletion() {
        let TestRepository { dir, repo } = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        let own = commit(
            &repo,
            FEATURE,
            "login",
            &[text_file("a", "2")],
            &[root],
        );
        commit(
            &repo,
            MAIN,
            "squash",
            &[text_file("a", "2")],
            &[root],
        );
        let tree = repo.find_commit(own).unwrap().tree_id().to_string();
        let (folder, file) = tree.split_at(2);
        fs::remove_file(dir.path().join(".git/objects").join(folder).join(file)).unwrap();
        drop(repo);
        let found = plan(
            &ProjectPath::new(dir.path()),
            &branch_name("feature"),
        )
        .unwrap();
        assert_eq!(
            (found.count, found.skipped.len()),
            (1, 0)
        );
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
        let author = Signature::new(
            "Ann",
            "ann@example.invalid",
            &Time::new(1000, 60),
        )
        .unwrap();
        let commits: Vec<Commit<'_>> = parents
            .iter()
            .map(|parent| return repo.find_commit(*parent).unwrap())
            .collect();
        let links: Vec<&Commit<'_>> = commits.iter().collect();
        let oid = repo
            .commit(
                Some(reference),
                &author,
                &author,
                message,
                &tree,
                &links,
            )
            .unwrap();
        repo.checkout_head(Some(CheckoutBuilder::new().force())).unwrap();
        return oid;
    }

    fn repository() -> TestRepository {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        repo.set_head(MAIN).unwrap();
        commit(
            &repo,
            MAIN,
            "root",
            &[text_file("a", "1")],
            &[],
        );
        return TestRepository { dir, repo };
    }
}
