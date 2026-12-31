//! The stashes of a repository. All its worktrees share them: a stash of one worktree can go into another.
//! `git` creates and applies them: libgit2 cannot stash the staged files alone, and runs no filter.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use std::process::Stdio;

use git2::Commit;
use git2::Delta;
use git2::DiffOptions;
use git2::ErrorCode;
use git2::Index;
use git2::ObjectType;
use git2::Oid;
use git2::ReflogEntry;
use git2::Repository;
use git2::TreeWalkMode;
use git2::TreeWalkResult;
use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;

use crate::changes;
use crate::changes::FilesError;
use crate::checkout;
use crate::git;
use crate::git::OpenError;
use crate::git_program;
use crate::git_program::RunError;
use crate::names::BranchName;
use crate::paths;
use crate::paths::ProjectPath;
use crate::paths::RepoFilePath;
use crate::paths::WorktreePath;
use crate::rebase;
use crate::stage;

/// The config of an apply: the lines and the renames as libgit2, which looks for the conflicts. `stash.index` would take
/// the staged files out of the index after a failure.
const APPLY_CONFIG: [&str; 8] = [
    "-c",
    "diff.algorithm=myers",
    "-c",
    "merge.directoryRenames=false",
    "-c",
    "merge.renames=true",
    "-c",
    "stash.index=false",
];
/// The number of the lines of `git` that an error shows. The first ones have the reason.
const MAX_LINES: usize = 3;
/// The reference of the last stash. Its reflog has the others.
const STASH: &str = "refs/stash";

/// What to do with a stash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// Apply the stash in the worktree of this folder.
    Apply(WorktreePath, Stash),
    /// Put the staged files of the worktree of this folder in a stash, with this message.
    Create(WorktreePath, String),
    /// Delete the stash.
    Drop(Stash),
}

/// Why a stash action is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("the stash has a conflict in: {}", paths::list(.0))]
    Conflict(Vec<RepoFilePath>),
    #[error("the stash creates files that exist: {}", paths::list(.0))]
    Exists(Vec<RepoFilePath>),
    /// What `git` wrote.
    #[error("{0}")]
    Failed(String),
    #[error(transparent)]
    Files(#[from] FilesError),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("the stash does not exist any more")]
    Gone,
    #[error("a {0} is in progress: finish it with git")]
    InProgress(&'static str),
    /// `git` cannot take the staged part of a file away from the disk when the same lines changed again.
    #[error("these staged files also have changes that are not staged: {}. Stage them too", paths::list(.0))]
    Mixed(Vec<RepoFilePath>),
    #[error("the repository has no commit")]
    NoCommit,
    #[error("no file is staged")]
    NoStagedFile,
    #[error("the stash changes files with changes that are not staged: {}", paths::list(.0))]
    NotStaged(Vec<RepoFilePath>),
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("a file of the stash stays: {0}")]
    Remove(#[source] io::Error),
    #[error(transparent)]
    Run(#[from] RunError),
    /// The list of the staged files does not have it.
    #[error("the submodule {0} is staged, and gitkree does not show it: stash with git")]
    Submodule(RepoFilePath),
    #[error("the worktree has changes that are not committed")]
    Uncommitted,
}

/// A stash, in the words of `git stash list`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Stash {
    /// The branch of the worktree that made it. None for a detached HEAD.
    pub branch: Option<BranchName>,
    /// It also has new files that git did not track, from `git stash -u`.
    pub has_untracked: bool,
    /// The message of the user, or `WIP` and the last commit.
    pub name: String,
    pub oid: Oid,
    /// The text of the list, such as `On shop: new form`.
    pub text: String,
    pub time: i64,
}

/// What a stash does to the files.
struct Contents {
    /// The files that it creates.
    added: Vec<RepoFilePath>,
    /// The files that it changes, creates or deletes.
    changed: HashSet<RepoFilePath>,
    /// The new files that git did not track.
    untracked: Vec<RepoFilePath>,
}

/// The parts of the text of a stash.
#[derive(Debug, PartialEq, Eq)]
struct Title {
    branch: Option<BranchName>,
    name: String,
}

/// Applies a stash that has a conflict: `git` puts its marks in the files. The worktree must have no change, so that the
/// user can put it back.
pub(crate) fn apply_anyway(
    worktree: &WorktreePath,
    stash: Oid,
) -> Result<(), Refusal> {
    let repo = git::open(worktree).or_error()?;
    refuse_operation(&repo).or_error()?;
    if !changes::uncommitted_files(worktree).or_error()?.is_empty() {
        return Err(Refusal::Uncommitted);
    }
    let commit = repo.find_commit(stash).map_err(Refusal::Git).or_error()?;
    let mut index = repo.index().map_err(Refusal::Git).or_error()?;
    let contents = contents(&repo, &commit).map_err(Refusal::Git).or_error()?;
    refuse_overwrite(worktree, &contents, &index).or_error()?;
    let result = run_apply(&repo, stash);
    index.read(true).map_err(Refusal::Git).or_error()?;
    // `git` ends with an error at a conflict
    if index.has_conflicts() {
        return Ok(());
    }
    return result;
}

/// The stashes of the repository, the last one first.
pub(crate) fn list(repo: &Repository) -> Result<Vec<Stash>, git2::Error> {
    // libgit2 creates the reflog that it does not find
    if repo.find_reference(STASH).is_err() {
        return Ok(Vec::new());
    }
    let log = repo.reflog(STASH).or_error()?;
    return Ok(log.iter().filter_map(|entry| return read(repo, &entry)).collect());
}

/// The place of a stash in the list: the number of `stash@{2}`.
pub(crate) fn position(
    repo: &Repository,
    stash: Oid,
) -> Result<Option<usize>, git2::Error> {
    if repo.find_reference(STASH).is_err() {
        return Ok(None);
    }
    let log = repo.reflog(STASH).or_error()?;
    return Ok(log.iter().position(|entry| return entry.id_new() == stash));
}

/// Deletes the new files that an apply of the stash gave and that `git` does not track. A file that changed stays.
pub(crate) fn remove_untracked(
    worktree: &WorktreePath,
    stash: Oid,
) -> Result<(), Refusal> {
    let repo = git::open(worktree).or_error()?;
    let commit = repo.find_commit(stash).map_err(Refusal::Git).or_error()?;
    for path in untracked(&commit).map_err(Refusal::Git).or_error()? {
        let file = worktree.as_path().join(path.as_path());
        if is_same(&commit, &path, &file).map_err(Refusal::Git).or_error()? {
            fs::remove_file(file).map_err(Refusal::Remove).or_error()?;
        }
    }
    return Ok(());
}

/// Does an action with a stash.
///
/// # Errors
/// When the action could lose a change of the user. Nothing changes then.
pub fn run(
    project: &ProjectPath,
    order: &Order,
) -> Result<(), Refusal> {
    match order {
        Order::Apply(worktree, stash) => return apply(worktree, stash.oid),
        Order::Create(worktree, message) => return create(worktree, message),
        Order::Drop(stash) => return drop_entry(project, stash.oid),
    }
}

/// Applies a stash in a worktree, as `git stash apply`. The stash stays.
///
/// # Errors
/// When a file has a conflict, or when the stash would write over a change that is not staged. Nothing changes then.
fn apply(
    worktree: &WorktreePath,
    stash: Oid,
) -> Result<(), Refusal> {
    let repo = git::open(worktree).or_error()?;
    refuse_operation(&repo).or_error()?;
    let commit = repo.find_commit(stash).map_err(Refusal::Git).or_error()?;
    let mut index = repo.index().map_err(Refusal::Git).or_error()?;
    refuse_conflict(&repo, &commit, &mut index).or_error()?;
    let contents = contents(&repo, &commit).map_err(Refusal::Git).or_error()?;
    refuse_overwrite(worktree, &contents, &index).or_error()?;
    return run_apply(&repo, stash);
}

/// The app has no terminal: a filter such as Git LFS must fail and not ask.
fn command(repo: &Repository) -> Command {
    let mut command = git_program::command(repo);
    command.env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null());
    return command;
}

fn conflicts(index: &Index) -> Result<Vec<RepoFilePath>, Refusal> {
    return rebase::conflicts(index).map_err(Refusal::Git);
}

fn contents(
    repo: &Repository,
    stash: &Commit<'_>,
) -> Result<Contents, git2::Error> {
    let base = stash.parent(0).or_error()?.tree().or_error()?;
    let tree = stash.tree().or_error()?;
    let mut options = DiffOptions::new();
    options.include_typechange(true);
    let diff = repo
        .diff_tree_to_tree(
            Some(&base),
            Some(&tree),
            Some(&mut options),
        )
        .or_error()?;
    let mut found = Contents {
        added: Vec::new(),
        changed: HashSet::new(),
        untracked: untracked(stash).or_error()?,
    };
    for delta in diff.deltas() {
        let files = [delta.new_file(), delta.old_file()];
        let named = files.iter().filter_map(git2::DiffFile::path);
        found.changed.extend(named.map(RepoFilePath::new));
        if delta.status() == Delta::Added {
            let new = delta.new_file().path().map(RepoFilePath::new);
            found.added.extend(new);
        }
    }
    return Ok(found);
}

/// Puts the staged files of a worktree in a stash, as `git stash push --staged`. The other changes stay. Without a
/// message, git writes `WIP` and the last commit.
///
/// # Errors
/// When no file is staged, or when a staged file has other changes too. Nothing changes then.
fn create(
    worktree: &WorktreePath,
    message: &str,
) -> Result<(), Refusal> {
    let mut repo = git::open(worktree).or_error()?;
    // A stash would end the merge
    refuse_operation(&repo).or_error()?;
    match repo.head() {
        Err(error) if error.code() == ErrorCode::UnbornBranch => return Err(Refusal::NoCommit),
        Err(error) => return Err(Refusal::Git(error)),
        Ok(_) => {}
    }
    match changes::staged_submodule(&repo).or_error()? {
        None => {}
        Some(path) => return Err(Refusal::Submodule(path)),
    }
    refuse_mixed(worktree).or_error()?;
    return push(&mut repo, message.trim());
}

/// Deletes a stash, as `git stash drop`.
///
/// # Errors
/// When the repository does not have it any more.
fn drop_entry(
    project: &ProjectPath,
    stash: Oid,
) -> Result<(), Refusal> {
    let mut repo = git::open_main(project).or_error()?;
    match position(&repo, stash).map_err(Refusal::Git).or_error()? {
        None => return Err(Refusal::Gone),
        Some(place) => return repo.stash_drop(place).map_err(Refusal::Git),
    }
}

/// The first lines of the messages of `git`.
fn first_lines(
    messages: &str,
    default: &str,
) -> String {
    let lines: Vec<&str> = messages
        .lines()
        .map(str::trim)
        .filter(|line| return !line.is_empty())
        .take(MAX_LINES)
        .collect();
    if lines.is_empty() {
        return default.to_owned();
    }
    return lines.join(" ");
}

/// Forgets the stash of a `git stash push` that failed. `git` saves the stash before it changes the files: they are
/// still there, and the stash is only a copy of the index.
fn forget_copy(
    repo: &mut Repository,
    before: Option<Oid>,
) -> Result<(), git2::Error> {
    let last = match repo.refname_to_id(STASH) {
        Err(_) => return Ok(()),
        Ok(last) if before == Some(last) => return Ok(()),
        Ok(last) => last,
    };
    let mut index = repo.index().or_error()?;
    index.read(true).or_error()?;
    let staged = index.write_tree().or_error()?;
    if repo.find_commit(last).or_error()?.tree_id() == staged {
        return repo.stash_drop(0);
    }
    return Ok(());
}

/// What is on the disk at the place of a new file: the file, or a file that git does not track in place of a folder.
fn in_the_way_of(
    worktree: &WorktreePath,
    path: &RepoFilePath,
    index: &Index,
) -> Option<RepoFilePath> {
    if stage::is_on_disk(worktree, path) {
        return Some(path.clone());
    }
    return stage::folder_in_the_way(worktree, path, index);
}

/// Tells if the file on the disk is the one that `git` did not track in the stash. A link is never the same.
fn is_same(
    stash: &Commit<'_>,
    path: &RepoFilePath,
    file: &Path,
) -> Result<bool, git2::Error> {
    if !file.symlink_metadata().is_ok_and(|data| return data.is_file()) {
        return Ok(false);
    }
    let tree = stash.parent(2).or_error()?.tree().or_error()?;
    let saved = tree.get_path(path.as_path()).or_error()?.id();
    return Ok(Oid::hash_file(ObjectType::Blob, file).or_error()? == saved);
}

/// The files after the stash, on a tree of the index.
fn merge(
    repo: &Repository,
    stash: &Commit<'_>,
    staged: Oid,
) -> Result<Index, git2::Error> {
    let base = stash.parent(0).or_error()?.tree().or_error()?;
    let ours = repo.find_tree(staged).or_error()?;
    return repo.merge_trees(
        &base,
        &ours,
        &stash.tree().or_error()?,
        None,
    );
}

/// Runs `git stash push`, without a trace of a stash that fails.
fn push(
    repo: &mut Repository,
    message: &str,
) -> Result<(), Refusal> {
    let before = repo.refname_to_id(STASH).ok();
    let mut command = command(repo);
    command
        // `git` takes the changes out of the files with a patch: the config of the user must not correct it
        .args(["-c", "apply.whitespace=nowarn"])
        .args(["stash", "push", "--quiet", "--staged"]);
    if !message.is_empty() {
        command.args(["--message", message]);
    }
    let result = run_git(
        &mut command,
        "git stash push failed, without a message",
    );
    if result.is_err() {
        forget_copy(repo, before).map_err(Refusal::Git).or_error()?;
    }
    return result;
}

/// Reads an entry of the reflog. None when its commit is missing.
fn read(
    repo: &Repository,
    entry: &ReflogEntry<'_>,
) -> Option<Stash> {
    let oid = entry.id_new();
    let commit = repo.find_commit(oid).ok().or_none()?;
    let text = String::from_utf8_lossy(entry.message_bytes().unwrap_or_default()).into_owned();
    let Title { branch, name } = title(&text);
    return Some(Stash {
        branch,
        has_untracked: commit.parent_count() > 2,
        name,
        oid,
        text,
        time: commit.time().seconds(),
    });
}

/// Compares in memory: `git` would leave the marks of the conflict in the files.
fn refuse_conflict(
    repo: &Repository,
    stash: &Commit<'_>,
    index: &mut Index,
) -> Result<(), Refusal> {
    if index.has_conflicts() {
        return Err(Refusal::Conflict(
            conflicts(index).or_error()?,
        ));
    }
    let ours = index.write_tree().map_err(Refusal::Git).or_error()?;
    let merged = merge(repo, stash, ours).map_err(Refusal::Git).or_error()?;
    if merged.has_conflicts() {
        return Err(Refusal::Conflict(
            conflicts(&merged).or_error()?,
        ));
    }
    return Ok(());
}

/// Refuses a worktree without a staged file, or with a file that is staged only in part.
fn refuse_mixed(worktree: &WorktreePath) -> Result<(), Refusal> {
    let files = changes::uncommitted_files(worktree).or_error()?;
    if files.staged.is_empty() {
        return Err(Refusal::NoStagedFile);
    }
    let unstaged: HashSet<&RepoFilePath> = files.unstaged.iter().flat_map(stage::paths_of).collect();
    let mixed: Vec<RepoFilePath> = files
        .staged
        .iter()
        .flat_map(stage::paths_of)
        .filter(|path| return unstaged.contains(path))
        .cloned()
        .collect();
    if mixed.is_empty() {
        return Ok(());
    }
    return Err(Refusal::Mixed(mixed));
}

fn refuse_operation(repo: &Repository) -> Result<(), Refusal> {
    match checkout::operation(repo.state()) {
        None => return Ok(()),
        Some(name) => return Err(Refusal::InProgress(name)),
    }
}

/// Refuses a stash that would write over a file of the user.
fn refuse_overwrite(
    worktree: &WorktreePath,
    contents: &Contents,
    index: &Index,
) -> Result<(), Refusal> {
    let changed: Vec<RepoFilePath> = changes::uncommitted_files(worktree)
        .or_error()?
        .unstaged
        .into_iter()
        .map(|file| return file.path)
        .filter(|path| return contents.changed.contains(path))
        .collect();
    if !changed.is_empty() {
        return Err(Refusal::NotStaged(changed));
    }
    // `git` writes over an ignored file, and restores only a part of the untracked files
    let in_the_way: Vec<RepoFilePath> = contents
        .added
        .iter()
        .filter(|path| return index.get_path(path.as_path(), 0).is_none())
        .chain(&contents.untracked)
        .filter_map(|path| return in_the_way_of(worktree, path, index))
        .collect();
    if in_the_way.is_empty() {
        return Ok(());
    }
    return Err(Refusal::Exists(in_the_way));
}

fn run_apply(
    repo: &Repository,
    stash: Oid,
) -> Result<(), Refusal> {
    let id = stash.to_string();
    let mut command = command(repo);
    command.args(APPLY_CONFIG).args(["stash", "apply", "--quiet", &id]);
    return run_git(
        &mut command,
        "git stash apply failed, without a message",
    );
}

/// Runs a command. `default` is the reason when `git` writes nothing.
fn run_git(
    command: &mut Command,
    default: &str,
) -> Result<(), Refusal> {
    let ended = git_program::run(command).or_error()?;
    if ended.is_success {
        return Ok(());
    }
    return Err(Refusal::Failed(first_lines(
        &ended.messages,
        default,
    )));
}

/// Reads `On <branch>: <message>` or `WIP on <branch>: <commit>`. A different text is the name.
fn title(text: &str) -> Title {
    let whole = || {
        return Title {
            branch: None,
            name: text.to_owned(),
        };
    };
    // The name of a branch has no `:`
    let (start, rest) = match text.split_once(": ") {
        None => return whole(),
        Some(parts) => parts,
    };
    let parts = [("WIP on ", "WIP "), ("On ", "")]
        .into_iter()
        .find_map(|(prefix, word)| {
            return start.strip_prefix(prefix).map(|branch| return (branch, word));
        });
    return parts.map_or_else(whole, |(branch, word)| {
        return Title {
            // A detached HEAD gives `(no branch)`
            branch: BranchName::new(branch).ok(),
            name: format!("{word}{rest}"),
        };
    });
}

/// The files of the third parent of a stash: git did not track them.
fn untracked(stash: &Commit<'_>) -> Result<Vec<RepoFilePath>, git2::Error> {
    if stash.parent_count() < 3 {
        return Ok(Vec::new());
    }
    let tree = stash.parent(2).or_error()?.tree().or_error()?;
    let mut found = Vec::new();
    tree.walk(
        TreeWalkMode::PreOrder,
        |folder, entry| {
            if entry.kind() == Some(ObjectType::Blob) {
                let name = String::from_utf8_lossy(entry.name_bytes()).into_owned();
                found.push(RepoFilePath::new(
                    Path::new(folder).join(name),
                ));
            }
            return TreeWalkResult::Ok;
        },
    )
    .or_error()?;
    return Ok(found);
}

#[cfg(test)]
mod tests {
    use std::slice::from_ref;

    use super::*;
    use crate::fixture::TestHistory;
    use crate::fixture::branch_name;
    use crate::fixture::history;
    use crate::git_command;

    #[test]
    fn a_dropped_stash_comes_back_with_the_command_of_the_notification() {
        let TestHistory { dir, repo, .. } = shop();
        for text in ["one", "two"] {
            write(&repo, "f", text);
            stage(&repo, &["f"]);
            create(&folder(&repo), text).unwrap();
        }
        let project = ProjectPath::new(dir.path());
        let [two, one] = list(&repo).unwrap().try_into().unwrap();
        assert_eq!([&one.name, &two.name], ["one", "two"]);
        let dropped = git_command::stash(&project, &Order::Drop(one.clone()));
        assert_eq!(
            dropped[0].short(),
            "git stash drop 'stash@{1}'"
        );
        run(&project, &Order::Drop(one.clone())).unwrap();
        assert_eq!(list(&repo).unwrap(), from_ref(&two));
        let again = drop_entry(&project, one.oid).unwrap_err();
        assert!(
            matches!(again, Refusal::Gone),
            "{again}"
        );
        assert_eq!(
            git_command::stash(&project, &Order::Drop(one.clone())),
            []
        );
        let words = git_command::store_stash(&one);
        let id = git::short_id(one.oid);
        assert_eq!(
            words,
            format!("git stash store -m 'On main: one' {id}")
        );
        git(
            &repo,
            &[
                "stash",
                "store",
                "-m",
                &one.text,
                id.as_str(),
            ],
        );
        assert_eq!(list(&repo).unwrap(), [one, two]);
    }

    #[test]
    fn a_stash_goes_into_another_worktree() {
        let TestHistory { dir, repo, .. } = shop();
        let cart = dir.path().join("cart");
        repo.worktree("cart", &cart, None).unwrap();
        write(&repo, "f", "form");
        write(&repo, "new", "new");
        stage(&repo, &["f", "new"]);
        create(&folder(&repo), "").unwrap();
        let [stash] = list(&repo).unwrap().try_into().unwrap();
        assert_eq!(stash.branch, Some(branch_name("main")));
        assert!(stash.name.starts_with("WIP ") && stash.name.ends_with(" second"));
        apply(&WorktreePath::new(&cart), stash.oid).unwrap();
        assert_eq!(
            fs::read_to_string(cart.join("f")).unwrap(),
            "form"
        );
        assert_eq!(
            fs::read_to_string(cart.join("new")).unwrap(),
            "new"
        );
        assert_eq!(
            read_file(&repo, "f"),
            "second",
            "only the other worktree"
        );
        assert_eq!(
            list(&repo).unwrap(),
            [stash],
            "the stash stays"
        );
    }

    #[test]
    fn a_stash_that_fails_leaves_no_copy() {
        let TestHistory {
            dir: _dir, mut repo, ..
        } = shop();
        write(&repo, "f", "staged");
        stage(&repo, &["f"]);
        write(&repo, "f", "again");
        // Without the check of `create`: git saves the stash, then cannot change the file
        let error = push(&mut repo, "form").unwrap_err();
        assert!(
            matches!(error, Refusal::Failed(_)),
            "{error}"
        );
        assert_eq!(list(&repo).unwrap(), []);
        assert_eq!(read_file(&repo, "f"), "again");
        let status = changes::uncommitted_files(&folder(&repo)).unwrap();
        assert_eq!(
            [
                status.staged.len(),
                status.unstaged.len()
            ],
            [1, 1]
        );
    }

    #[test]
    fn apply_finds_the_conflicts_of_the_check() {
        let TestHistory { dir: _dir, repo, .. } = shop();
        let commit = |text: &str| {
            write(&repo, "f", text);
            git(
                &repo,
                &[
                    "commit",
                    "--all",
                    "--quiet",
                    "--message",
                    "f",
                ],
            );
        };
        // The default algorithm of git has a conflict here
        commit("b\na\n}\n}\na\n");
        write(&repo, "f", "a\n}\n}\na\n");
        stage(&repo, &["f"]);
        create(&folder(&repo), "form").unwrap();
        commit("a\na\n}\n");
        let stash = list(&repo).unwrap()[0].oid;
        apply(&folder(&repo), stash).unwrap();
        assert!(!read_file(&repo, "f").contains('<'));
    }

    #[test]
    fn apply_follows_the_renames_and_keeps_the_staged_files() {
        let TestHistory { dir: _dir, repo, .. } = shop();
        let lines = "one\ntwo\nthree\nfour\nfive\n";
        for name in ["old/a", "old/b", "other"] {
            write(&repo, name, &format!("{name}\n{lines}"));
        }
        git(&repo, &["add", "."]);
        git(
            &repo,
            &[
                "commit",
                "--quiet",
                "--message",
                "files",
            ],
        );
        write(
            &repo,
            "old/a",
            &format!("old/a\n{lines}six\n"),
        );
        write(&repo, "old/new", "new");
        stage(&repo, &["old/a", "old/new"]);
        create(&folder(&repo), "form").unwrap();
        let stash = list(&repo).unwrap()[0].oid;
        git(&repo, &["mv", "old", "lib"]);
        git(
            &repo,
            &["commit", "--quiet", "--message", "move"],
        );
        for (key, value) in [
            ("merge.renames", "false"),
            ("stash.index", "true"),
        ] {
            repo.config().unwrap().set_str(key, value).unwrap();
        }
        write(&repo, "other", "staged");
        stage(&repo, &["other"]);
        apply(&folder(&repo), stash).unwrap();
        assert!(read_file(&repo, "lib/a").ends_with("six\n"));
        assert_eq!(read_file(&repo, "old/new"), "new");
        let files = changes::uncommitted_files(&folder(&repo)).unwrap();
        let staged = files.staged.iter().map(|file| return file.path.clone());
        assert_eq!(
            staged.collect::<Vec<_>>(),
            ["old/new", "other"].map(RepoFilePath::new)
        );
    }

    #[test]
    fn apply_refuses_an_ignored_file_in_place_of_a_folder() {
        let TestHistory { dir: _dir, repo, .. } = shop();
        write(&repo, "notes/a", "new");
        stage(&repo, &["notes/a"]);
        create(&folder(&repo), "form").unwrap();
        let stash = list(&repo).unwrap()[0].oid;
        let notes = repo.workdir().unwrap().join("notes");
        assert!(!notes.exists());
        fs::write(
            repo.path().join("info/exclude"),
            "notes\n",
        )
        .unwrap();
        write(&repo, "notes", "mine");
        let error = apply(&folder(&repo), stash).unwrap_err();
        assert_eq!(
            error.to_string(),
            "the stash creates files that exist: notes"
        );
        assert_eq!(read_file(&repo, "notes"), "mine");
        fs::remove_file(notes).unwrap();
        apply(&folder(&repo), stash).unwrap();
        assert_eq!(read_file(&repo, "notes/a"), "new");
    }

    #[test]
    fn apply_refuses_to_write_over_a_file() {
        let TestHistory { dir: _dir, repo, .. } = shop();
        write(&repo, "f", "form");
        write(&repo, "new", "new");
        stage(&repo, &["f", "new"]);
        create(&folder(&repo), "form").unwrap();
        let stash = list(&repo).unwrap()[0].oid;
        let refused = |reason: &str| {
            let error = apply(&folder(&repo), stash).unwrap_err();
            assert_eq!(error.to_string(), reason);
        };
        write(&repo, "f", "mine");
        refused("the stash changes files with changes that are not staged: f");
        stage(&repo, &["f"]);
        refused("the stash has a conflict in: f");
        assert_eq!(
            read_file(&repo, "f"),
            "mine",
            "no mark of a conflict"
        );
        write(&repo, "f", "second");
        stage(&repo, &["f"]);
        // git would write over an ignored file
        fs::write(
            repo.path().join("info/exclude"),
            "new\n",
        )
        .unwrap();
        write(&repo, "new", "mine");
        refused("the stash creates files that exist: new");
        assert_eq!(read_file(&repo, "new"), "mine");
        assert_eq!(
            read_file(&repo, "f"),
            "second",
            "nothing changes"
        );
        fs::remove_file(repo.workdir().unwrap().join("new")).unwrap();
        apply(&folder(&repo), stash).unwrap();
        assert_eq!(read_file(&repo, "f"), "form");
    }

    #[test]
    fn apply_refuses_untracked_files_that_exist() {
        let TestHistory { dir: _dir, repo, .. } = shop();
        write(&repo, "f", "form");
        write(&repo, "dir/new", "new");
        write(&repo, "other", "other");
        git(
            &repo,
            &[
                "stash",
                "push",
                "--quiet",
                "--include-untracked",
            ],
        );
        let [stash] = list(&repo).unwrap().try_into().unwrap();
        assert!(stash.has_untracked);
        write(&repo, "dir/new", "mine");
        let error = apply(&folder(&repo), stash.oid).unwrap_err();
        assert_eq!(
            error.to_string(),
            "the stash creates files that exist: dir/new"
        );
        assert_eq!(
            read_file(&repo, "f"),
            "second",
            "nothing changes"
        );
        fs::remove_file(repo.workdir().unwrap().join("dir/new")).unwrap();
        apply(&folder(&repo), stash.oid).unwrap();
        let texts = ["f", "dir/new", "other"].map(|name| return read_file(&repo, name));
        assert_eq!(texts, ["form", "new", "other"]);
    }

    #[test]
    fn create_ignores_the_whitespace_rules_of_the_user() {
        let TestHistory { dir: _dir, repo, .. } = shop();
        let text = "a line with spaces at its end  \n";
        write(&repo, "f", text);
        git(
            &repo,
            &[
                "commit",
                "--all",
                "--quiet",
                "--message",
                "spaces",
            ],
        );
        for rule in ["error", "fix"] {
            let mut config = repo.config().unwrap();
            config.set_str("apply.whitespace", rule).unwrap();
            write(&repo, "f", "form\n");
            stage(&repo, &["f"]);
            create(&folder(&repo), rule).unwrap();
            assert_eq!(read_file(&repo, "f"), text, "{rule}");
        }
        assert_eq!(list(&repo).unwrap().len(), 2);
    }

    #[test]
    fn create_refuses_what_git_cannot_put_back() {
        let TestHistory {
            commits,
            dir: _dir,
            repo,
        } = shop();
        let refused = |reason: &str| {
            let error = create(&folder(&repo), "form").unwrap_err();
            assert_eq!(error.to_string(), reason);
            assert_eq!(list(&repo).unwrap(), []);
        };
        write(&repo, "f", "staged");
        refused("no file is staged");
        stage(&repo, &["f"]);
        write(&repo, "f", "again");
        refused("these staged files also have changes that are not staged: f. Stage them too");
        stage(&repo, &["f"]);
        let merge = repo.path().join("MERGE_HEAD");
        fs::write(&merge, format!("{}\n", commits[0])).unwrap();
        refused("a merge is in progress: finish it with git");
        assert!(merge.exists());
    }

    #[test]
    fn create_takes_the_staged_files_only() {
        let TestHistory { dir: _dir, repo, .. } = shop();
        write(&repo, "f", "form");
        write(&repo, "loose", "loose");
        stage(&repo, &["f"]);
        assert!(!repo.path().join("logs/refs/stash").exists());
        assert_eq!(
            list(&repo).unwrap(),
            [],
            "the read writes nothing"
        );
        assert!(!repo.path().join("logs/refs/stash").exists());
        create(&folder(&repo), " -new form\n").unwrap();
        assert_eq!(read_file(&repo, "f"), "second");
        assert_eq!(read_file(&repo, "loose"), "loose");
        let [stash] = list(&repo).unwrap().try_into().unwrap();
        assert_eq!(stash.name, "-new form");
        assert_eq!(stash.text, "On main: -new form");
        assert!(!stash.has_untracked);
    }

    fn folder(repo: &Repository) -> WorktreePath {
        return WorktreePath::new(repo.workdir().unwrap());
    }

    fn git(
        repo: &Repository,
        words: &[&str],
    ) {
        let ended = git_program::run(command(repo).args(words)).unwrap();
        assert!(ended.is_success, "{}", ended.messages);
    }

    fn read_file(
        repo: &Repository,
        name: &str,
    ) -> String {
        return fs::read_to_string(repo.workdir().unwrap().join(name)).unwrap();
    }

    /// A repository with two commits of the file `f`, and an author for the stashes.
    fn shop() -> TestHistory {
        let history = history();
        let mut config = history.repo.config().unwrap();
        config.set_str("user.name", "Ann").unwrap();
        config.set_str("user.email", "ann@example.invalid").unwrap();
        return history;
    }

    fn stage(
        repo: &Repository,
        names: &[&str],
    ) {
        let mut index = repo.index().unwrap();
        index.read(true).unwrap();
        for name in names {
            index.add_path(Path::new(name)).unwrap();
        }
        index.write().unwrap();
    }

    #[test]
    fn title_reads_the_words_of_git() {
        let on = |branch: Option<&str>, name: &str| {
            return Title {
                branch: branch.map(branch_name),
                name: name.to_owned(),
            };
        };
        for (text, expected) in [
            (
                "On feat/cart: a: b",
                on(Some("feat/cart"), "a: b"),
            ),
            (
                "WIP on shop: 12ab first",
                on(Some("shop"), "WIP 12ab first"),
            ),
            ("On (no branch): form", on(None, "form")),
            (
                "Created via \"git stash store\".",
                on(None, "Created via \"git stash store\"."),
            ),
            ("fix: form", on(None, "fix: form")),
        ] {
            assert_eq!(title(text), expected, "{text}");
        }
    }

    fn write(
        repo: &Repository,
        name: &str,
        text: &str,
    ) {
        let path = repo.workdir().unwrap().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}
