//! The conflicts that the user resolves in the files: `git` starts a rebase or applies a stash, stops, then goes on.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::slice;

use git2::Oid;
use git2::Repository;
use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;

use crate::changes;
use crate::changes::ChangeKind;
use crate::changes::FilesError;
use crate::checkout;
use crate::git;
use crate::git::OpenError;
use crate::git_program;
use crate::git_program::RunError;
use crate::names::BranchName;
use crate::names::RefName;
use crate::paths;
use crate::paths::ProjectPath;
use crate::paths::RepoFilePath;
use crate::paths::WorktreePath;
use crate::pick;
use crate::rebase;
use crate::rebase::Plan;
use crate::sequence::Sequence;
use crate::squash;
use crate::stash;
use crate::stash::Stash;

/// The characters that can start a comment in a message, as `core.commentChar=auto`.
const COMMENT_MARKS: [char; 10] = [
    '#',
    ';',
    '@',
    '!',
    '$',
    '%',
    '^',
    '&',
    '|',
    ':',
];
/// The steps that `git` joins with the commit before them.
const JOIN_STEPS: [&str; 4] = ["f", "fixup", "s", "squash"];
/// The steps of a rebase that open an editor on a message.
const MESSAGE_STEPS: [&str; 4] = ["r", "reword", "s", "squash"];

/// What `git` does commit by commit, and stops at a conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    CherryPick,
    Rebase,
    Revert,
}

impl Operation {
    /// The word of `git`, which is also its command.
    #[must_use = "it only reads a value"]
    pub const fn name(self) -> &'static str {
        match self {
            Self::CherryPick => return "cherry-pick",
            Self::Rebase => return "rebase",
            Self::Revert => return "revert",
        }
    }

    /// The word at the start of a text.
    #[must_use = "it only reads a value"]
    pub const fn title(self) -> &'static str {
        match self {
            Self::CherryPick => return "Cherry-pick",
            Self::Rebase => return "Rebase",
            Self::Revert => return "Revert",
        }
    }
}

/// A step of the user. The folder is the one of the worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// Put the branch and the files back.
    Abort(WorktreePath, Operation),
    /// Put the files back as the last commit has them, without the new files of the stash.
    AbortStash(WorktreePath, Stash),
    /// Apply the stash, with its conflicts.
    ApplyStash(WorktreePath, Stash),
    /// Go on after the user staged the resolved files.
    Continue(WorktreePath, Operation),
    /// Start the cherry-pick that the user confirmed, with its conflicts.
    StartPick(WorktreePath, Pick),
    /// Start the rebase that the user confirmed, with its conflicts.
    StartRebase(WorktreePath, Plan),
    /// Start the revert that the user confirmed, with its conflicts.
    StartRevert(WorktreePath, Revert),
}

impl Order {
    /// None for a stash.
    #[must_use = "it only reads a value"]
    pub const fn operation(&self) -> Option<Operation> {
        match self {
            Self::Abort(_, operation) | Self::Continue(_, operation) => return Some(*operation),
            Self::AbortStash(..) | Self::ApplyStash(..) => return None,
            Self::StartPick(..) => return Some(Operation::CherryPick),
            Self::StartRebase(..) => return Some(Operation::Rebase),
            Self::StartRevert(..) => return Some(Operation::Revert),
        }
    }

    #[must_use = "it only reads a value"]
    pub const fn worktree(&self) -> &WorktreePath {
        match self {
            Self::Abort(folder, _)
            | Self::AbortStash(folder, _)
            | Self::ApplyStash(folder, _)
            | Self::Continue(folder, _)
            | Self::StartPick(folder, _)
            | Self::StartRebase(folder, _)
            | Self::StartRevert(folder, _) => return folder,
        }
    }
}

/// What a step did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Aborted,
    /// The stash had no conflict for `git`.
    Applied,
    /// The operation is at its end. None when it had no branch.
    Done(Option<Moved>),
    /// The user must resolve files, or finish a commit. None for a stash.
    Stopped(Option<Progress>),
}

/// Why a step is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    /// What `git` wrote.
    #[error("{0}")]
    Failed(String),
    #[error(transparent)]
    Files(#[from] FilesError),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    /// `git` would open an editor, and the app has none.
    #[error("the message needs an editor: continue with git")]
    Message,
    #[error("no conflict of a stash is there any more")]
    NoConflict,
    #[error("no {} is in progress", .0.name())]
    NotInProgress(Operation),
    #[error("these files are not staged: {}", paths::list(.0))]
    NotStaged(Vec<RepoFilePath>),
    #[error(transparent)]
    Open(#[from] OpenError),
    /// `git` would not put the branch back.
    #[error("the branch has a commit that is not of this action: end it with git")]
    OtherCommit,
    #[error(transparent)]
    Pick(#[from] pick::Refusal),
    #[error(transparent)]
    Rebase(#[from] rebase::Refusal),
    #[error(transparent)]
    Run(#[from] RunError),
    #[error(transparent)]
    Stash(#[from] stash::Refusal),
    #[error("the message cannot be written: {0}")]
    WriteMessage(#[source] io::Error),
}

/// The move of a branch at the end of an operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub branch: BranchName,
    /// The commit of an operation on one commit.
    pub commit: Option<Oid>,
    /// The number of the commits of the operation.
    pub commits: usize,
    /// The last commit of the branch after the operation.
    pub new: Oid,
    /// The last commit of the branch before the operation.
    pub old: Oid,
}

/// The commits to apply on a branch, the first one first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub branch: BranchName,
    pub commits: Vec<Oid>,
}

/// An operation that is not finished, also one that started in a terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    /// None for a HEAD without a branch.
    pub branch: Option<BranchName>,
    /// The summary of the commit where it stopped.
    pub commit: Option<String>,
    /// The place of this commit, from 1.
    pub number: usize,
    /// Where a rebase puts the commits: the name of a branch, or a short id.
    pub onto: Option<String>,
    pub operation: Operation,
    /// The number of the commits of the operation.
    pub total: usize,
}

impl Progress {
    /// The place of the commit and the number of the commits. None for a cherry-pick or a revert of one commit.
    #[must_use = "it only calculates a value"]
    pub fn place(&self) -> Option<[usize; 2]> {
        let has_place = self.operation == Operation::Rebase || self.total > 1;
        return has_place.then_some([self.number, self.total]);
    }
}

/// The commit to revert on a branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revert {
    pub branch: BranchName,
    pub commit: Oid,
    /// The message of the new commit.
    pub text: String,
    /// The last commit of the branch when the user asked.
    pub tip: Oid,
}

/// A branch at a commit. The derived order puts a local branch first, then sorts by name.
#[derive(Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Candidate {
    is_remote: bool,
    name: String,
}

/// The branch of an operation before its first commit.
struct Start {
    branch: BranchName,
    commit: Option<Oid>,
    commits: usize,
    tip: Oid,
}

/// The files that `git` keeps during a rebase.
struct State {
    folder: PathBuf,
    /// The files with the place of the commit, and with the number of the commits.
    steps: [&'static str; 2],
}

impl State {
    /// True when the step of now, or one to come, opens an editor.
    fn asks_for_a_message(&self) -> bool {
        let done = self.read("done").unwrap_or_default();
        let todo = self.read("git-rebase-todo").unwrap_or_default();
        // The editor of a `squash` opens after the last `fixup` that follows it
        let group = done
            .lines()
            .rev()
            .take_while(|line| return JOIN_STEPS.contains(&first_word(line)));
        return group.chain(done.lines().last()).chain(todo.lines()).any(|line| {
            let mut words = line.split_whitespace();
            let step = words.next().unwrap_or_default();
            // `fixup -c` and `merge -c` edit the message
            return MESSAGE_STEPS.contains(&step) || words.next() == Some("-c");
        });
    }

    fn branch(&self) -> Option<BranchName> {
        let full = self.read("head-name").or_none()?;
        return RefName::new(&full).ok().or_none()?.local_branch();
    }

    /// None when no rebase is in progress. `git am` uses the same folder as the old rebase, without a mark.
    fn find(repo: &Repository) -> Option<Self> {
        let merge = repo.path().join("rebase-merge");
        if merge.is_dir() {
            return Some(Self {
                folder: merge,
                steps: ["msgnum", "end"],
            });
        }
        let patches = repo.path().join("rebase-apply");
        return patches.join("rebasing").exists().then(|| {
            return Self {
                folder: patches,
                steps: ["next", "last"],
            };
        });
    }

    /// True when the last step was a command of the user, such as a test.
    fn is_at_a_command(&self) -> bool {
        let done = self.read("done").unwrap_or_default();
        return done
            .lines()
            .last()
            .is_some_and(|line| return ["exec", "x"].contains(&first_word(line)));
    }

    /// The message that a group of `fixup` steps keeps: the one of the commit before the group. None out of a group.
    fn joined_message(
        &self,
        repo: &Repository,
    ) -> Option<String> {
        let done = self.read("done").or_none()?;
        let is_joined = |line: &&str| return JOIN_STEPS.contains(&first_word(line));
        done.lines().last().filter(is_joined).or_none()?;
        let first = done.lines().rev().find(|line| return !is_joined(line));
        let commit = first
            .and_then(|line| return line.split_whitespace().nth(1))
            .and_then(|word| return repo.revparse_single(word).ok())
            .and_then(|found| return found.peel_to_commit().ok());
        return Some(commit.map_or_default(|found| {
            return String::from_utf8_lossy(found.message_bytes()).into_owned();
        }));
    }

    /// The message of the next commit.
    fn message(
        &self,
        repo: &Repository,
    ) -> String {
        // For a `fixup`, the file has the comments of `git`
        return self
            .joined_message(repo)
            .or_else(|| return self.read("message"))
            .unwrap_or_default();
    }

    fn oid(
        &self,
        file: &str,
    ) -> Option<Oid> {
        return self.read(file).or_none()?.parse().ok();
    }

    fn read(
        &self,
        file: &str,
    ) -> Option<String> {
        let text = fs::read_to_string(self.folder.join(file)).ok().or_none()?;
        return Some(text.trim().to_owned());
    }
}

/// The operation that is in progress in the worktree of `repo`.
pub(crate) fn progress(repo: &Repository) -> Option<Progress> {
    // A rebase can have the files of a cherry-pick
    return rebase_progress(repo).or_else(|| {
        return Sequence::find(repo).map(|sequence| return sequence.progress(repo));
    });
}

/// Does a step. It blocks until the end of `git` and of its hooks.
///
/// # Errors
/// When `git` refuses the step.
pub fn run(
    project: &ProjectPath,
    order: &Order,
) -> Result<Outcome, Refusal> {
    match order {
        Order::Abort(worktree, operation) => return abort(worktree, *operation),
        Order::AbortStash(worktree, stash) => return abort_stash(worktree, stash),
        Order::ApplyStash(worktree, stash) => return apply_stash(worktree, stash),
        Order::Continue(worktree, operation) => return go_on(worktree, *operation),
        Order::StartPick(worktree, pick) => return start_pick(worktree, pick),
        Order::StartRebase(worktree, plan) => return start_rebase(project, worktree, plan),
        Order::StartRevert(worktree, revert) => return start_revert(worktree, revert),
    }
}

fn abort(
    worktree: &WorktreePath,
    operation: Operation,
) -> Result<Outcome, Refusal> {
    let repo = git::open(worktree).or_error()?;
    check_operation(&repo, operation).or_error()?;
    let sequence = Sequence::find(&repo).filter(|_| return operation != Operation::Rebase);
    match sequence {
        None => {}
        Some(found) if found.has_other_commit(&repo) => return Err(Refusal::OtherCommit),
        // Only a rebase puts back a file that changed after its stage
        Some(_) => {
            run_git(command(&repo).args(["read-tree", "--reset", "-u", "HEAD"])).or_error()?;
        }
    }
    run_git(command(&repo).args([operation.name(), "--abort"])).or_error()?;
    return Ok(Outcome::Aborted);
}

/// The user confirmed the loss of the changes. Without a conflict, they can be a different work.
fn abort_stash(
    worktree: &WorktreePath,
    stash: &Stash,
) -> Result<Outcome, Refusal> {
    let repo = git::open(worktree).or_error()?;
    let is_operation = checkout::operation(repo.state()).is_some();
    if is_operation || !has_conflicts(worktree).or_error()? {
        return Err(Refusal::NoConflict);
    }
    run_git(command(&repo).args(["reset", "--quiet", "--hard"])).or_error()?;
    // `git` keeps the files that it does not track: the stash could not come again
    stash::remove_untracked(worktree, stash.oid).or_error()?;
    return Ok(Outcome::Aborted);
}

fn apply_stash(
    worktree: &WorktreePath,
    stash: &Stash,
) -> Result<Outcome, Refusal> {
    stash::apply_anyway(worktree, stash.oid).or_error()?;
    if has_conflicts(worktree).or_error()? {
        return Ok(Outcome::Stopped(None));
    }
    return Ok(Outcome::Applied);
}

/// Refuses a worktree whose HEAD is not on this branch any more.
fn check_head(
    repo: &Repository,
    branch: &BranchName,
) -> Result<(), Refusal> {
    let head = repo.find_reference("HEAD").map_err(Refusal::Git).or_error()?;
    if head.symbolic_target().ok().flatten() == Some(branch.full().as_str()) {
        return Ok(());
    }
    return Err(rebase::Refusal::Moved.into());
}

/// Refuses a step of an operation that ended in the meantime.
fn check_operation(
    repo: &Repository,
    operation: Operation,
) -> Result<(), Refusal> {
    if progress(repo).is_some_and(|found| return found.operation == operation) {
        return Ok(());
    }
    return Err(Refusal::NotInProgress(operation));
}

/// Refuses the changes that are not staged: `git` accepts only the files that it does not track.
fn check_staged(worktree: &WorktreePath) -> Result<(), Refusal> {
    let left: Vec<RepoFilePath> = changes::uncommitted_files(worktree)
        .or_error()?
        .unstaged
        .into_iter()
        .filter(|file| return file.kind != ChangeKind::Added)
        .map(|file| return file.path)
        .collect();
    if left.is_empty() {
        return Ok(());
    }
    return Err(Refusal::NotStaged(left));
}

/// The app has no terminal and no editor: git must not ask.
fn command(repo: &Repository) -> Command {
    let mut command = git_program::signing_command(repo);
    command
        // The errors are in English: `error_text` reads them
        .env("LANGUAGE", "C")
        // For git, `:` is the editor that changes nothing
        .env("GIT_EDITOR", ":")
        .env("GIT_SEQUENCE_EDITOR", ":")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    return command;
}

/// The mark of the comments that `git` added to a message, before the files in conflict.
fn comment_mark(message: &str) -> Option<String> {
    return message
        .lines()
        .rev()
        .find_map(|line| return line.strip_suffix(" Conflicts:"))
        .filter(|mark| return !mark.is_empty() && !mark.contains(char::is_whitespace))
        .map(str::to_owned);
}

/// The mark of the comments that the user chose.
fn config_mark(repo: &Repository) -> String {
    let config = repo.config().ok();
    return ["core.commentString", "core.commentChar"]
        .iter()
        .filter_map(|key| return config.as_ref().or_none()?.get_string(key).ok())
        .find(|mark| return mark != "auto")
        .unwrap_or_else(|| return "#".to_owned());
}

fn continue_rebase(
    worktree: &WorktreePath,
    repo: &Repository,
) -> Result<Outcome, Refusal> {
    let state = State::find(repo)
        .ok_or(Refusal::NotInProgress(
            Operation::Rebase,
        ))
        .or_error()?;
    let written = comment_mark(&state.read("message").unwrap_or_default());
    // Without a mark in the message, `git` reads the config
    let mark = written.clone().unwrap_or_else(|| return config_mark(repo));
    if state.asks_for_a_message() || loses_a_line(&state.message(repo), &mark) {
        return Err(Refusal::Message);
    }
    let before = progress(repo);
    let start = state.branch().zip(state.oid("orig-head")).map(|(branch, tip)| {
        return Start {
            branch,
            commit: None,
            commits: before.as_ref().map_or(0, |found| return found.total),
            tip,
        };
    });
    let mut command = marked_command(repo, written.as_deref());
    let result = run_git(command.args(["rebase", "--continue"]));
    return outcome(worktree, result, start, before.as_ref());
}

/// Goes on with a cherry-pick or a revert.
fn continue_sequence(
    worktree: &WorktreePath,
    repo: &Repository,
    operation: Operation,
) -> Result<Outcome, Refusal> {
    let sequence = Sequence::find(repo)
        .ok_or(Refusal::NotInProgress(operation))
        .or_error()?;
    let message = sequence.message();
    let written = comment_mark(&message);
    let mark = written.clone().unwrap_or_else(|| return config_mark(repo));
    let waiting = sequence.commit();
    if waiting.is_some() && loses_a_line(&message, &mark) {
        return Err(Refusal::Message);
    }
    let before = sequence.progress(repo);
    let start = before.branch.clone().zip(sequence.start(repo)).map(|(branch, tip)| {
        return Start {
            branch,
            commit: waiting.filter(|_| return before.total == 1),
            commits: before.total,
            tip,
        };
    });
    let step = go_on_step(repo, waiting).map_err(Refusal::Git).or_error()?;
    let mut command = marked_command(repo, written.as_deref());
    let result = run_git(command.args([operation.name(), step]));
    return outcome(worktree, result, start, Some(&before));
}

fn first_word(line: &str) -> &str {
    return line.split_whitespace().next().unwrap_or_default();
}

/// A character that starts no line of the messages: `git` takes the comments out of a message at "continue".
fn free_mark(messages: &[String]) -> char {
    let used: HashSet<char> = messages
        .iter()
        .flat_map(|text| return text.lines())
        .filter_map(|line| return line.chars().next())
        .collect();
    return COMMENT_MARKS
        .into_iter()
        .find(|mark| return !used.contains(mark))
        .unwrap_or('#');
}

/// Goes on after the user resolved the files.
fn go_on(
    worktree: &WorktreePath,
    operation: Operation,
) -> Result<Outcome, Refusal> {
    let repo = git::open(worktree).or_error()?;
    check_operation(&repo, operation).or_error()?;
    check_staged(worktree).or_error()?;
    match operation {
        Operation::CherryPick | Operation::Revert => {
            return continue_sequence(worktree, &repo, operation);
        }
        Operation::Rebase => return continue_rebase(worktree, &repo),
    }
}

/// The option of `git` that goes on. As a rebase, a resolution without a change drops the commit: `git` refuses to
/// write it.
fn go_on_step(
    repo: &Repository,
    waiting: Option<Oid>,
) -> Result<&'static str, git2::Error> {
    if waiting.is_some() && !has_staged(repo).or_error()? {
        return Ok("--skip");
    }
    return Ok("--continue");
}

fn has_conflicts(worktree: &WorktreePath) -> Result<bool, Refusal> {
    // A new repository: `git` changed the index on the disk
    let repo = git::open(worktree).or_error()?;
    let index = repo.index().map_err(Refusal::Git).or_error()?;
    return Ok(index.has_conflicts());
}

/// True when the next commit has a change.
fn has_staged(repo: &Repository) -> Result<bool, git2::Error> {
    let files = repo.index().or_error()?.write_tree().or_error()?;
    let last = repo.head().or_error()?.peel_to_tree().or_error()?;
    return Ok(files != last.id());
}

/// True when `git` would take a line of the user out of the message, as a comment.
fn loses_a_line(
    message: &str,
    mark: &str,
) -> bool {
    let hint = format!("{mark} Conflicts:");
    // With `commit.cleanup=scissors`, this line comes before the hint
    let scissors = format!("{mark} ------------------------ >8 ------------------------");
    return message
        .lines()
        .take_while(|line| return *line != hint && *line != scissors)
        .any(|line| return line.starts_with(mark));
}

/// A command that reads the comments of the messages with this mark. None keeps the one of the user.
fn marked_command(
    repo: &Repository,
    mark: Option<&str>,
) -> Command {
    let mut command = command(repo);
    match mark {
        None => {}
        Some(found) => {
            command.args([
                "-c",
                &format!("core.commentChar={found}"),
            ]);
        }
    }
    return command;
}

/// The messages of the commits.
fn messages(
    repo: &Repository,
    commits: &[Oid],
) -> Result<Vec<String>, git2::Error> {
    return commits
        .iter()
        .map(|oid| {
            let commit = repo.find_commit(*oid).or_error()?;
            return Ok(String::from_utf8_lossy(commit.message_bytes()).into_owned());
        })
        .collect();
}

/// The move of a branch from its last commit before the operation.
fn moved(
    repo: &Repository,
    start: Start,
) -> Option<Moved> {
    let new = repo.refname_to_id(start.branch.full().as_str()).ok().or_none()?;
    return Some(Moved {
        branch: start.branch,
        commit: start.commit,
        commits: start.commits,
        new,
        old: start.tip,
    });
}

/// The branch at this commit, except the one of the rebase. A local branch comes first.
fn name_of(
    repo: &Repository,
    oid: Oid,
    rebased: Option<&BranchName>,
) -> String {
    let mut names: Vec<Candidate> = repo
        .branches(None)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|(branch, _)| return branch.get().target() == Some(oid))
        .filter_map(|(branch, kind)| {
            let name = branch.name().ok().or_none()?.to_owned();
            return Some(Candidate {
                is_remote: kind == git2::BranchType::Remote,
                name,
            });
        })
        .filter(|candidate| return rebased.map(BranchName::as_str) != Some(&candidate.name))
        .collect();
    names.sort();
    return names.into_iter().next().map_or_else(
        || return git::short_id(oid).to_string(),
        |candidate| return candidate.name,
    );
}

/// What a command of an operation did. `start` is the branch before the operation. `before` is the operation before the
/// command.
fn outcome(
    worktree: &WorktreePath,
    result: Result<(), Refusal>,
    start: Option<Start>,
    before: Option<&Progress>,
) -> Result<Outcome, Refusal> {
    let repo = git::open(worktree).or_error()?;
    let is_conflict = has_conflicts(worktree).or_error()?;
    // `git rerere` can resolve and stage all the files: the commit still waits for the user
    let is_at_a_commit = waits_at_a_commit(&repo);
    match (progress(&repo), result) {
        // `git` ends with an error at a conflict
        (Some(stopped), Err(_)) if is_conflict || (is_at_a_commit && before != Some(&stopped)) => {
            return Ok(Outcome::Stopped(Some(stopped)));
        }
        (_, Err(refusal)) => return Err(refusal),
        (Some(stopped), Ok(())) => return Ok(Outcome::Stopped(Some(stopped))),
        (None, Ok(())) => {}
    }
    return Ok(Outcome::Done(
        start.and_then(|found| return moved(&repo, found)),
    ));
}

fn rebase_progress(repo: &Repository) -> Option<Progress> {
    let state = State::find(repo).or_none()?;
    let [number, total] = state.steps.map(|file| {
        return state.read(file).or_none()?.parse().ok();
    });
    let branch = state.branch();
    let commit = repo
        .refname_to_id("REBASE_HEAD")
        .and_then(|oid| return repo.find_commit(oid))
        .ok();
    return Some(Progress {
        commit: commit.map(|found| return squash::summary(&found)),
        number: number.unwrap_or(1),
        onto: state.oid("onto").map(|oid| return name_of(repo, oid, branch.as_ref())),
        operation: Operation::Rebase,
        total: total.unwrap_or(1),
        branch,
    });
}

fn run_git(command: &mut Command) -> Result<(), Refusal> {
    let ended = git_program::run(command).or_error()?;
    if ended.is_success {
        return Ok(());
    }
    let text = git_program::error_text(
        &ended.messages,
        "git failed, without a message",
    );
    return Err(Refusal::Failed(text));
}

fn start_pick(
    worktree: &WorktreePath,
    pick: &Pick,
) -> Result<Outcome, Refusal> {
    let repo = git::open(worktree).or_error()?;
    check_head(&repo, &pick.branch).or_error()?;
    let tip = repo.refname_to_id("HEAD").map_err(Refusal::Git).or_error()?;
    for commit in &pick.commits {
        pick::pickable(&repo, *commit, tip).or_error()?;
        rebase::check_branch(&repo, &pick.branch, *commit).or_error()?;
    }
    let texts = messages(&repo, &pick.commits).map_err(Refusal::Git).or_error()?;
    let mut command = marked_command(
        &repo,
        Some(&free_mark(&texts).to_string()),
    );
    // As the cherry-pick in memory: a commit that was empty stays
    command.args(["cherry-pick", "--allow-empty"]);
    command.args(pick.commits.iter().map(ToString::to_string));
    let start = Start {
        branch: pick.branch.clone(),
        commit: pick.commits.first().copied().filter(|_| return pick.commits.len() == 1),
        commits: pick.commits.len(),
        tip,
    };
    let result = run_git(&mut command);
    return outcome(worktree, result, Some(start), None);
}

fn start_rebase(
    project: &ProjectPath,
    worktree: &WorktreePath,
    plan: &Plan,
) -> Result<Outcome, Refusal> {
    rebase::check_plan(
        &git::open_main(project).or_error()?,
        plan,
    )
    .or_error()?;
    let repo = git::open(worktree).or_error()?;
    check_head(&repo, &plan.branch).or_error()?;
    let onto = plan.onto.as_str();
    let last_skipped = plan.skipped.last().map(|commit| return commit.oid.to_string());
    let commits = rebase::own_commits(&repo, plan.tip, plan.onto_tip, false)
        .map_err(Refusal::Git)
        .or_error()?;
    let texts = messages(&repo, &commits).map_err(Refusal::Git).or_error()?;
    let mut command = marked_command(
        &repo,
        Some(&free_mark(&texts).to_string()),
    );
    command
        // As the rebase in memory: the other branches stay
        .args(["-c", "rebase.updateRefs=false"])
        .args(["rebase", "--quiet", "--merge"]);
    match &last_skipped {
        None => command.arg(onto),
        Some(oid) => command.args(["--onto", onto, oid]),
    };
    let result = run_git(&mut command);
    return outcome(
        worktree,
        result,
        Some(Start {
            branch: plan.branch.clone(),
            commit: None,
            commits: plan.written.len(),
            tip: plan.tip,
        }),
        None,
    );
}

/// Starts a revert with the message of the user in place of the one of `git`.
fn start_revert(
    worktree: &WorktreePath,
    revert: &Revert,
) -> Result<Outcome, Refusal> {
    let repo = git::open(worktree).or_error()?;
    check_head(&repo, &revert.branch).or_error()?;
    let tip = repo.refname_to_id("HEAD").map_err(Refusal::Git).or_error()?;
    if tip != revert.tip {
        return Err(rebase::Refusal::Moved.into());
    }
    rebase::check_branch(&repo, &revert.branch, revert.commit).or_error()?;
    let mark = free_mark(slice::from_ref(&revert.text));
    let commit = revert.commit.to_string();
    let mut command = marked_command(&repo, Some(&mark.to_string()));
    let result = run_git(command.args(["revert", "--no-edit", &commit]));
    let start = Start {
        branch: revert.branch.clone(),
        commit: Some(revert.commit),
        commits: 1,
        tip,
    };
    match outcome(worktree, result, Some(start), None).or_error()? {
        // `git` can resolve more than the check
        Outcome::Done(moved) => {
            let words = [
                "commit",
                "--amend",
                "--quiet",
                "--message",
                &revert.text,
            ];
            run_git(marked_command(&repo, Some(&mark.to_string())).args(words)).or_error()?;
            let new = repo.refname_to_id("HEAD").map_err(Refusal::Git).or_error()?;
            return Ok(Outcome::Done(
                moved.map(|found| return Moved { new, ..found }),
            ));
        }
        stopped @ (Outcome::Aborted | Outcome::Applied | Outcome::Stopped(_)) => {
            match Sequence::find(&repo) {
                None => {}
                Some(sequence) => sequence
                    .write_message(&revert.text, mark)
                    .map_err(Refusal::WriteMessage)
                    .or_error()?,
            }
            return Ok(stopped);
        }
    }
}

/// True when the operation waits for the user at a commit, and not at a command such as a test.
fn waits_at_a_commit(repo: &Repository) -> bool {
    return State::find(repo).map_or_else(
        || return Sequence::find(repo).is_some_and(|found| return found.commit().is_some()),
        |state| return !state.is_at_a_command(),
    );
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::changes::ChangedFile;
    use crate::fixture::TestHistory;
    use crate::fixture::branch_name;
    use crate::fixture::history;
    use crate::fixture::ref_name;
    use crate::stage;
    use crate::stage::Action;
    use crate::stage::Files;

    /// A project whose branch `cart` is in its own worktree. Its second commit of three has a conflict with `main`.
    struct Shop {
        cart: WorktreePath,
        dir: TempDir,
    }

    impl Shop {
        fn continued(&self) -> Result<Outcome, Refusal> {
            return self.run(&Order::Continue(
                self.cart.clone(),
                Operation::Rebase,
            ));
        }

        fn main(&self) -> WorktreePath {
            return WorktreePath::new(self.dir.path());
        }

        fn new() -> Self {
            return Self::with_message("count");
        }

        /// The three commits of `cart` on `main`: the second one has a conflict.
        fn pick(&self) -> Pick {
            return Pick {
                branch: branch_name("main"),
                commits: ["cart~2", "cart~1", "cart"]
                    .map(|name| return tip(&self.cart, name))
                    .into(),
            };
        }

        fn project(&self) -> ProjectPath {
            return ProjectPath::new(self.dir.path());
        }

        /// Corrects the file in conflict, as the user in their IDE.
        fn resolve(
            &self,
            text: &str,
        ) {
            resolve(&self.cart, text);
        }

        fn run(
            &self,
            order: &Order,
        ) -> Result<Outcome, Refusal> {
            return run(&self.project(), order);
        }

        /// Starts the rebase that the check refuses.
        fn start(&self) -> Outcome {
            let project = self.project();
            let plan = rebase::plan(
                &project,
                &branch_name("cart"),
                &ref_name("refs/heads/main"),
            )
            .unwrap();
            let refusal = rebase::apply(&project, &plan).unwrap_err();
            assert!(
                matches!(&refusal, rebase::Refusal::Stopped(stop) if [stop.number, stop.total] == [2, 3]),
                "{refusal}"
            );
            return self
                .run(&Order::StartRebase(
                    self.cart.clone(),
                    plan,
                ))
                .unwrap();
        }

        /// The message is the one of the commit that has the conflict.
        fn with_message(message: &str) -> Self {
            let TestHistory { dir, repo, .. } = history();
            let mut config = repo.config().unwrap();
            for (key, value) in [
                ("user.name", "Ann"),
                ("user.email", "ann@example.invalid"),
                ("rebase.updateRefs", "true"),
            ] {
                config.set_str(key, value).unwrap();
            }
            let main = WorktreePath::new(dir.path());
            let cart = WorktreePath::new(dir.path().join("cart"));
            fs::write(
                dir.path().join(".git/info/exclude"),
                "cart\n",
            )
            .unwrap();
            git(
                &main,
                &["worktree", "add", "-b", "cart", "cart"],
            );
            commit(&cart, "add", "add");
            git(&cart, &["branch", "other"]);
            write(&cart, "f", "count");
            git(&cart, &["add", "f"]);
            git(
                &cart,
                &[
                    "commit",
                    "--quiet",
                    "--cleanup=verbatim",
                    "--message",
                    message,
                ],
            );
            commit(&cart, "last", "last");
            commit(&main, "f", "price");
            return Self { cart, dir };
        }
    }

    #[test]
    fn a_cherry_pick_goes_on_after_the_files_are_resolved() {
        let shop = Shop::with_message("count\n\n#12 is the ticket\n");
        let old = tip(&shop.main(), "main");
        let pick = shop.pick();
        let refusal = pick::apply(
            &shop.project(),
            &pick.commits,
            &pick.branch,
        )
        .unwrap_err();
        assert!(
            matches!(&refusal, pick::Refusal::Rebase(rebase::Refusal::Stopped(found)) if [found.number, found.total] == [2, 3]),
            "{refusal}"
        );
        assert_eq!(tip(&shop.main(), "main"), old);
        let start = Order::StartPick(shop.main(), pick);
        let at = |number: usize| return picking(Some("count"), [number, 3]);
        assert_eq!(
            shop.run(&start).unwrap(),
            Outcome::Stopped(Some(at(2)))
        );
        let go = Order::Continue(shop.main(), Operation::CherryPick);
        let early = shop.run(&go).unwrap_err();
        assert_eq!(
            early.to_string(),
            "these files are not staged: f"
        );
        resolve(&shop.main(), "both");
        let end = shop.run(&go).unwrap();
        let moved = Moved {
            branch: branch_name("main"),
            commit: None,
            commits: 3,
            new: tip(&shop.main(), "HEAD"),
            old,
        };
        assert_eq!(end, Outcome::Done(Some(moved)));
        assert_eq!(tip(&shop.main(), "HEAD~3"), old);
        assert_eq!(
            message(&shop.main(), "HEAD~1"),
            "count\n\n#12 is the ticket\n"
        );
        let late = shop.run(&go).unwrap_err();
        assert_eq!(
            late.to_string(),
            "no cherry-pick is in progress"
        );
    }

    #[test]
    fn a_cherry_pick_keeps_a_commit_that_was_empty() {
        let shop = Shop::new();
        git(
            &shop.cart,
            &[
                "commit",
                "--quiet",
                "--allow-empty",
                "--message",
                "release",
            ],
        );
        let mut pick = shop.pick();
        pick.commits.push(tip(&shop.cart, "cart"));
        shop.run(&Order::StartPick(shop.main(), pick)).unwrap();
        resolve(&shop.main(), "both");
        let end = shop.run(&Order::Continue(
            shop.main(),
            Operation::CherryPick,
        ));
        assert!(
            matches!(end, Ok(Outcome::Done(Some(_)))),
            "{end:?}"
        );
        assert_eq!(
            message(&shop.main(), "HEAD"),
            "release\n"
        );
    }

    #[test]
    fn a_cherry_pick_of_a_terminal_goes_on_after_a_commit_of_the_user() {
        let shop = Shop::new();
        let main = shop.main();
        let old = tip(&main, "main");
        let repo = git::open(&main).unwrap();
        run_git(command(&repo).args(["cherry-pick", "main~1..cart"])).unwrap_err();
        assert_eq!(
            progress(&repo),
            Some(picking(Some("count"), [2, 3]))
        );
        resolve(&main, "both");
        git(
            &main,
            &["commit", "--quiet", "--message", "mine"],
        );
        assert_eq!(
            progress(&repo),
            Some(picking(None, [3, 3]))
        );
        let abort = shop.run(&Order::Abort(
            main.clone(),
            Operation::CherryPick,
        ));
        assert!(
            matches!(abort, Err(Refusal::OtherCommit)),
            "{abort:?}"
        );
        let end = shop.run(&Order::Continue(
            main.clone(),
            Operation::CherryPick,
        ));
        assert!(
            matches!(&end, Ok(Outcome::Done(Some(moved))) if moved.old == old),
            "{end:?}"
        );
        assert_eq!(message(&main, "HEAD~1"), "mine\n");
        assert_eq!(progress(&repo), None);
    }

    #[test]
    fn a_cherry_pick_without_a_change_drops_the_commit() {
        let shop = Shop::new();
        let old = tip(&shop.main(), "main");
        let mut pick = shop.pick();
        shop.run(&Order::StartPick(
            shop.main(),
            pick.clone(),
        ))
        .unwrap();
        resolve(&shop.main(), "price");
        let go = Order::Continue(shop.main(), Operation::CherryPick);
        assert!(matches!(
            shop.run(&go),
            Ok(Outcome::Done(Some(_)))
        ));
        assert_eq!(tip(&shop.main(), "HEAD~2"), old);
        git(
            &shop.main(),
            &["reset", "--quiet", "--hard", "HEAD~2"],
        );
        pick.commits = vec![pick.commits[1]];
        let alone = shop
            .run(&Order::StartPick(
                shop.main(),
                pick.clone(),
            ))
            .unwrap();
        assert_eq!(
            alone,
            Outcome::Stopped(Some(picking(Some("count"), [1, 1])))
        );
        resolve(&shop.main(), "price");
        let moved = Moved {
            branch: branch_name("main"),
            commit: Some(pick.commits[0]),
            commits: 1,
            new: old,
            old,
        };
        assert_eq!(
            shop.run(&go).unwrap(),
            Outcome::Done(Some(moved))
        );
    }

    #[test]
    fn a_rebase_goes_on_after_the_files_are_resolved() {
        let shop = Shop::new();
        let old = tip(&shop.cart, "cart");
        let other = tip(&shop.cart, "other");
        assert_eq!(
            shop.start(),
            Outcome::Stopped(Some(stopped()))
        );
        let conflict = ChangedFile {
            kind: ChangeKind::Conflicted { has_marks: true },
            old_path: None,
            path: RepoFilePath::new("f"),
        };
        let files = changes::uncommitted_files(&shop.cart).unwrap();
        assert_eq!(files.unstaged, [conflict]);
        let all = stage::Order {
            action: Action::Stage,
            files: Files::All,
            worktree: shop.cart.clone(),
        };
        assert_eq!(
            stage::apply(&all).unwrap(),
            0,
            "each conflict needs a click"
        );
        let early = shop.continued().unwrap_err();
        assert_eq!(
            early.to_string(),
            "these files are not staged: f"
        );
        write(&shop.cart, "f", "count and price");
        let resolved = changes::uncommitted_files(&shop.cart).unwrap().unstaged;
        assert_eq!(
            resolved[0].kind,
            ChangeKind::Conflicted { has_marks: false }
        );
        shop.resolve("count and price");
        write(
            &shop.cart,
            "notes",
            "a file that git does not track",
        );
        let ended = shop.continued().unwrap();
        let moved = Moved {
            branch: branch_name("cart"),
            commit: None,
            commits: 3,
            new: tip(&shop.cart, "HEAD"),
            old,
        };
        assert_eq!(ended, Outcome::Done(Some(moved)));
        assert_eq!(
            tip(&shop.cart, "HEAD~3"),
            tip(&shop.main(), "main")
        );
        assert_eq!(read(&shop.cart, "f"), "count and price");
        assert_eq!(
            tip(&shop.cart, "other"),
            other,
            "no other branch moves"
        );
        let end = shop.continued().unwrap_err();
        assert!(
            matches!(
                end,
                Refusal::NotInProgress(Operation::Rebase)
            ),
            "{end}"
        );
    }

    #[test]
    fn a_rebase_keeps_the_lines_that_look_like_a_comment() {
        let text = "count\n\n#12 is the ticket\nend\n";
        let shop = Shop::with_message(text);
        shop.start();
        shop.resolve("both");
        assert!(matches!(
            shop.continued(),
            Ok(Outcome::Done(_))
        ));
        let repo = git::open(&shop.cart).unwrap();
        let commit = repo.find_commit(tip(&shop.cart, "HEAD~1")).unwrap();
        assert_eq!(commit.message().unwrap(), text);
        let terminal = Shop::with_message(text);
        let cart = git::open(&terminal.cart).unwrap();
        run_git(command(&cart).args(["rebase", "main"])).unwrap_err();
        terminal.resolve("both");
        let refusal = terminal.continued().unwrap_err();
        assert!(
            matches!(refusal, Refusal::Message),
            "{refusal}"
        );
    }

    #[test]
    fn a_rebase_that_asks_for_a_message_is_not_continued() {
        let shop = Shop::new();
        shop.start();
        shop.resolve("both");
        let todo = shop.dir.path().join(".git/worktrees/cart/rebase-merge/git-rebase-todo");
        let steps = fs::read_to_string(&todo).unwrap();
        for step in ["reword", "squash", "fixup -c"] {
            fs::write(&todo, steps.replacen("pick", step, 1)).unwrap();
            let refusal = shop.continued().unwrap_err();
            assert!(
                matches!(refusal, Refusal::Message),
                "{step}: {refusal}"
            );
        }
        fs::write(&todo, steps).unwrap();
        let done = todo.with_file_name("done");
        let last = fs::read_to_string(&done).unwrap();
        fs::write(&done, "pick a\nsquash b\nfixup c\n").unwrap();
        let group = shop.continued().unwrap_err();
        assert!(
            matches!(group, Refusal::Message),
            "{group}"
        );
        fs::write(&done, last).unwrap();
        assert!(matches!(
            shop.continued(),
            Ok(Outcome::Done(_))
        ));
    }

    #[test]
    fn a_rebase_that_git_resolves_alone_still_stops() {
        let shop = Shop::new();
        for key in ["rerere.enabled", "rerere.autoUpdate"] {
            git(&shop.main(), &["config", key, "true"]);
        }
        shop.start();
        shop.resolve("both");
        shop.continued().unwrap();
        git(
            &shop.cart,
            &[
                "reset",
                "--quiet",
                "--hard",
                "ORIG_HEAD",
            ],
        );
        assert!(matches!(
            shop.start(),
            Outcome::Stopped(Some(_))
        ));
        let files = changes::uncommitted_files(&shop.cart).unwrap();
        assert_eq!(files.conflicts(), []);
        assert!(matches!(
            shop.continued(),
            Ok(Outcome::Done(_))
        ));
    }

    #[test]
    fn a_rebase_with_a_fixup_goes_on_without_the_comments_of_git() {
        let shop = Shop::with_message("fixup! add");
        git(
            &shop.main(),
            &["config", "core.commentString", "//"],
        );
        // The conflict is at the second one: the first one leaves the comments of git in its commit
        git(
            &shop.cart,
            &["reset", "--quiet", "--hard", "HEAD~2"],
        );
        commit(&shop.cart, "add", "fixup! add");
        commit(&shop.cart, "f", "fixup! add");
        commit(&shop.cart, "last", "last");
        let repo = git::open(&shop.cart).unwrap();
        let mut start = command(&repo);
        start.args([
            "rebase",
            "--interactive",
            "--autosquash",
            "main",
        ]);
        run_git(&mut start).unwrap_err();
        shop.resolve("both");
        assert!(matches!(
            shop.continued(),
            Ok(Outcome::Done(_))
        ));
        let joined = repo.find_commit(tip(&shop.cart, "HEAD~1")).unwrap();
        assert_eq!(joined.message().unwrap(), "add\n");
        let other = Shop::new();
        git(
            &other.main(),
            &["config", "core.commentString", "//"],
        );
        let cart = git::open(&other.cart).unwrap();
        run_git(command(&cart).args(["rebase", "main"])).unwrap_err();
        other.resolve("both");
        assert!(matches!(
            other.continued(),
            Ok(Outcome::Done(_))
        ));
        let picked = cart.find_commit(tip(&other.cart, "HEAD~1")).unwrap();
        assert_eq!(picked.message().unwrap(), "count\n");
    }

    #[test]
    fn a_resolution_without_a_change_drops_the_commit() {
        let shop = Shop::new();
        shop.start();
        shop.resolve("price");
        assert!(matches!(
            shop.continued(),
            Ok(Outcome::Done(_))
        ));
        assert_eq!(
            tip(&shop.cart, "HEAD~2"),
            tip(&shop.main(), "main")
        );
    }

    #[test]
    fn a_revert_keeps_the_message_of_the_user() {
        let shop = Shop::new();
        let text = "Take the count out\n\n# not a comment\n";
        let revert = |name: &str| {
            return Revert {
                branch: branch_name("cart"),
                commit: tip(&shop.cart, name),
                text: text.to_owned(),
                tip: tip(&shop.cart, "cart"),
            };
        };
        commit(&shop.cart, "f", "count again");
        let old = tip(&shop.cart, "cart");
        let conflict = revert("cart~2");
        let start = Order::StartRevert(shop.cart.clone(), conflict.clone());
        let stopped = match shop.run(&start).unwrap() {
            Outcome::Stopped(Some(found)) => found,
            other @ (Outcome::Aborted | Outcome::Applied | Outcome::Done(_) | Outcome::Stopped(None)) => {
                panic!("{other:?}")
            }
        };
        assert_eq!(stopped.operation, Operation::Revert);
        assert_eq!(stopped.commit.as_deref(), Some("count"));
        assert_eq!(stopped.place(), None);
        shop.resolve("resolved");
        let go = Order::Continue(shop.cart.clone(), Operation::Revert);
        let moved = |commit: Oid, before: Oid| {
            return Outcome::Done(Some(Moved {
                branch: branch_name("cart"),
                commit: Some(commit),
                commits: 1,
                new: tip(&shop.cart, "cart"),
                old: before,
            }));
        };
        assert_eq!(
            shop.run(&go).unwrap(),
            moved(conflict.commit, old)
        );
        assert_eq!(message(&shop.cart, "HEAD"), text);
        assert_eq!(tip(&shop.cart, "HEAD~1"), old);
        let late = shop.run(&start).unwrap_err();
        assert!(
            matches!(
                late,
                Refusal::Rebase(rebase::Refusal::Moved)
            ),
            "{late}"
        );
        // `git` can do it alone when the check could not
        let (free, before) = (
            revert("cart~2"),
            tip(&shop.cart, "cart"),
        );
        let commit = free.commit;
        let end = shop.run(&Order::StartRevert(
            shop.cart.clone(),
            free,
        ));
        assert_eq!(end.unwrap(), moved(commit, before));
        assert_eq!(message(&shop.cart, "HEAD"), text);
        assert_eq!(tip(&shop.cart, "HEAD~1"), before);
    }

    #[test]
    fn a_started_rebase_leaves_out_the_commits_of_a_squash_merge() {
        let shop = Shop::new();
        // The two first commits of the branch, as one commit
        git(
            &shop.main(),
            &["reset", "--quiet", "--hard", "HEAD~1"],
        );
        write(&shop.main(), "add", "add");
        commit(&shop.main(), "f", "count");
        git(&shop.main(), &["add", "add"]);
        git(
            &shop.main(),
            &[
                "commit",
                "--quiet",
                "--amend",
                "--no-edit",
            ],
        );
        commit(&shop.main(), "last", "other");
        let onto = ref_name("refs/heads/main");
        let plan = rebase::plan(
            &shop.project(),
            &branch_name("cart"),
            &onto,
        )
        .unwrap();
        assert_eq!(plan.skipped.len(), 2);
        let order = Order::StartRebase(shop.cart.clone(), plan);
        let place = match shop.run(&order).unwrap() {
            Outcome::Stopped(Some(found)) => [found.number, found.total],
            Outcome::Aborted | Outcome::Applied | Outcome::Done(_) | Outcome::Stopped(None) => [0, 0],
        };
        assert_eq!(place, [1, 1]);
    }

    #[test]
    fn a_stash_with_a_conflict_is_resolved_or_put_back() {
        let shop = Shop::new();
        write(&shop.cart, "f", "stash");
        write(&shop.cart, "new", "new");
        git(&shop.cart, &["add", "f", "new"]);
        write(&shop.cart, "free", "free");
        write(&shop.cart, "mine", "stash");
        git(
            &shop.cart,
            &[
                "stash",
                "push",
                "--quiet",
                "--include-untracked",
            ],
        );
        let main = shop.main();
        let repo = git::open(&main).unwrap();
        let [stash] = stash::list(&repo).unwrap().try_into().unwrap();
        let start = Order::ApplyStash(main.clone(), stash.clone());
        let abort = Order::AbortStash(main.clone(), stash.clone());
        write(&main, "notes", "work");
        let refused = shop.run(&start).unwrap_err().to_string();
        assert_eq!(
            refused,
            "the worktree has changes that are not committed"
        );
        fs::remove_file(main.as_path().join("notes")).unwrap();
        let early = shop.run(&abort).unwrap_err();
        assert!(
            matches!(early, Refusal::NoConflict),
            "{early}"
        );
        assert_eq!(
            shop.run(&start).unwrap(),
            Outcome::Stopped(None)
        );
        assert!(read(&main, "f").contains("<<<<<<<"));
        write(&main, "mine", "a change of the user");
        assert_eq!(
            shop.run(&abort).unwrap(),
            Outcome::Aborted
        );
        assert_eq!(read(&main, "f"), "price");
        let left = changes::uncommitted_files(&main).unwrap().unstaged;
        assert_eq!(left.len(), 1, "{left:?}");
        assert_eq!(
            read(&main, "mine"),
            "a change of the user"
        );
        fs::remove_file(main.as_path().join("mine")).unwrap();
        assert_eq!(
            shop.run(&start).unwrap(),
            Outcome::Stopped(None),
            "again"
        );
        assert_eq!(
            stash::list(&repo).unwrap(),
            [stash],
            "the stash stays"
        );
    }

    #[test]
    fn an_abort_of_a_cherry_pick_takes_its_commits_back() {
        let shop = Shop::new();
        let main = shop.main();
        let old = tip(&main, "main");
        let abort = Order::Abort(main.clone(), Operation::CherryPick);
        shop.run(&Order::StartPick(
            main.clone(),
            shop.pick(),
        ))
        .unwrap();
        assert_ne!(tip(&main, "main"), old);
        let other = Order::Abort(main.clone(), Operation::Revert);
        let refused = shop.run(&other).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "no revert is in progress"
        );
        resolve(&main, "both");
        write(&main, "f", "a change after the stage");
        write(
            &main,
            "notes",
            "a file that git does not track",
        );
        assert_eq!(
            shop.run(&abort).unwrap(),
            Outcome::Aborted
        );
        assert_eq!(tip(&main, "main"), old);
        assert_eq!(read(&main, "f"), "price");
        assert_eq!(
            read(&main, "notes"),
            "a file that git does not track"
        );
        assert_eq!(
            progress(&git::open(&main).unwrap()),
            None
        );
    }

    #[test]
    fn an_abort_of_a_cherry_pick_works_on_a_file_that_the_branch_deleted() {
        let shop = Shop::new();
        let main = shop.main();
        git(&main, &["rm", "--quiet", "f"]);
        git(
            &main,
            &[
                "commit",
                "--quiet",
                "--message",
                "delete",
            ],
        );
        let old = tip(&main, "main");
        shop.run(&Order::StartPick(
            main.clone(),
            shop.pick(),
        ))
        .unwrap();
        assert!(main.as_path().join("f").exists());
        let abort = Order::Abort(main.clone(), Operation::CherryPick);
        assert_eq!(
            shop.run(&abort).unwrap(),
            Outcome::Aborted
        );
        assert_eq!(tip(&main, "main"), old);
        assert!(!main.as_path().join("f").exists());
        assert!(changes::uncommitted_files(&main).unwrap().is_empty());
    }

    #[test]
    fn an_abort_puts_the_branch_and_the_files_back() {
        let shop = Shop::new();
        let old = tip(&shop.cart, "cart");
        let abort = Order::Abort(shop.cart.clone(), Operation::Rebase);
        let early = shop.run(&abort).unwrap_err();
        assert!(
            matches!(
                early,
                Refusal::NotInProgress(Operation::Rebase)
            ),
            "{early}"
        );
        shop.start();
        shop.resolve("both");
        write(&shop.main(), "f", "stash");
        git(
            &shop.main(),
            &["stash", "push", "--quiet"],
        );
        let main = git::open(&shop.main()).unwrap();
        let [saved] = stash::list(&main).unwrap().try_into().unwrap();
        let other = Order::AbortStash(shop.cart.clone(), saved);
        let stash = shop.run(&other).unwrap_err();
        assert!(
            matches!(stash, Refusal::NoConflict),
            "{stash}"
        );
        assert_eq!(
            shop.run(&abort).unwrap(),
            Outcome::Aborted
        );
        assert_eq!(
            [
                tip(&shop.cart, "HEAD"),
                tip(&shop.cart, "cart")
            ],
            [old, old]
        );
        assert_eq!(read(&shop.cart, "f"), "count");
        let repo = git::open(&shop.cart).unwrap();
        assert_eq!(progress(&repo), None);
    }

    fn commit(
        worktree: &WorktreePath,
        name: &str,
        text: &str,
    ) {
        write(worktree, name, text);
        git(worktree, &["add", name]);
        git(
            worktree,
            &["commit", "--quiet", "--message", text],
        );
    }

    fn git(
        worktree: &WorktreePath,
        words: &[&str],
    ) {
        let repo = git::open(worktree).unwrap();
        run_git(command(&repo).args(words)).unwrap();
    }

    fn message(
        worktree: &WorktreePath,
        name: &str,
    ) -> String {
        let repo = git::open(worktree).unwrap();
        let commit = repo.find_commit(tip(worktree, name)).unwrap();
        return commit.message().unwrap().to_owned();
    }

    #[test]
    fn messages_with_scissors_are_continued() {
        for operation in [Operation::CherryPick, Operation::Rebase] {
            let shop = Shop::new();
            git(
                &shop.main(),
                &["config", "commit.cleanup", "scissors"],
            );
            let worktree = match operation {
                Operation::CherryPick | Operation::Revert => {
                    shop.run(&Order::StartPick(
                        shop.main(),
                        shop.pick(),
                    ))
                    .unwrap();
                    shop.main()
                }
                Operation::Rebase => {
                    shop.start();
                    shop.cart.clone()
                }
            };
            resolve(&worktree, "both");
            let end = shop.run(&Order::Continue(
                worktree.clone(),
                operation,
            ));
            assert!(
                matches!(end, Ok(Outcome::Done(Some(_)))),
                "{end:?}"
            );
            assert_eq!(
                message(&worktree, "HEAD~1"),
                "count\n",
                "{operation:?}"
            );
        }
    }

    /// A cherry-pick on `main` that waits at this place.
    fn picking(
        commit: Option<&str>,
        [number, total]: [usize; 2],
    ) -> Progress {
        return Progress {
            branch: Some(branch_name("main")),
            commit: commit.map(str::to_owned),
            number,
            onto: None,
            operation: Operation::CherryPick,
            total,
        };
    }

    #[test]
    fn progress_reads_a_rebase_of_a_terminal() {
        for backend in ["--merge", "--apply"] {
            let shop = Shop::new();
            let repo = git::open(&shop.cart).unwrap();
            // An update of a branch counts as a commit
            git(
                &shop.cart,
                &["config", "rebase.updateRefs", "false"],
            );
            run_git(command(&repo).args(["rebase", backend, "main"])).unwrap_err();
            assert_eq!(
                progress(&repo),
                Some(stopped()),
                "{backend}"
            );
            shop.resolve("both");
            let end = shop.continued().unwrap();
            assert!(
                matches!(end, Outcome::Done(Some(_))),
                "{backend}: {end:?}"
            );
        }
    }

    fn read(
        worktree: &WorktreePath,
        name: &str,
    ) -> String {
        return fs::read_to_string(worktree.as_path().join(name)).unwrap();
    }

    /// Corrects the file in conflict, as the user in their IDE.
    fn resolve(
        worktree: &WorktreePath,
        text: &str,
    ) {
        write(worktree, "f", text);
        let files = changes::uncommitted_files(worktree).unwrap().unstaged;
        let order = stage::Order {
            action: Action::Stage,
            files: Files::One(files[0].clone()),
            worktree: worktree.clone(),
        };
        assert_eq!(stage::apply(&order).unwrap(), 1);
    }

    fn stopped() -> Progress {
        return Progress {
            branch: Some(branch_name("cart")),
            commit: Some("count".to_owned()),
            number: 2,
            onto: Some("main".to_owned()),
            operation: Operation::Rebase,
            total: 3,
        };
    }

    fn tip(
        worktree: &WorktreePath,
        name: &str,
    ) -> Oid {
        let repo = git::open(worktree).unwrap();
        return repo.revparse_single(name).unwrap().id();
    }

    fn write(
        worktree: &WorktreePath,
        name: &str,
        text: &str,
    ) {
        fs::write(worktree.as_path().join(name), text).unwrap();
    }
}
