//! Applies commits on a local branch, as `git cherry-pick`. The new commits are made in memory, as a
//! rebase: the branch and its files change only when they all apply. A conflict changes nothing.

use git2::Commit;
use git2::Oid;
use git2::Repository;
use gitkree_exit::OrError as _;

use crate::branch_move;
use crate::branch_move::BranchMove;
use crate::git;
use crate::git::OpenError;
use crate::names::BranchName;
use crate::paths::ProjectPath;
use crate::rebase;
use crate::rebase::Refusal as RebaseRefusal;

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
    Move(#[from] branch_move::Refusal),
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error(transparent)]
    Rebase(#[from] RebaseRefusal),
    #[error("the commit has no parent: cherry-pick it with git")]
    Root,
}

/// What a cherry-pick did: the old commit of the branch and its new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picked {
    pub new_tip: Oid,
    pub old_tip: Oid,
}

/// Applies commits on a local branch, the first one of `commits` first.
///
/// # Errors
/// When a commit has a conflict or is a merge. Nothing changes then.
/// An error of the disk can stop the write of the files halfway.
pub fn apply(
    project: &ProjectPath,
    commits: &[Oid],
    branch: &BranchName,
) -> Result<Picked, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let old_tip = repo
        .refname_to_id(branch.full().as_str())
        .map_err(Refusal::Git)
        .or_error()?;
    let picked = commits
        .iter()
        .map(|commit| return pickable(&repo, *commit, old_tip))
        .collect::<Result<Vec<Commit<'_>>, Refusal>>()
        .or_error()?;
    for commit in &picked {
        rebase::check_branch(&repo, branch, commit.id()).or_error()?;
    }
    let committer = repo.signature().map_err(Refusal::Git).or_error()?;
    let mut last = repo.find_commit(old_tip).map_err(Refusal::Git).or_error()?;
    for (position, commit) in picked.iter().enumerate() {
        last = rebase::pick(&repo, commit, &last, &committer)
            .map_err(|refusal| return rebase::stopped(refusal, position, picked.len()))
            .or_error()?
            .ok_or(Refusal::AlreadyThere)
            .or_error()?;
    }
    let new_tip = last.id();
    let names: Vec<String> = commits
        .iter()
        .map(|oid| return git::short_id(*oid).to_string())
        .collect();
    let message = format!("cherry-pick: {}", names.join(" "));
    let branch_move = BranchMove {
        branch,
        message: &message,
        new: new_tip,
        old: old_tip,
    };
    branch_move.with_files(&repo).or_error()?;
    return Ok(Picked { new_tip, old_tip });
}

/// Reads a commit that the branch does not have and that has one parent.
pub(crate) fn pickable(
    repo: &Repository,
    commit: Oid,
    tip: Oid,
) -> Result<Commit<'_>, Refusal> {
    let picked = repo.find_commit(commit).map_err(Refusal::Git).or_error()?;
    let is_in = tip == commit || repo.graph_descendant_of(tip, commit).map_err(Refusal::Git).or_error()?;
    if is_in {
        return Err(Refusal::AlreadyThere);
    }
    match picked.parent_count() {
        0 => return Err(Refusal::Root),
        1 => return Ok(picked),
        _ => return Err(Refusal::Merge),
    }
}

#[cfg(test)]
mod tests {
    use crate::paths::RepoFilePath;
    use std::fs;

    use git2::Signature;
    use git2::Time;
    use git2::build::CheckoutBuilder;
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::TestFile;
    use crate::fixture::TestRepository;
    use crate::fixture::branch_name;
    use crate::fixture::text_file;
    use crate::rebase::Stop;

    const FEATURE: &str = "refs/heads/feature";
    const MAIN: &str = "refs/heads/main";

    #[test]
    fn a_commit_of_main_goes_on_the_branch_and_its_files_follow() {
        let TestRepository { dir, repo } = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        let fix = commit(
            &repo,
            MAIN,
            "fix",
            &[text_file("a", "1"), text_file("b", "2")],
            &[root],
        );
        repo.reference(FEATURE, root, false, "test").unwrap();
        repo.set_head(FEATURE).unwrap();
        let own = commit(
            &repo,
            FEATURE,
            "own",
            &[text_file("a", "1"), text_file("c", "3")],
            &[root],
        );
        let picked = apply(
            &ProjectPath::new(dir.path()),
            &[fix],
            &branch_name("feature"),
        )
        .unwrap();
        assert_eq!(picked.old_tip, own);
        assert_eq!(
            repo.refname_to_id(FEATURE).unwrap(),
            picked.new_tip
        );
        let new = repo.find_commit(picked.new_tip).unwrap();
        assert_eq!(new.parent_id(0).unwrap(), own);
        assert_eq!(new.summary().unwrap(), Some("fix"));
        assert_eq!(new.author().name().unwrap(), "Ann");
        assert_eq!(
            fs::read_to_string(dir.path().join("b")).unwrap(),
            "2"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("c")).unwrap(),
            "3"
        );
    }

    #[test]
    fn an_unsafe_cherry_pick_is_refused() {
        let TestRepository { dir, repo } = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        let fix = commit(
            &repo,
            MAIN,
            "fix",
            &[text_file("a", "fixed")],
            &[root],
        );
        let in_main = apply(
            &ProjectPath::new(dir.path()),
            &[fix],
            &branch_name("main"),
        )
        .unwrap_err();
        assert!(
            matches!(in_main, Refusal::AlreadyThere),
            "{in_main}"
        );
        let first = apply(
            &ProjectPath::new(dir.path()),
            &[root],
            &branch_name("main"),
        )
        .unwrap_err();
        assert!(
            matches!(first, Refusal::AlreadyThere),
            "{first}"
        );
        repo.reference(FEATURE, root, false, "test").unwrap();
        repo.set_head(FEATURE).unwrap();
        let other = commit(
            &repo,
            FEATURE,
            "other",
            &[text_file("a", "other")],
            &[root],
        );
        let conflict = apply(
            &ProjectPath::new(dir.path()),
            &[fix],
            &branch_name("feature"),
        )
        .unwrap_err();
        assert!(
            matches!(
                &conflict,
                Refusal::Rebase(RebaseRefusal::Stopped(Stop { commit, files, .. }))
                    if commit.ends_with("\"fix\"") && files == &[RepoFilePath::new("a")]
            ),
            "{conflict}"
        );
        fs::write(dir.path().join("new"), "mine").unwrap();
        let changed = apply(
            &ProjectPath::new(dir.path()),
            &[fix],
            &branch_name("feature"),
        )
        .unwrap_err();
        assert!(
            matches!(
                changed,
                Refusal::Rebase(RebaseRefusal::Uncommitted(_))
            ),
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

    #[test]
    fn commits_go_on_a_free_branch_in_their_order_or_not_at_all() {
        let TestRepository { dir, repo } = repository();
        let root = repo.refname_to_id(MAIN).unwrap();
        repo.reference(FEATURE, root, false, "test").unwrap();
        let one = commit(
            &repo,
            MAIN,
            "one",
            &[text_file("a", "1"), text_file("b", "1")],
            &[root],
        );
        let two = commit(
            &repo,
            MAIN,
            "two",
            &[text_file("a", "1"), text_file("b", "2")],
            &[one],
        );
        // The second one needs the first one
        let wrong = apply(
            &ProjectPath::new(dir.path()),
            &[two, one],
            &branch_name("feature"),
        )
        .unwrap_err();
        assert!(
            matches!(
                wrong,
                Refusal::Rebase(RebaseRefusal::Stopped(_))
            ),
            "{wrong}"
        );
        assert_eq!(
            repo.refname_to_id(FEATURE).unwrap(),
            root
        );
        let picked = apply(
            &ProjectPath::new(dir.path()),
            &[one, two],
            &branch_name("feature"),
        )
        .unwrap();
        let last = repo.find_commit(picked.new_tip).unwrap();
        assert_eq!(last.summary().unwrap(), Some("two"));
        assert_eq!(
            last.parent(0).unwrap().parent_id(0).unwrap(),
            root
        );
    }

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
