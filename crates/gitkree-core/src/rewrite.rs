//! Writes the commits of a local branch again, or reverts a commit.
//! The new commits are made in memory: a conflict changes nothing.

use git2::Commit;
use git2::Oid;
use git2::Repository;
use git2::Signature;
use git2::message_prettify;
use gitkree_exit::OrError as _;

use crate::branch_move;
use crate::branch_move::BranchMove;
use crate::checkout;
use crate::git;
use crate::git::OpenError;
use crate::names::BranchName;
use crate::new_commit::NewCommit;
use crate::new_commit::WriteError;
use crate::paths::ProjectPath;
use crate::rebase;
use crate::rebase::Refusal as RebaseRefusal;

/// What the user changes in the history of a branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Gives a commit a new message.
    Message { commit: Oid, text: String },
    /// Puts a commit before its parent.
    MoveDown(Oid),
    /// Puts a commit after its child.
    MoveUp(Oid),
    /// Adds a commit that does the opposite of a commit.
    Revert { commit: Oid, text: String },
    /// Makes one commit of the commits from `oldest` to `newest`.
    Squash { newest: Oid, oldest: Oid, text: String },
}

/// Why a change is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("it is the last commit of the branch")]
    Last,
    #[error(transparent)]
    Move(#[from] branch_move::Refusal),
    #[error("the message is empty")]
    NoMessage,
    #[error("the branch does not have this commit")]
    NotInBranch,
    #[error("the branch does not have the changes of this commit any more")]
    NothingToRevert,
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error(transparent)]
    Rebase(#[from] RebaseRefusal),
    #[error("the first commit of the history stays as it is")]
    Root,
    /// The files of the branch would not be the same after the move.
    #[error("the two commits change the same lines")]
    SameLines,
    #[error(transparent)]
    Write(#[from] WriteError),
}

/// A change that the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub branch: BranchName,
    pub edit: Edit,
    /// The last commit of the branch when the user asked.
    pub tip: Oid,
}

/// The commits of a branch from one commit to the last one.
struct Line<'repo> {
    /// The parent of the first commit.
    base: Commit<'repo>,
    /// The oldest first.
    commits: Vec<Commit<'repo>>,
}

/// The new commits, before the branch moves.
struct Written {
    /// The message for the reflog.
    message: String,
    new_tip: Oid,
}

/// Does the change, and gives the new last commit of the branch.
///
/// # Errors
/// When a commit has a conflict, or when the branch moved after the order. Nothing changes then.
/// An error of the disk can stop the write of the files halfway.
pub fn apply(
    project: &ProjectPath,
    order: &Order,
) -> Result<Oid, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let tip = repo
        .refname_to_id(order.branch.full().as_str())
        .map_err(Refusal::Git)
        .or_error()?;
    if tip != order.tip {
        return Err(Refusal::Move(
            branch_move::Refusal::Moved,
        ));
    }
    rebase::check_branch(&repo, &order.branch, tip).or_error()?;
    let Written { message, new_tip } = write(&repo, order).or_error()?;
    // A revert can bring back a filter of files that the last commit does not have
    match checkout::worktree_of(&repo, &order.branch) {
        None => {}
        Some(folder) => rebase::check_state(&folder, new_tip).or_error()?,
    }
    let branch_move = BranchMove {
        branch: &order.branch,
        message: &message,
        new: new_tip,
        old: tip,
    };
    branch_move.with_files(&repo).or_error()?;
    return Ok(new_tip);
}

/// Writes a commit in memory with the files of `files`, the author of `author`, and a new message.
fn combine<'repo>(
    repo: &'repo Repository,
    [author, files, parent]: [&Commit<'_>; 3],
    committer: &Signature<'_>,
    text: &str,
) -> Result<Commit<'repo>, Refusal> {
    let new = NewCommit {
        author: &author.author(),
        committer,
        message: text,
        parent,
        tree: &files.tree().map_err(Refusal::Git).or_error()?,
    };
    return new.write(repo).map_err(Refusal::Write);
}

/// The commits from `oldest` to `tip`. Each one must have one parent.
fn line(
    repo: &Repository,
    tip: Oid,
    oldest: Oid,
) -> Result<Line<'_>, Refusal> {
    let is_in = tip == oldest || repo.graph_descendant_of(tip, oldest).map_err(Refusal::Git).or_error()?;
    if !is_in {
        return Err(Refusal::NotInBranch);
    }
    let mut commits = Vec::new();
    let mut next = repo.find_commit(tip).map_err(Refusal::Git).or_error()?;
    loop {
        match next.parent_count() {
            0 => return Err(Refusal::Root),
            1 => {}
            _ => return Err(Refusal::Rebase(RebaseRefusal::Merges)),
        }
        let parent = next.parent(0).map_err(Refusal::Git).or_error()?;
        let is_end = next.id() == oldest;
        commits.push(next);
        if is_end {
            commits.reverse();
            return Ok(Line { base: parent, commits });
        }
        next = parent;
    }
}

/// The message as git writes it: without the spaces at the ends of its lines.
fn pretty(text: &str) -> Result<String, Refusal> {
    let message = message_prettify(text, None).map_err(Refusal::Git).or_error()?;
    if message.is_empty() {
        return Err(Refusal::NoMessage);
    }
    return Ok(message);
}

/// Writes the commits again after `base`, in this order. The files must stay the same at the end.
fn replay(
    repo: &Repository,
    base: Commit<'_>,
    commits: &[&Commit<'_>],
    committer: &Signature<'_>,
) -> Result<Oid, Refusal> {
    let mut last = base.id();
    drop(base);
    for commit in commits {
        let parent = repo.find_commit(last).map_err(Refusal::Git).or_error()?;
        last = rebase::pick(repo, commit, &parent, committer)
            .or_error()?
            .ok_or(Refusal::SameLines)
            .or_error()?
            .id();
    }
    return Ok(last);
}

/// Writes the commit that does the opposite of `commit` after `tip`.
fn revert(
    repo: &Repository,
    tip: Oid,
    commit: Oid,
    text: &str,
) -> Result<Oid, Refusal> {
    let message = pretty(text).or_error()?;
    let last = repo.find_commit(tip).map_err(Refusal::Git).or_error()?;
    let reverted = repo.find_commit(commit).map_err(Refusal::Git).or_error()?;
    if reverted.parent_count() > 1 {
        return Err(Refusal::Rebase(RebaseRefusal::Merges));
    }
    let is_in = tip == commit || repo.graph_descendant_of(tip, commit).map_err(Refusal::Git).or_error()?;
    if !is_in {
        return Err(Refusal::NotInBranch);
    }
    let mut index = repo
        .revert_commit(&reverted, &last, 0, None)
        .map_err(Refusal::Git)
        .or_error()?;
    rebase::check_index(&index, &reverted).or_error()?;
    let tree_id = index.write_tree_to(repo).map_err(Refusal::Git).or_error()?;
    if tree_id == last.tree_id() {
        return Err(Refusal::NothingToRevert);
    }
    let tree = repo.find_tree(tree_id).map_err(Refusal::Git).or_error()?;
    let user = repo.signature().map_err(Refusal::Git).or_error()?;
    let new = NewCommit {
        author: &user,
        committer: &user,
        message: &message,
        parent: &last,
        tree: &tree,
    };
    return Ok(new.write(repo).or_error()?.id());
}

/// Makes one commit of the commits from `oldest` to `newest`, then writes the next ones again.
fn squash(
    repo: &Repository,
    tip: Oid,
    [oldest, newest]: [Oid; 2],
    text: &str,
) -> Result<Oid, Refusal> {
    let message = pretty(text).or_error()?;
    let Line { base, commits } = line(repo, tip, oldest).or_error()?;
    let end = commits
        .iter()
        .position(|commit| return commit.id() == newest)
        .ok_or(Refusal::NotInBranch)
        .or_error()?;
    let (first, last) = match (commits.first(), commits.get(end)) {
        (None, _) | (_, None) => return Err(Refusal::NotInBranch),
        (Some(first), Some(last)) => (first, last),
    };
    let committer = repo.signature().map_err(Refusal::Git).or_error()?;
    let combined = combine(
        repo,
        [first, last, &base],
        &committer,
        &message,
    )
    .or_error()?;
    let rest: Vec<&Commit<'_>> = commits.iter().skip(end.saturating_add(1)).collect();
    return replay(repo, combined, &rest, &committer);
}

/// Exchanges a commit and its child, then writes the next ones again.
fn swap(
    repo: &Repository,
    tip: Oid,
    older: Oid,
) -> Result<Oid, Refusal> {
    let Line { base, commits } = line(repo, tip, older).or_error()?;
    let mut replayed: Vec<&Commit<'_>> = commits.iter().collect();
    if replayed.len() < 2 {
        return Err(Refusal::Last);
    }
    replayed.swap(0, 1);
    let committer = repo.signature().map_err(Refusal::Git).or_error()?;
    let new_tip = replay(repo, base, &replayed, &committer).or_error()?;
    let [old_tree, new_tree] = trees(repo, [tip, new_tip]).map_err(Refusal::Git).or_error()?;
    if old_tree != new_tree {
        return Err(Refusal::SameLines);
    }
    return Ok(new_tip);
}

/// The trees of two commits.
fn trees(
    repo: &Repository,
    [old, new]: [Oid; 2],
) -> Result<[Oid; 2], git2::Error> {
    return Ok([
        repo.find_commit(old).or_error()?.tree_id(),
        repo.find_commit(new).or_error()?.tree_id(),
    ]);
}

/// Writes the new commits in memory.
fn write(
    repo: &Repository,
    order: &Order,
) -> Result<Written, Refusal> {
    let tip = order.tip;
    match &order.edit {
        Edit::Message { commit, text } => {
            let new_tip = squash(repo, tip, [*commit, *commit], text).or_error()?;
            return Ok(Written {
                message: format!("reword: {}", git::short_id(*commit)),
                new_tip,
            });
        }
        Edit::MoveDown(commit) => {
            let moved = repo.find_commit(*commit).map_err(Refusal::Git).or_error()?;
            let parent = moved.parent_id(0).map_err(|_none| return Refusal::Root).or_error()?;
            // A merge has more than one parent: `line` refuses it
            let new_tip = swap(repo, tip, parent).or_error()?;
            return Ok(Written {
                message: format!("move down: {}", git::short_id(*commit)),
                new_tip,
            });
        }
        Edit::MoveUp(commit) => {
            let new_tip = swap(repo, tip, *commit).or_error()?;
            return Ok(Written {
                message: format!("move up: {}", git::short_id(*commit)),
                new_tip,
            });
        }
        Edit::Revert { commit, text } => {
            let new_tip = revert(repo, tip, *commit, text).or_error()?;
            return Ok(Written {
                message: format!("revert: {}", git::short_id(*commit)),
                new_tip,
            });
        }
        Edit::Squash { newest, oldest, text } => {
            let new_tip = squash(repo, tip, [*oldest, *newest], text).or_error()?;
            return Ok(Written {
                message: format!(
                    "squash: up to {}",
                    git::short_id(*newest)
                ),
                new_tip,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::Time;
    use git2::build::CheckoutBuilder;
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::TestFile;
    use crate::fixture::branch_name;
    use crate::fixture::is_signed;
    use crate::fixture::sign;
    use crate::fixture::text_file;
    use crate::undo;

    const MAIN: &str = "refs/heads/main";

    /// A repository with its commits after the root, the oldest one first.
    struct History {
        commits: [Oid; 3],
        dir: TempDir,
        repo: Repository,
    }

    #[test]
    fn a_move_exchanges_two_commits_and_keeps_the_files() {
        let History {
            commits: [one, two, three],
            dir,
            repo,
        } = history();
        for (edit, expected) in [
            (
                Edit::MoveUp(one),
                ["three", "one", "two", "root"],
            ),
            (
                Edit::MoveDown(two),
                ["three", "one", "two", "root"],
            ),
            (
                Edit::MoveDown(three),
                ["two", "three", "one", "root"],
            ),
        ] {
            let new_tip = run(&dir, three, edit).unwrap();
            assert_eq!(messages(&repo), expected);
            assert_eq!(
                fs::read_to_string(dir.path().join("c")).unwrap(),
                "3"
            );
            assert_eq!(repo.statuses(None).unwrap().len(), 0);
            let author = repo.find_commit(new_tip).unwrap();
            assert_eq!(author.author().name().unwrap(), "Ann");
            put_back(&dir, [new_tip, three]);
        }
        assert_eq!(
            messages(&repo),
            ["three", "two", "one", "root"]
        );
    }

    #[test]
    fn a_new_message_keeps_the_next_commits() {
        let History {
            commits: [_, two, three],
            dir,
            repo,
        } = history();
        let text = "better  \n\nwhy\n\n".to_owned();
        run(
            &dir,
            three,
            Edit::Message { commit: two, text },
        )
        .unwrap();
        assert_eq!(
            messages(&repo),
            ["three", "better\n\nwhy", "one", "root"]
        );
    }

    #[test]
    fn a_revert_and_a_squash_are_signed() {
        let History {
            commits: [one, two, three],
            dir,
            repo,
        } = history();
        sign(&repo);
        let revert = Edit::Revert {
            commit: three,
            text: "Revert \"three\"".to_owned(),
        };
        let reverted = run(&dir, three, revert).unwrap();
        assert!(is_signed(&repo, reverted) && !is_signed(&repo, three));
        let squash = Edit::Squash {
            newest: two,
            oldest: one,
            text: "all".to_owned(),
        };
        let mut next = repo.find_commit(run(&dir, reverted, squash).unwrap()).unwrap();
        for message in ["Revert \"three\"", "three", "all"] {
            assert_eq!(
                next.message().unwrap().trim_end(),
                message
            );
            assert!(is_signed(&repo, next.id()), "{message}");
            next = next.parent(0).unwrap();
        }
        assert!(
            !is_signed(&repo, next.id()),
            "the root is not written again"
        );
    }

    #[test]
    fn a_revert_removes_the_changes_of_a_commit() {
        let History {
            commits: [_, two, three],
            dir,
            repo,
        } = history();
        let order = || {
            return Edit::Revert {
                commit: two,
                text: "Revert \"two\"".to_owned(),
            };
        };
        let new_tip = run(&dir, three, order()).unwrap();
        assert_eq!(
            messages(&repo),
            [
                "Revert \"two\"",
                "three",
                "two",
                "one",
                "root"
            ]
        );
        assert!(!dir.path().join("b").exists());
        let again = run(&dir, new_tip, order()).unwrap_err();
        assert!(
            matches!(again, Refusal::NothingToRevert),
            "{again}"
        );
    }

    #[test]
    fn a_revert_that_brings_back_a_filter_is_refused() {
        let History {
            commits: [_, _, three],
            dir,
            repo,
        } = history();
        let with = [
            text_file("a", "1"),
            text_file(".gitattributes", "*.bin filter=demo"),
        ];
        let filtered = commit(&repo, "filter", &with, &[three]);
        let removed = commit(
            &repo,
            "no filter",
            &[text_file("a", "1")],
            &[filtered],
        );
        let mut config = repo.config().unwrap();
        config.set_str("filter.demo.smudge", "cat").unwrap();
        let edit = Edit::Revert {
            commit: removed,
            text: "back".to_owned(),
        };
        let refused = run(&dir, removed, edit).unwrap_err();
        assert!(
            matches!(
                refused,
                Refusal::Rebase(RebaseRefusal::Unsupported(_))
            ),
            "{refused}"
        );
        assert_eq!(
            repo.refname_to_id(MAIN).unwrap(),
            removed
        );
    }

    #[test]
    fn a_squash_makes_one_commit() {
        let History {
            commits: [one, two, three],
            dir,
            repo,
        } = history();
        let squash = |newest: Oid, oldest: Oid| {
            return Edit::Squash {
                newest,
                oldest,
                text: "all".to_owned(),
            };
        };
        let new_tip = run(&dir, three, squash(two, one)).unwrap();
        assert_eq!(
            messages(&repo),
            ["three", "all", "root"]
        );
        put_back(&dir, [new_tip, three]);
        run(&dir, three, squash(three, one)).unwrap();
        assert_eq!(messages(&repo), ["all", "root"]);
        assert_eq!(
            fs::read_to_string(dir.path().join("b")).unwrap(),
            "2"
        );
    }

    #[test]
    fn an_impossible_change_is_refused() {
        let History {
            commits: [one, two, three],
            dir,
            repo,
        } = history();
        let refused = |tip: Oid, edit: Edit| return run(&dir, tip, edit).unwrap_err();
        let root = repo.find_commit(one).unwrap().parent_id(0).unwrap();
        assert!(matches!(
            refused(three, Edit::MoveUp(three)),
            Refusal::Last
        ));
        assert!(matches!(
            refused(three, Edit::MoveDown(one)),
            Refusal::Root
        ));
        assert!(matches!(
            refused(three, Edit::MoveDown(root)),
            Refusal::Root
        ));
        assert!(matches!(
            refused(two, Edit::MoveUp(one)),
            Refusal::Move(branch_move::Refusal::Moved)
        ));
        let empty = Edit::Message {
            commit: two,
            text: " \n".to_owned(),
        };
        assert!(matches!(
            refused(three, empty),
            Refusal::NoMessage
        ));
        let next = commit(
            &repo,
            "next",
            &[
                text_file("a", "4"),
                text_file("b", "2"),
                text_file("c", "3"),
            ],
            &[three],
        );
        let last = commit(
            &repo,
            "last",
            &[
                text_file("a", "5"),
                text_file("b", "2"),
                text_file("c", "3"),
            ],
            &[next],
        );
        let conflict = refused(last, Edit::MoveUp(next));
        assert!(
            matches!(
                conflict,
                Refusal::Rebase(RebaseRefusal::Conflict { .. }) | Refusal::SameLines
            ),
            "{conflict}"
        );
        // The second commit cancels the first one: the move would leave the other files
        let back = commit(
            &repo,
            "back",
            &[
                text_file("a", "4"),
                text_file("b", "2"),
                text_file("c", "3"),
            ],
            &[last],
        );
        assert!(matches!(
            refused(back, Edit::MoveUp(last)),
            Refusal::SameLines
        ));
        let merge = commit(
            &repo,
            "merge",
            &[
                text_file("a", "4"),
                text_file("b", "2"),
                text_file("c", "3"),
            ],
            &[back, one],
        );
        assert!(matches!(
            refused(merge, Edit::MoveUp(two)),
            Refusal::Rebase(RebaseRefusal::Merges)
        ));
        fs::write(dir.path().join("new"), "mine").unwrap();
        assert!(matches!(
            refused(merge, Edit::MoveUp(two)),
            Refusal::Rebase(RebaseRefusal::Uncommitted(_))
        ));
        assert_eq!(
            repo.refname_to_id(MAIN).unwrap(),
            merge,
            "nothing changes"
        );
    }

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
        repo.checkout_head(Some(CheckoutBuilder::new().force())).unwrap();
        return oid;
    }

    /// A repository on `main`, with a root and three commits that each add a file.
    fn history() -> History {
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
        let root = commit(&repo, "root", &[], &[]);
        let files = [
            text_file("a", "1"),
            text_file("b", "2"),
            text_file("c", "3"),
        ];
        let one = commit(&repo, "one", &files[..1], &[root]);
        let two = commit(&repo, "two", &files[..2], &[one]);
        let three = commit(&repo, "three", &files, &[two]);
        return History {
            commits: [one, two, three],
            dir,
            repo,
        };
    }

    /// The messages of `main`, the last commit first.
    fn messages(repo: &Repository) -> Vec<String> {
        let mut found = Vec::new();
        let mut next = repo.find_reference(MAIN).unwrap().peel_to_commit().ok();
        while let Some(shown) = next {
            found.push(shown.message().unwrap().trim_end().to_owned());
            next = shown.parent(0).ok();
        }
        return found;
    }

    fn put_back(
        dir: &TempDir,
        [from, to]: [Oid; 2],
    ) {
        let order = undo::Order {
            branch: branch_name("main"),
            from,
            is_soft: false,
            to,
        };
        undo::apply(&ProjectPath::new(dir.path()), &order).unwrap();
    }

    fn run(
        dir: &TempDir,
        tip: Oid,
        edit: Edit,
    ) -> Result<Oid, Refusal> {
        let order = Order {
            branch: branch_name("main"),
            edit,
            tip,
        };
        return apply(&ProjectPath::new(dir.path()), &order);
    }
}
