//! Deletes a local branch, as `git branch -d`: at once when its commits are in the main worktree or
//! in its upstream, and only after a confirmation when they are not, as `git branch -D`.

use std::path::{
    Path,
    PathBuf,
};

use git2::{
    BranchType,
    Oid,
    Repository,
};
use gitkree_exit::OrError as _;

use crate::checkout;
use crate::git::{
    self,
    OpenError,
};
use crate::settings;

const LOCAL_PREFIX: &str = "refs/heads/";

/// Why a branch stays.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("it is the HEAD of the repository")]
    Head,
    #[error("a rebase or a bisect of the branch is in progress")]
    InProgress,
    #[error("the worktree {} has the branch", .0.display())]
    InWorktree(PathBuf),
    #[error("the branch moved after the confirmation: start again")]
    Moved,
    #[error("{} commits are not in {} or in the upstream", .0.count, .0.main)]
    NotMerged(Unmerged),
    #[error(transparent)]
    Open(#[from] OpenError),
}

/// The commits of a branch that no other place has: the user confirms their loss.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmerged {
    /// The number of the commits that the main worktree and the upstream do not have.
    pub count: usize,
    /// The name of the HEAD of the main worktree: its branch, or "HEAD".
    pub main: String,
    /// The last commit of the branch: a confirmation is for this commit only.
    pub tip: Oid,
}

/// Deletes the local branch `branch`, a short name, and gives its last commit. With `confirmed`, the
/// branch can have commits that no other place has, when its last commit is still `confirmed`.
///
/// # Errors
/// When a worktree has the branch, when it is the HEAD, when a rebase of it is in progress, when it
/// has commits of its own and no confirmation, or when git refuses. Nothing changes then.
pub fn branch(project: &Path, branch: &str, confirmed: Option<Oid>) -> Result<Oid, Refusal> {
    let repo = git::open_main(project).or_error()?;
    match checkout::worktree_of(&repo, branch) {
        None => {}
        Some(folder) => return Err(Refusal::InWorktree(folder)),
    }
    let full = format!("{LOCAL_PREFIX}{branch}");
    let is_head = repo.find_reference("HEAD").is_ok_and(|head| {
        return head.symbolic_target().ok().flatten() == Some(full.as_str());
    });
    if is_head {
        return Err(Refusal::Head);
    }
    if settings::is_in_progress(&repo, branch) {
        return Err(Refusal::InProgress);
    }
    let mut local = repo
        .find_branch(branch, BranchType::Local)
        .map_err(Refusal::Git)
        .or_error()?;
    let tip = repo.refname_to_id(&full).map_err(Refusal::Git).or_error()?;
    match confirmed {
        None => {
            let unmerged = unmerged(&repo, branch, tip)
                .map_err(Refusal::Git)
                .or_error()?;
            if unmerged.count > 0 {
                return Err(Refusal::NotMerged(unmerged));
            }
        }
        Some(seen) if seen != tip => return Err(Refusal::Moved),
        Some(_) => {}
    }
    // libgit2 also removes the settings of the branch, such as its upstream
    local.delete().map_err(Refusal::Git).or_error()?;
    return Ok(tip);
}

/// The commits of the branch that the HEAD of the main worktree and the upstream do not have.
fn unmerged(repo: &Repository, branch: &str, tip: Oid) -> Result<Unmerged, git2::Error> {
    let head = repo.head().or_error()?;
    let main = head.shorthand().unwrap_or("HEAD").to_owned();
    let mut walk = repo.revwalk().or_error()?;
    walk.push(tip).or_error()?;
    walk.hide(head.peel_to_commit().or_error()?.id())
        .or_error()?;
    let upstream = repo
        .find_branch(branch, BranchType::Local)
        .and_then(|local| return local.upstream())
        .ok()
        .and_then(|upstream| return upstream.get().target());
    match upstream {
        None => {}
        Some(oid) => walk.hide(oid).or_error()?,
    }
    return Ok(Unmerged {
        count: walk.count(),
        main,
        tip,
    });
}

#[cfg(test)]
mod tests {
    use git2::build::CheckoutBuilder;
    use git2::{
        Commit,
        Signature,
        Time,
        WorktreeAddOptions,
    };
    use tempfile::TempDir;

    use super::*;

    const FEATURE: &str = "refs/heads/feature";
    const MAIN: &str = "refs/heads/main";
    #[test]
    fn a_branch_in_main_is_deleted_at_once() {
        let (dir, repo) = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        repo.reference(FEATURE, root, false, "test").unwrap();
        repo.config()
            .unwrap()
            .set_str("branch.feature.remote", "origin")
            .unwrap();
        assert_eq!(branch(dir.path(), "feature", None).unwrap(), root);
        assert!(repo.find_reference(FEATURE).is_err());
        let config = repo.config().unwrap().snapshot().unwrap();
        assert!(
            config.get_str("branch.feature.remote").is_err(),
            "its settings go too"
        );
    }

    #[test]
    fn a_branch_of_a_worktree_or_the_head_stays() {
        let (dir, repo) = repository();
        let head = branch(dir.path(), "main", None).unwrap_err();
        assert!(matches!(head, Refusal::InWorktree(_)), "{head}");
        let root = repo.refname_to_id(MAIN).unwrap();
        repo.reference(FEATURE, root, false, "test").unwrap();
        let reference = repo.find_reference(FEATURE).unwrap();
        let mut options = WorktreeAddOptions::new();
        let folder = dir.path().join("linked");
        repo.worktree("linked", &folder, Some(options.reference(Some(&reference))))
            .unwrap();
        let linked = branch(dir.path(), "feature", None).unwrap_err();
        assert!(matches!(linked, Refusal::InWorktree(_)), "{linked}");
        repo.find_reference(FEATURE).unwrap();
    }

    #[test]
    fn a_branch_with_commits_of_its_own_needs_a_confirmation() {
        let (dir, repo) = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        let own = commit(&repo, FEATURE, "own", &[("a", "2")], &[root]);
        repo.set_head(MAIN).unwrap();
        let refused = branch(dir.path(), "feature", None).unwrap_err();
        assert!(
            matches!(&refused, Refusal::NotMerged(unmerged) if *unmerged == Unmerged { count: 1, main: "main".to_owned(), tip: own }),
            "{refused}"
        );
        let moved = branch(dir.path(), "feature", Some(root)).unwrap_err();
        assert!(matches!(moved, Refusal::Moved), "{moved}");
        assert_eq!(branch(dir.path(), "feature", Some(own)).unwrap(), own);
        assert!(repo.find_reference(FEATURE).is_err());
    }

    fn commit(
        repo: &Repository,
        reference: &str,
        message: &str,
        files: &[(&str, &str)],
        parents: &[Oid],
    ) -> Oid {
        let mut builder = repo.treebuilder(None).unwrap();
        for (name, text) in files {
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

    fn repository() -> (TempDir, Repository) {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        repo.set_head(MAIN).unwrap();
        commit(&repo, MAIN, "root", &[("a", "1")], &[]);
        return (dir, repo);
    }
}
