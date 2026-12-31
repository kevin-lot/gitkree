//! Pulls a local branch: a fetch of the remote of its upstream, then the branch moves forward to its upstream. A branch with
//! commits of its own needs a rebase, which the user confirms: see [`rebase`].

use git2::Oid;
use git2::Repository;
use gitkree_exit::OrError as _;

use crate::branch_move;
use crate::branch_move::BranchMove;
use crate::checkout;
use crate::fetch;
use crate::git;
use crate::git::OpenError;
use crate::names::BranchName;
use crate::names::RefName;
use crate::paths::ProjectPath;
use crate::rebase;
use crate::rebase::Plan;
use crate::settings;
use crate::settings::UpstreamRemote;

/// Why a pull is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("{0}")]
    Fetch(#[from] fetch::Refusal),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error(transparent)]
    Move(#[from] branch_move::Refusal),
    #[error("the branch has no upstream, or the server does not have it any more")]
    NoUpstream,
    #[error(transparent)]
    Open(#[from] OpenError),
    /// The history of the upstream changed during the fetch: only a rebase can bring its commits.
    #[error("the branch has commits that its upstream does not have: pull again to rebase it")]
    OwnCommits,
    #[error("{0}")]
    Rebase(#[from] rebase::Refusal),
}

/// What a pull did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pulled {
    /// The number of the commits that the branch got. 0 when it had them all.
    pub commits: usize,
    /// The last commit of the branch before the pull.
    pub old: Oid,
}

/// Fetches the remote of the upstream of a local branch. It blocks until the end of the fetch.
///
/// # Errors
/// When the branch has no upstream, or when the fetch fails.
pub fn fetch(
    project: &ProjectPath,
    branch: &BranchName,
) -> Result<(), Refusal> {
    let repo = git::open_main(project).or_error()?;
    match settings::upstream_remote(&repo, branch) {
        None => return Err(Refusal::NoUpstream),
        Some(UpstreamRemote::Local) => return Ok(()),
        Some(UpstreamRemote::Remote(remote)) => {
            fetch::remote(project, &remote).or_error()?;
            return Ok(());
        }
        Some(UpstreamRemote::Unknown(text)) => return Err(fetch::Refusal::Unknown(text).into()),
    }
}

/// Moves a local branch forward to its upstream. The changes that are not committed stay.
///
/// # Errors
/// When the branch has commits of its own, or when a change would be lost. Nothing changes then.
pub fn forward(
    project: &ProjectPath,
    branch: &BranchName,
) -> Result<Pulled, Refusal> {
    let repo = git::open_main(project).or_error()?;
    if settings::is_in_progress(&repo, branch) {
        return Err(rebase::Refusal::InProgress("rebase or a bisect").into());
    }
    let upstream = upstream(&repo, branch).or_error()?;
    let [old, new] = rebase::tips(&repo, branch, &upstream)
        .map_err(Refusal::Git)
        .or_error()?;
    let (ahead, behind) = repo.graph_ahead_behind(old, new).map_err(Refusal::Git).or_error()?;
    if behind == 0 {
        return Ok(Pulled { commits: 0, old });
    }
    if ahead > 0 {
        return Err(Refusal::OwnCommits);
    }
    match checkout::worktree_of(&repo, branch) {
        None => {}
        Some(folder) => rebase::check_state(&folder, new).or_error()?,
    }
    let message = format!("pull: fast-forward to {upstream}");
    let branch_move = BranchMove {
        branch,
        message: &message,
        new,
        old,
    };
    branch_move.with_files(&repo).or_error()?;
    return Ok(Pulled { commits: behind, old });
}

/// Fetches as [`fetch`], then tells what the rebase of the branch onto its upstream does.
///
/// # Errors
/// When the fetch or the rebase is not possible.
pub fn plan(
    project: &ProjectPath,
    branch: &BranchName,
    onto: &RefName,
) -> Result<Plan, Refusal> {
    fetch(project, branch).or_error()?;
    return rebase::plan(project, branch, onto).map_err(Refusal::Rebase);
}

/// The full name of the upstream of a local branch.
fn upstream(
    repo: &Repository,
    branch: &BranchName,
) -> Result<RefName, Refusal> {
    let name = repo
        .branch_upstream_name(branch.full().as_str())
        .map_err(|_none| return Refusal::NoUpstream)
        .or_error()?;
    let full = name
        .as_str()
        .ok()
        .and_then(|text| return RefName::new(text).ok())
        .ok_or(Refusal::NoUpstream)
        .or_error()?;
    // The fetch deletes a branch that the server does not have any more
    repo.find_reference(full.as_str())
        .map_err(|_gone| return Refusal::NoUpstream)
        .or_error()?;
    return Ok(full);
}

#[cfg(test)]
mod tests {
    use crate::paths::RepoFilePath;
    use std::fs;
    use std::path::Path;

    use git2::BranchType;
    use git2::Commit;
    use git2::Signature;
    use git2::Time;
    use git2::build::CheckoutBuilder;
    use tempfile::TempDir;

    use super::*;
    use crate::checkout::SwitchError;
    use crate::fixture::TestFile;
    use crate::fixture::TestRemote;
    use crate::fixture::branch_name;
    use crate::fixture::ref_name;
    use crate::fixture::remote_name;
    use crate::fixture::text_file;

    const MAIN: &str = "refs/heads/main";
    const ORIGIN: &str = "origin";
    const REMOTE: &str = "refs/remotes/origin/main";

    #[test]
    fn a_branch_without_a_worktree_moves_forward() {
        let TestRemote { clone, dir, server } = repositories();
        let root = tip(&server, MAIN);
        let mut late = clone
            .branch(
                "late",
                &clone.find_commit(root).unwrap(),
                false,
            )
            .unwrap();
        late.set_upstream(Some("origin/main")).unwrap();
        let new = commit(
            &server,
            "two",
            &[text_file("a", "2")],
            &[root],
        );
        let pulled = pull(&dir, "late").unwrap();
        assert_eq!(pulled, Pulled { commits: 1, old: root });
        assert_eq!(tip(&clone, "refs/heads/late"), new);
        assert_eq!(
            tip(&clone, MAIN),
            root,
            "the other branch stays"
        );
    }

    #[test]
    fn a_change_that_is_not_committed_stays_or_stops_the_pull() {
        let TestRemote { clone, dir, server } = repositories();
        let root = tip(&server, MAIN);
        let folder = dir.path().join("clone");
        fs::write(folder.join("b"), "mine").unwrap();
        let mut index = clone.index().unwrap();
        index.add_path(Path::new("b")).unwrap();
        index.write().unwrap();
        let second = commit(
            &server,
            "two",
            &[text_file("a", "2"), text_file("b", "1")],
            &[root],
        );
        assert_eq!(pull(&dir, "main").unwrap().commits, 1);
        let read = |name: &str| return fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!(
            (read("a"), read("b")),
            ("2".to_owned(), "mine".to_owned())
        );
        let staged = clone.status_file(Path::new("b")).unwrap();
        assert!(staged.is_index_modified(), "{staged:?}");
        commit(
            &server,
            "three",
            &[text_file("a", "3"), text_file("b", "2")],
            &[second],
        );
        let refused = pull(&dir, "main").unwrap_err();
        assert!(
            matches!(&refused, Refusal::Move(branch_move::Refusal::Checkout(SwitchError::Conflicts(files))) if files == &[RepoFilePath::new("b")]),
            "{refused}"
        );
        assert_eq!(tip(&clone, MAIN), second);
        assert_eq!(
            (read("a"), read("b")),
            ("2".to_owned(), "mine".to_owned())
        );
    }

    #[test]
    fn a_missing_upstream_or_an_unknown_remote_is_refused() {
        let TestRemote { clone, dir, server } = repositories();
        let root = tip(&server, MAIN);
        clone
            .branch(
                "alone",
                &clone.find_commit(root).unwrap(),
                false,
            )
            .unwrap();
        let alone = pull(&dir, "alone").unwrap_err();
        assert!(
            matches!(alone, Refusal::NoUpstream),
            "{alone}"
        );
        clone.set_head_detached(root).unwrap();
        server.set_head("refs/heads/none").unwrap();
        server.find_reference(MAIN).unwrap().delete().unwrap();
        let gone = pull(&dir, "main").unwrap_err();
        assert!(
            matches!(gone, Refusal::NoUpstream),
            "{gone}"
        );
        let mut config = clone.config().unwrap();
        config.set_str("branch.main.remote", "fork").unwrap();
        let other = pull(&dir, "main").unwrap_err();
        assert!(
            matches!(&other, Refusal::Fetch(fetch::Refusal::Unknown(name)) if name == "fork"),
            "{other}"
        );
    }

    #[test]
    fn a_pull_moves_the_branch_and_its_files() {
        let TestRemote { clone, dir, server } = repositories();
        let root = tip(&server, MAIN);
        let second = commit(
            &server,
            "two",
            &[text_file("a", "2"), text_file("b", "1")],
            &[root],
        );
        let third = commit(
            &server,
            "three",
            &[text_file("a", "3"), text_file("b", "1")],
            &[second],
        );
        let pulled = pull(&dir, "main").unwrap();
        assert_eq!((pulled.commits, pulled.old), (2, root));
        assert_eq!(tip(&clone, MAIN), third);
        let text = fs::read_to_string(dir.path().join("clone/a")).unwrap();
        assert_eq!(text, "3");
        assert!(
            clone.statuses(None).unwrap().is_empty(),
            "a clean worktree"
        );
        assert_eq!(
            pull(&dir, "main").unwrap().commits,
            0,
            "nothing new"
        );
    }

    #[test]
    fn a_pull_uses_the_remote_of_the_upstream() {
        let TestRemote { clone, dir, server } = repositories();
        let root = tip(&server, MAIN);
        clone.remote_rename(ORIGIN, "fork").unwrap();
        // The pull does not need it
        clone.remote(ORIGIN, "/no/such/repository").unwrap();
        let new = commit(
            &server,
            "two",
            &[text_file("a", "2")],
            &[root],
        );
        assert_eq!(pull(&dir, "main").unwrap().commits, 1);
        assert_eq!(tip(&clone, MAIN), new);
        assert_eq!(
            tip(&clone, "refs/remotes/fork/main"),
            new
        );
    }

    #[test]
    fn a_rebase_is_planned_for_commits_of_its_own() {
        let TestRemote { clone, dir, server } = repositories();
        let root = tip(&server, MAIN);
        let own = commit(
            &clone,
            "own",
            &[
                text_file("a", "1"),
                text_file("b", "1"),
                text_file("c", "1"),
            ],
            &[root],
        );
        commit(
            &server,
            "two",
            &[text_file("a", "2"), text_file("b", "1")],
            &[root],
        );
        let refused = pull(&dir, "main").unwrap_err();
        assert!(
            matches!(refused, Refusal::OwnCommits),
            "{refused}"
        );
        assert_eq!(tip(&clone, MAIN), own);
        let third = commit(
            &server,
            "three",
            &[text_file("a", "3"), text_file("b", "1")],
            &[tip(&server, MAIN)],
        );
        let found = plan(
            &ProjectPath::new(dir.path().join("clone")),
            &branch_name("main"),
            &ref_name(REMOTE),
        )
        .unwrap();
        assert_eq!(
            (found.written.len(), found.onto_tip),
            (1, third),
            "after a fetch"
        );
    }

    #[test]
    fn a_staged_change_that_the_folder_does_not_have_stops_the_pull() {
        let TestRemote { clone, dir, server } = repositories();
        let root = tip(&server, MAIN);
        let folder = dir.path().join("clone");
        let mut index = clone.index().unwrap();
        fs::write(folder.join("b"), "mine").unwrap();
        index.add_path(Path::new("b")).unwrap();
        index.write().unwrap();
        // The folder has the committed text again: only the index has the change
        fs::write(folder.join("b"), "1").unwrap();
        commit(
            &server,
            "two",
            &[text_file("a", "1"), text_file("b", "2")],
            &[root],
        );
        let staged = index.get_path(Path::new("b"), 0).unwrap().id;
        let refused = pull(&dir, "main").unwrap_err();
        assert!(
            matches!(&refused, Refusal::Move(branch_move::Refusal::Checkout(SwitchError::Conflicts(files))) if files == &[RepoFilePath::new("b")]),
            "{refused}"
        );
        assert_eq!(tip(&clone, MAIN), root);
        index.read(true).unwrap();
        assert_eq!(
            index.get_path(Path::new("b"), 0).unwrap().id,
            staged
        );
    }

    /// A commit on the branch `main`, with the files of a worktree when there is one.
    fn commit(
        repo: &Repository,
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
                Some(MAIN),
                &author,
                &author,
                message,
                &tree,
                &links,
            )
            .unwrap();
        if !repo.is_bare() {
            repo.checkout_head(Some(CheckoutBuilder::new().force())).unwrap();
        }
        return oid;
    }

    /// The two steps of a pull, as the worker does them.
    fn pull(
        dir: &TempDir,
        branch: &str,
    ) -> Result<Pulled, Refusal> {
        let project = dir.path().join("clone");
        fetch(
            &ProjectPath::new(&project),
            &branch_name(branch),
        )
        .or_error()?;
        return forward(
            &ProjectPath::new(&project),
            &branch_name(branch),
        );
    }

    /// A bare server with one commit, and a clone whose `main` follows `origin/main`.
    fn repositories() -> TestRemote {
        let dir = TempDir::new().unwrap();
        let folder = dir.path().join("server");
        let server = Repository::init_bare(&folder).unwrap();
        server.set_head(MAIN).unwrap();
        let root = commit(
            &server,
            "one",
            &[text_file("a", "1"), text_file("b", "1")],
            &[],
        );
        let clone = Repository::init(dir.path().join("clone")).unwrap();
        clone.set_head(MAIN).unwrap();
        clone.remote(ORIGIN, folder.to_str().unwrap()).unwrap();
        let mut config = clone.config().unwrap();
        config.set_bool("commit.gpgsign", false).unwrap();
        fetch::remote(
            &ProjectPath::new(dir.path().join("clone")),
            &remote_name(ORIGIN),
        )
        .unwrap();
        clone.reference(MAIN, root, false, "clone").unwrap();
        clone.checkout_head(Some(CheckoutBuilder::new().force())).unwrap();
        clone
            .find_branch("main", BranchType::Local)
            .unwrap()
            .set_upstream(Some("origin/main"))
            .unwrap();
        return TestRemote { clone, dir, server };
    }

    fn tip(
        repo: &Repository,
        full: &str,
    ) -> Oid {
        return repo.refname_to_id(full).unwrap();
    }
}
