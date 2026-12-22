//! Applies one commit on a local branch, as `git cherry-pick`. The new commit is made in memory, as a
//! rebase: the branch and its files change only when it applies. A conflict changes nothing.

use std::path::Path;

use git2::Oid;
use gitkree_exit::OrError as _;

use crate::checkout;
use crate::git::{
    self,
    OpenError,
};
use crate::rebase::{
    self,
    Refusal as RebaseRefusal,
};
use crate::settings;

const LOCAL_PREFIX: &str = "refs/heads/";

/// What a cherry-pick did: the old commit of the branch and its new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picked {
    pub new_tip: Oid,
    pub old_tip: Oid,
}

/// Why a cherry-pick is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("the branch has the changes of this commit already")]
    AlreadyThere,
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    /// The parent to compare to is a choice of the user.
    #[error("the commit is a merge: cherry-pick it with git")]
    Merge,
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error(transparent)]
    Rebase(#[from] RebaseRefusal),
    #[error("the commit has no parent: cherry-pick it with git")]
    Root,
}

/// Applies the commit `commit` on the local branch `branch`, a short name. The new commit keeps the
/// author and the message.
///
/// # Errors
/// When the branch has the changes already, when the commit has a conflict or is a merge, when the
/// worktree of the branch has changes that are not committed, or when git refuses. Nothing changes
/// then. An error of the disk can stop the write of the files halfway.
pub fn apply(project: &Path, commit: Oid, branch: &str) -> Result<Picked, Refusal> {
    let repo = git::open_main(project).or_error()?;
    if rebase::signs(&repo) {
        return Err(Refusal::Rebase(RebaseRefusal::Signed));
    }
    if settings::is_in_progress(&repo, branch) {
        return Err(Refusal::Rebase(RebaseRefusal::InProgress(
            "rebase or a bisect",
        )));
    }
    let old_tip = repo
        .refname_to_id(&format!("{LOCAL_PREFIX}{branch}"))
        .map_err(Refusal::Git)
        .or_error()?;
    let picked = repo.find_commit(commit).map_err(Refusal::Git).or_error()?;
    let is_in = old_tip == commit
        || repo
            .graph_descendant_of(old_tip, commit)
            .map_err(Refusal::Git)
            .or_error()?;
    if is_in {
        return Err(Refusal::AlreadyThere);
    }
    match picked.parent_count() {
        0 => return Err(Refusal::Root),
        1 => {}
        _ => return Err(Refusal::Merge),
    }
    match checkout::worktree_of(&repo, branch) {
        None => {}
        Some(folder) => rebase::check_worktree(&folder, commit).or_error()?,
    }
    let parent = repo.find_commit(old_tip).map_err(Refusal::Git).or_error()?;
    let committer = repo.signature().map_err(Refusal::Git).or_error()?;
    let new_tip = rebase::pick(&repo, &picked, &parent, &committer)
        .or_error()?
        .ok_or(Refusal::AlreadyThere)
        .or_error()?
        .id();
    let message = format!("cherry-pick: {}", git::short_id(commit));
    rebase::finish(&repo, branch, [old_tip, new_tip], &message).or_error()?;
    return Ok(Picked { new_tip, old_tip });
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::build::CheckoutBuilder;
    use git2::{
        Commit,
        Repository,
        Signature,
        Time,
    };
    use tempfile::TempDir;

    use super::*;

    const FEATURE: &str = "refs/heads/feature";
    const MAIN: &str = "refs/heads/main";

    #[test]
    fn a_commit_of_main_goes_on_the_branch_and_its_files_follow() {
        let (dir, repo) = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        let fix = commit(&repo, MAIN, "fix", &[("a", "1"), ("b", "2")], &[root]);
        repo.reference(FEATURE, root, false, "test").unwrap();
        repo.set_head(FEATURE).unwrap();
        let own = commit(&repo, FEATURE, "own", &[("a", "1"), ("c", "3")], &[root]);
        let picked = apply(dir.path(), fix, "feature").unwrap();
        assert_eq!(picked.old_tip, own);
        assert_eq!(repo.refname_to_id(FEATURE).unwrap(), picked.new_tip);
        let new = repo.find_commit(picked.new_tip).unwrap();
        assert_eq!(new.parent_id(0).unwrap(), own);
        assert_eq!(new.summary().unwrap(), Some("fix"));
        assert_eq!(new.author().name().unwrap(), "Ann");
        assert_eq!(fs::read_to_string(dir.path().join("b")).unwrap(), "2");
        assert_eq!(fs::read_to_string(dir.path().join("c")).unwrap(), "3");
    }

    #[test]
    fn an_unsafe_cherry_pick_is_refused() {
        let (dir, repo) = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        let fix = commit(&repo, MAIN, "fix", &[("a", "fixed")], &[root]);
        let in_main = apply(dir.path(), fix, "main").unwrap_err();
        assert!(matches!(in_main, Refusal::AlreadyThere), "{in_main}");
        let first = apply(dir.path(), root, "main").unwrap_err();
        assert!(matches!(first, Refusal::AlreadyThere), "{first}");
        repo.reference(FEATURE, root, false, "test").unwrap();
        repo.set_head(FEATURE).unwrap();
        let other = commit(&repo, FEATURE, "other", &[("a", "other")], &[root]);
        let conflict = apply(dir.path(), fix, "feature").unwrap_err();
        assert!(
            matches!(
                &conflict,
                Refusal::Rebase(RebaseRefusal::Conflict { commit, files })
                    if commit.ends_with("\"fix\"") && files == &["a"]
            ),
            "{conflict}"
        );
        fs::write(dir.path().join("new"), "mine").unwrap();
        let changed = apply(dir.path(), fix, "feature").unwrap_err();
        assert!(
            matches!(changed, Refusal::Rebase(RebaseRefusal::Uncommitted(_))),
            "{changed}"
        );
        assert_eq!(
            repo.refname_to_id(FEATURE).unwrap(),
            other,
            "nothing changes"
        );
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
        let mut config = repo.config().unwrap();
        for (key, value) in [
            ("commit.gpgsign", "false"),
            ("user.email", "test@example.invalid"),
            ("user.name", "Test"),
        ] {
            config.set_str(key, value).unwrap();
        }
        commit(&repo, MAIN, "root", &[("a", "1")], &[]);
        return (dir, repo);
    }
}
