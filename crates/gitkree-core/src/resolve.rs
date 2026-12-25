//! The conflicts that the user resolves in the files: `git` starts a rebase or applies a stash, stops, then goes on.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::{
    Command,
    Stdio,
};

use git2::{
    Oid,
    Repository,
};
use gitkree_exit::{
    OrError as _,
    OrNone as _,
};

use crate::changes::{
    self,
    ChangeKind,
    FilesError,
};
use crate::checkout;
use crate::git::{
    self,
    OpenError,
};
use crate::git_program::{
    self,
    RunError,
};
use crate::names::{
    BranchName,
    RefName,
};
use crate::paths::{
    self,
    ProjectPath,
    RepoFilePath,
    WorktreePath,
};
use crate::rebase::{
    self,
    Plan,
};
use crate::squash;
use crate::stash::{
    self,
    Stash,
};

/// The characters that can start a comment in a message, as `core.commentChar=auto`.
const COMMENT_MARKS: [char; 10] = ['#', ';', '@', '!', '$', '%', '^', '&', '|', ':'];
/// The steps that `git` joins with the commit before them.
const JOIN_STEPS: [&str; 4] = ["f", "fixup", "s", "squash"];
/// The steps of a rebase that open an editor on a message.
const MESSAGE_STEPS: [&str; 4] = ["r", "reword", "s", "squash"];

/// A step of the user. The folder is the one of the worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// Put the branch and the files back.
    AbortRebase(WorktreePath),
    /// Put the files back as the last commit has them, without the new files of the stash.
    AbortStash(WorktreePath, Stash),
    /// Apply the stash, with its conflicts.
    ApplyStash(WorktreePath, Stash),
    /// Go on after the user staged the resolved files.
    ContinueRebase(WorktreePath),
    /// Start the rebase that the user confirmed, with its conflicts.
    StartRebase(WorktreePath, Plan),
}

impl Order {
    #[must_use]
    pub const fn worktree(&self) -> &WorktreePath {
        match self {
            Self::AbortRebase(folder)
            | Self::AbortStash(folder, _)
            | Self::ApplyStash(folder, _)
            | Self::ContinueRebase(folder)
            | Self::StartRebase(folder, _) => return folder,
        }
    }
}

/// What a step did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Aborted,
    /// The stash had no conflict for `git`.
    Applied,
    /// The rebase is at its end. None when it had no branch.
    Rebased(Option<Moved>),
    /// The user must resolve files, or finish the step of a rebase. None for a stash.
    Stopped(Option<Rebasing>),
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
    #[error("the rebase asks for a message: continue it with git")]
    Message,
    #[error("no conflict of a stash is there any more")]
    NoConflict,
    #[error("no rebase is in progress")]
    NoRebase,
    #[error("these files are not staged: {}", paths::list(.0))]
    NotStaged(Vec<RepoFilePath>),
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error(transparent)]
    Rebase(#[from] rebase::Refusal),
    #[error(transparent)]
    Run(#[from] RunError),
    #[error(transparent)]
    Stash(#[from] stash::Refusal),
}

/// The move of a branch at the end of a rebase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub branch: BranchName,
    /// The last commit of the branch after the rebase.
    pub new: Oid,
    /// The last commit of the branch before the rebase.
    pub old: Oid,
}

/// A rebase that is not finished, also one that started in a terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rebasing {
    /// None for a HEAD without a branch.
    pub branch: Option<BranchName>,
    /// The summary of the commit where it stopped.
    pub commit: Option<String>,
    /// The place of this commit, from 1.
    pub number: usize,
    /// The name of a branch, or a short id.
    pub onto: String,
    /// The number of the commits to write again.
    pub total: usize,
}

/// A branch at a commit. The derived order puts a local branch first, then sorts by name.
#[derive(Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Candidate {
    is_remote: bool,
    name: String,
}

/// The branch of a rebase, and its last commit before the rebase.
struct Start {
    branch: BranchName,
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
        return group
            .chain(done.lines().last())
            .chain(todo.lines())
            .any(|line| {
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

    /// The mark of the comments that `git` added to the message, before the files in conflict.
    fn comment_mark(&self) -> Option<String> {
        let text = self.read("message").or_none()?;
        return text
            .lines()
            .rev()
            .find_map(|line| return line.strip_suffix(" Conflicts:"))
            .filter(|mark| return !mark.is_empty() && !mark.contains(char::is_whitespace))
            .map(str::to_owned);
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
    fn joined_message(&self, repo: &Repository) -> Option<String> {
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

    /// True when `git` would take a line of the user out of the message, as a comment.
    fn loses_a_line(&self, repo: &Repository, mark: &str) -> bool {
        // For a `fixup`, the file has the comments of `git`
        let text = self
            .joined_message(repo)
            .or_else(|| return self.read("message"))
            .unwrap_or_default();
        let hint = format!("{mark} Conflicts:");
        return text
            .lines()
            .take_while(|line| return *line != hint)
            .any(|line| return line.starts_with(mark));
    }

    fn oid(&self, file: &str) -> Option<Oid> {
        return self.read(file).or_none()?.parse().ok();
    }

    fn read(&self, file: &str) -> Option<String> {
        let text = fs::read_to_string(self.folder.join(file)).ok().or_none()?;
        return Some(text.trim().to_owned());
    }
}

/// The rebase that is in progress in the worktree of `repo`.
pub(crate) fn rebasing(repo: &Repository) -> Option<Rebasing> {
    let state = State::find(repo).or_none()?;
    let [number, total] = state.steps.map(|file| {
        return state.read(file).or_none()?.parse().ok();
    });
    let branch = state.branch();
    let commit = repo
        .refname_to_id("REBASE_HEAD")
        .and_then(|oid| return repo.find_commit(oid))
        .ok();
    return Some(Rebasing {
        commit: commit.map(|found| return squash::summary(&found)),
        number: number.unwrap_or(1),
        onto: state
            .oid("onto")
            .map_or_default(|oid| return name_of(repo, oid, branch.as_ref())),
        total: total.unwrap_or(1),
        branch,
    });
}

/// Does a step. It blocks until the end of `git` and of its hooks.
///
/// # Errors
/// When `git` refuses the step.
pub fn run(project: &ProjectPath, order: &Order) -> Result<Outcome, Refusal> {
    match order {
        Order::AbortRebase(worktree) => return abort_rebase(worktree),
        Order::AbortStash(worktree, stash) => return abort_stash(worktree, stash),
        Order::ApplyStash(worktree, stash) => return apply_stash(worktree, stash),
        Order::ContinueRebase(worktree) => return continue_rebase(worktree),
        Order::StartRebase(worktree, plan) => return start_rebase(project, worktree, plan),
    }
}

fn abort_rebase(worktree: &WorktreePath) -> Result<Outcome, Refusal> {
    let repo = git::open(worktree).or_error()?;
    if State::find(&repo).is_none() {
        return Err(Refusal::NoRebase);
    }
    run_git(command(&repo).args(["rebase", "--abort"])).or_error()?;
    return Ok(Outcome::Aborted);
}

/// The user confirmed the loss of the changes. Without a conflict, they can be a different work.
fn abort_stash(worktree: &WorktreePath, stash: &Stash) -> Result<Outcome, Refusal> {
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

fn apply_stash(worktree: &WorktreePath, stash: &Stash) -> Result<Outcome, Refusal> {
    stash::apply_anyway(worktree, stash.oid).or_error()?;
    if has_conflicts(worktree).or_error()? {
        return Ok(Outcome::Stopped(None));
    }
    return Ok(Outcome::Applied);
}

/// The app has no terminal and no editor: a signature must fail, or ask in a window.
fn command(repo: &Repository) -> Command {
    let mut command = git_program::command(repo);
    command
        // The errors are in English: `error_text` reads them
        .env("LANGUAGE", "C")
        // For git, `:` is the editor that changes nothing
        .env("GIT_EDITOR", ":")
        .env("GIT_SEQUENCE_EDITOR", ":")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("SSH_ASKPASS_REQUIRE", "force")
        .env_remove("GPG_TTY")
        .stdin(Stdio::null());
    return command;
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

fn continue_rebase(worktree: &WorktreePath) -> Result<Outcome, Refusal> {
    let repo = git::open(worktree).or_error()?;
    let state = match State::find(&repo) {
        None => return Err(Refusal::NoRebase),
        Some(state) => state,
    };
    // `git` accepts only the files that it does not track
    let left: Vec<RepoFilePath> = changes::uncommitted_files(worktree)
        .or_error()?
        .unstaged
        .into_iter()
        .filter(|file| return file.kind != ChangeKind::Added)
        .map(|file| return file.path)
        .collect();
    if !left.is_empty() {
        return Err(Refusal::NotStaged(left));
    }
    // Without a mark in the message, `git` reads the config
    let written = state.comment_mark();
    let mark = written.clone().unwrap_or_else(|| return config_mark(&repo));
    if state.asks_for_a_message() || state.loses_a_line(&repo, &mark) {
        return Err(Refusal::Message);
    }
    let start = state
        .branch()
        .zip(state.oid("orig-head"))
        .map(|(branch, tip)| return Start { branch, tip });
    let before = rebasing(&repo).map(|found| return found.number);
    let mut command = command(&repo);
    if written.is_some() {
        command.args(["-c", &format!("core.commentChar={mark}")]);
    }
    command.args(["rebase", "--continue"]);
    let result = run_git(&mut command);
    return rebase_outcome(worktree, result, start, before);
}

fn first_word(line: &str) -> &str {
    return line.split_whitespace().next().unwrap_or_default();
}

/// A character that starts no line of the messages: `git` takes the comments out of a message at "continue".
fn free_mark(repo: &Repository, plan: &Plan) -> Result<char, Refusal> {
    let commits = rebase::own_commits(repo, plan.tip, plan.onto_tip, false)
        .map_err(Refusal::Git)
        .or_error()?;
    let mut used = HashSet::new();
    for oid in commits {
        let commit = repo.find_commit(oid).map_err(Refusal::Git).or_error()?;
        let text = String::from_utf8_lossy(commit.message_bytes()).into_owned();
        used.extend(text.lines().filter_map(|line| return line.chars().next()));
    }
    return Ok(COMMENT_MARKS
        .into_iter()
        .find(|mark| return !used.contains(mark))
        .unwrap_or('#'));
}

fn has_conflicts(worktree: &WorktreePath) -> Result<bool, Refusal> {
    // A new repository: `git` changed the index on the disk
    let repo = git::open(worktree).or_error()?;
    let index = repo.index().map_err(Refusal::Git).or_error()?;
    return Ok(index.has_conflicts());
}

/// The move of a branch from its last commit before the rebase.
fn moved(repo: &Repository, start: Start) -> Option<Moved> {
    let new = repo
        .refname_to_id(start.branch.full().as_str())
        .ok()
        .or_none()?;
    return Some(Moved {
        branch: start.branch,
        new,
        old: start.tip,
    });
}

/// The branch at this commit, except the one of the rebase. A local branch comes first.
fn name_of(repo: &Repository, oid: Oid, rebased: Option<&BranchName>) -> String {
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
        || return git::short_id(oid),
        |candidate| return candidate.name,
    );
}

/// What a command of a rebase did. `start` is the branch, and its last commit before the rebase. `before` is the place
/// of the rebase before the command.
fn rebase_outcome(
    worktree: &WorktreePath,
    result: Result<(), Refusal>,
    start: Option<Start>,
    before: Option<usize>,
) -> Result<Outcome, Refusal> {
    let repo = git::open(worktree).or_error()?;
    let is_conflict = has_conflicts(worktree).or_error()?;
    // `git rerere` can resolve and stage all the files: the commit still waits for the user
    let is_at_a_commit = State::find(&repo).is_some_and(|state| return !state.is_at_a_command());
    match (rebasing(&repo), result) {
        // `git` ends with an error at a conflict
        (Some(stopped), Err(_))
            if is_conflict || (is_at_a_commit && before != Some(stopped.number)) =>
        {
            return Ok(Outcome::Stopped(Some(stopped)));
        }
        (_, Err(refusal)) => return Err(refusal),
        (Some(stopped), Ok(())) => return Ok(Outcome::Stopped(Some(stopped))),
        (None, Ok(())) => {}
    }
    return Ok(Outcome::Rebased(
        start.and_then(|found| return moved(&repo, found)),
    ));
}

fn run_git(command: &mut Command) -> Result<(), Refusal> {
    let ended = git_program::run(command).or_error()?;
    if ended.is_success {
        return Ok(());
    }
    let text = git_program::error_text(&ended.messages, "git failed, without a message");
    return Err(Refusal::Failed(text));
}

fn start_rebase(
    project: &ProjectPath,
    worktree: &WorktreePath,
    plan: &Plan,
) -> Result<Outcome, Refusal> {
    rebase::check_plan(&git::open_main(project).or_error()?, plan).or_error()?;
    let repo = git::open(worktree).or_error()?;
    let head = repo
        .find_reference("HEAD")
        .map_err(Refusal::Git)
        .or_error()?;
    if head.symbolic_target().ok().flatten() != Some(plan.branch.full().as_str()) {
        return Err(rebase::Refusal::Moved.into());
    }
    let onto = plan.onto.as_str();
    let last_skipped = plan
        .skipped
        .last()
        .map(|commit| return commit.oid.to_string());
    let mark = free_mark(&repo, plan).or_error()?;
    let mut command = command(&repo);
    command
        // As the rebase in memory: the other branches stay
        .args(["-c", "rebase.updateRefs=false"])
        .args(["-c", &format!("core.commentChar={mark}")])
        .args(["rebase", "--quiet", "--merge"]);
    match &last_skipped {
        None => command.arg(onto),
        Some(oid) => command.args(["--onto", onto, oid]),
    };
    let result = run_git(&mut command);
    return rebase_outcome(
        worktree,
        result,
        Some(Start {
            branch: plan.branch.clone(),
            tip: plan.tip,
        }),
        None,
    );
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::changes::ChangedFile;
    use crate::fixture::{
        TestHistory,
        branch_name,
        history,
        ref_name,
    };
    use crate::stage::{
        self,
        Action,
        Files,
    };

    /// A project whose branch `cart` is in its own worktree. Its second commit of three has a conflict with `main`.
    struct Shop {
        cart: WorktreePath,
        dir: TempDir,
    }

    impl Shop {
        fn continued(&self) -> Result<Outcome, Refusal> {
            return self.run(&Order::ContinueRebase(self.cart.clone()));
        }

        fn main(&self) -> WorktreePath {
            return WorktreePath::new(self.dir.path());
        }

        fn new() -> Self {
            return Self::with_message("count");
        }

        fn project(&self) -> ProjectPath {
            return ProjectPath::new(self.dir.path());
        }

        /// Corrects the file in conflict, as the user in their IDE.
        fn resolve(&self, text: &str) {
            write(&self.cart, "f", text);
            let files = changes::uncommitted_files(&self.cart).unwrap().unstaged;
            let order = stage::Order {
                action: Action::Stage,
                files: Files::One(files[0].clone()),
                worktree: self.cart.clone(),
            };
            assert_eq!(stage::apply(&order).unwrap(), 1);
        }

        fn run(&self, order: &Order) -> Result<Outcome, Refusal> {
            return run(&self.project(), order);
        }

        /// Starts the rebase that the check refuses.
        fn start(&self) -> Outcome {
            let project = self.project();
            let plan =
                rebase::plan(&project, &branch_name("cart"), &ref_name("refs/heads/main")).unwrap();
            let refusal = rebase::apply(&project, &plan).unwrap_err();
            assert!(
                matches!(&refusal, rebase::Refusal::Stopped(stop) if [stop.number, stop.total] == [2, 3]),
                "{refusal}"
            );
            return self
                .run(&Order::StartRebase(self.cart.clone(), plan))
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
            fs::write(dir.path().join(".git/info/exclude"), "cart\n").unwrap();
            git(&main, &["worktree", "add", "-b", "cart", "cart"]);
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
    fn a_rebase_goes_on_after_the_files_are_resolved() {
        let shop = Shop::new();
        let old = tip(&shop.cart, "cart");
        let other = tip(&shop.cart, "other");
        assert_eq!(shop.start(), Outcome::Stopped(Some(stopped())));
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
        assert_eq!(early.to_string(), "these files are not staged: f");
        write(&shop.cart, "f", "count and price");
        let resolved = changes::uncommitted_files(&shop.cart).unwrap().unstaged;
        assert_eq!(
            resolved[0].kind,
            ChangeKind::Conflicted { has_marks: false }
        );
        shop.resolve("count and price");
        write(&shop.cart, "notes", "a file that git does not track");
        let ended = shop.continued().unwrap();
        let moved = Moved {
            branch: branch_name("cart"),
            new: tip(&shop.cart, "HEAD"),
            old,
        };
        assert_eq!(ended, Outcome::Rebased(Some(moved)));
        assert_eq!(tip(&shop.cart, "HEAD~3"), tip(&shop.main(), "main"));
        assert_eq!(read(&shop.cart, "f"), "count and price");
        assert_eq!(tip(&shop.cart, "other"), other, "no other branch moves");
        let end = shop.continued().unwrap_err();
        assert!(matches!(end, Refusal::NoRebase), "{end}");
    }

    #[test]
    fn a_rebase_keeps_the_lines_that_look_like_a_comment() {
        let text = "count\n\n#12 is the ticket\nend\n";
        let shop = Shop::with_message(text);
        shop.start();
        shop.resolve("both");
        assert!(matches!(shop.continued(), Ok(Outcome::Rebased(_))));
        let repo = git::open(&shop.cart).unwrap();
        let commit = repo.find_commit(tip(&shop.cart, "HEAD~1")).unwrap();
        assert_eq!(commit.message().unwrap(), text);
        let terminal = Shop::with_message(text);
        let cart = git::open(&terminal.cart).unwrap();
        run_git(command(&cart).args(["rebase", "main"])).unwrap_err();
        terminal.resolve("both");
        let refusal = terminal.continued().unwrap_err();
        assert!(matches!(refusal, Refusal::Message), "{refusal}");
    }

    #[test]
    fn a_rebase_that_asks_for_a_message_is_not_continued() {
        let shop = Shop::new();
        shop.start();
        shop.resolve("both");
        let todo = shop
            .dir
            .path()
            .join(".git/worktrees/cart/rebase-merge/git-rebase-todo");
        let steps = fs::read_to_string(&todo).unwrap();
        for step in ["reword", "squash", "fixup -c"] {
            fs::write(&todo, steps.replacen("pick", step, 1)).unwrap();
            let refusal = shop.continued().unwrap_err();
            assert!(matches!(refusal, Refusal::Message), "{step}: {refusal}");
        }
        fs::write(&todo, steps).unwrap();
        let done = todo.with_file_name("done");
        let last = fs::read_to_string(&done).unwrap();
        fs::write(&done, "pick a\nsquash b\nfixup c\n").unwrap();
        let group = shop.continued().unwrap_err();
        assert!(matches!(group, Refusal::Message), "{group}");
        fs::write(&done, last).unwrap();
        assert!(matches!(shop.continued(), Ok(Outcome::Rebased(_))));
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
        git(&shop.cart, &["reset", "--quiet", "--hard", "ORIG_HEAD"]);
        assert!(matches!(shop.start(), Outcome::Stopped(Some(_))));
        let files = changes::uncommitted_files(&shop.cart).unwrap();
        assert_eq!(files.conflicts(), []);
        assert!(matches!(shop.continued(), Ok(Outcome::Rebased(_))));
    }

    #[test]
    fn a_rebase_with_a_fixup_goes_on_without_the_comments_of_git() {
        let shop = Shop::with_message("fixup! add");
        git(&shop.main(), &["config", "core.commentString", "//"]);
        // The conflict is at the second one: the first one leaves the comments of git in its commit
        git(&shop.cart, &["reset", "--quiet", "--hard", "HEAD~2"]);
        commit(&shop.cart, "add", "fixup! add");
        commit(&shop.cart, "f", "fixup! add");
        commit(&shop.cart, "last", "last");
        let repo = git::open(&shop.cart).unwrap();
        let mut start = command(&repo);
        start.args(["rebase", "--interactive", "--autosquash", "main"]);
        run_git(&mut start).unwrap_err();
        shop.resolve("both");
        assert!(matches!(shop.continued(), Ok(Outcome::Rebased(_))));
        let joined = repo.find_commit(tip(&shop.cart, "HEAD~1")).unwrap();
        assert_eq!(joined.message().unwrap(), "add\n");
        let other = Shop::new();
        git(&other.main(), &["config", "core.commentString", "//"]);
        let cart = git::open(&other.cart).unwrap();
        run_git(command(&cart).args(["rebase", "main"])).unwrap_err();
        other.resolve("both");
        assert!(matches!(other.continued(), Ok(Outcome::Rebased(_))));
        let picked = cart.find_commit(tip(&other.cart, "HEAD~1")).unwrap();
        assert_eq!(picked.message().unwrap(), "count\n");
    }

    #[test]
    fn a_resolution_without_a_change_drops_the_commit() {
        let shop = Shop::new();
        shop.start();
        shop.resolve("price");
        assert!(matches!(shop.continued(), Ok(Outcome::Rebased(_))));
        assert_eq!(tip(&shop.cart, "HEAD~2"), tip(&shop.main(), "main"));
    }

    #[test]
    fn a_started_rebase_leaves_out_the_commits_of_a_squash_merge() {
        let shop = Shop::new();
        // The two first commits of the branch, as one commit
        git(&shop.main(), &["reset", "--quiet", "--hard", "HEAD~1"]);
        write(&shop.main(), "add", "add");
        commit(&shop.main(), "f", "count");
        git(&shop.main(), &["add", "add"]);
        git(&shop.main(), &["commit", "--quiet", "--amend", "--no-edit"]);
        commit(&shop.main(), "last", "other");
        let onto = ref_name("refs/heads/main");
        let plan = rebase::plan(&shop.project(), &branch_name("cart"), &onto).unwrap();
        assert_eq!(plan.skipped.len(), 2);
        let order = Order::StartRebase(shop.cart.clone(), plan);
        let place = match shop.run(&order).unwrap() {
            Outcome::Stopped(Some(found)) => [found.number, found.total],
            Outcome::Aborted | Outcome::Applied | Outcome::Rebased(_) | Outcome::Stopped(None) => {
                [0, 0]
            }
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
            &["stash", "push", "--quiet", "--include-untracked"],
        );
        let main = shop.main();
        let repo = git::open(&main).unwrap();
        let [stash] = stash::list(&repo).unwrap().try_into().unwrap();
        let start = Order::ApplyStash(main.clone(), stash.clone());
        let abort = Order::AbortStash(main.clone(), stash.clone());
        write(&main, "notes", "work");
        let refused = shop.run(&start).unwrap_err().to_string();
        assert_eq!(refused, "the worktree has changes that are not committed");
        fs::remove_file(main.as_path().join("notes")).unwrap();
        let early = shop.run(&abort).unwrap_err();
        assert!(matches!(early, Refusal::NoConflict), "{early}");
        assert_eq!(shop.run(&start).unwrap(), Outcome::Stopped(None));
        assert!(read(&main, "f").contains("<<<<<<<"));
        write(&main, "mine", "a change of the user");
        assert_eq!(shop.run(&abort).unwrap(), Outcome::Aborted);
        assert_eq!(read(&main, "f"), "price");
        let left = changes::uncommitted_files(&main).unwrap().unstaged;
        assert_eq!(left.len(), 1, "{left:?}");
        assert_eq!(read(&main, "mine"), "a change of the user");
        fs::remove_file(main.as_path().join("mine")).unwrap();
        assert_eq!(shop.run(&start).unwrap(), Outcome::Stopped(None), "again");
        assert_eq!(stash::list(&repo).unwrap(), [stash], "the stash stays");
    }

    #[test]
    fn an_abort_puts_the_branch_and_the_files_back() {
        let shop = Shop::new();
        let old = tip(&shop.cart, "cart");
        let abort = Order::AbortRebase(shop.cart.clone());
        let early = shop.run(&abort).unwrap_err();
        assert!(matches!(early, Refusal::NoRebase), "{early}");
        shop.start();
        shop.resolve("both");
        write(&shop.main(), "f", "stash");
        git(&shop.main(), &["stash", "push", "--quiet"]);
        let main = git::open(&shop.main()).unwrap();
        let [saved] = stash::list(&main).unwrap().try_into().unwrap();
        let other = Order::AbortStash(shop.cart.clone(), saved);
        let stash = shop.run(&other).unwrap_err();
        assert!(matches!(stash, Refusal::NoConflict), "{stash}");
        assert_eq!(shop.run(&abort).unwrap(), Outcome::Aborted);
        assert_eq!(
            [tip(&shop.cart, "HEAD"), tip(&shop.cart, "cart")],
            [old, old]
        );
        assert_eq!(read(&shop.cart, "f"), "count");
        let repo = git::open(&shop.cart).unwrap();
        assert_eq!(rebasing(&repo), None);
    }

    fn commit(worktree: &WorktreePath, name: &str, text: &str) {
        write(worktree, name, text);
        git(worktree, &["add", name]);
        git(worktree, &["commit", "--quiet", "--message", text]);
    }

    fn git(worktree: &WorktreePath, words: &[&str]) {
        let repo = git::open(worktree).unwrap();
        run_git(command(&repo).args(words)).unwrap();
    }

    fn read(worktree: &WorktreePath, name: &str) -> String {
        return fs::read_to_string(worktree.as_path().join(name)).unwrap();
    }

    #[test]
    fn rebasing_reads_a_rebase_of_a_terminal() {
        for backend in ["--merge", "--apply"] {
            let shop = Shop::new();
            let repo = git::open(&shop.cart).unwrap();
            // An update of a branch counts as a commit
            git(&shop.cart, &["config", "rebase.updateRefs", "false"]);
            run_git(command(&repo).args(["rebase", backend, "main"])).unwrap_err();
            assert_eq!(rebasing(&repo), Some(stopped()), "{backend}");
            shop.resolve("both");
            let end = shop.continued().unwrap();
            assert!(
                matches!(end, Outcome::Rebased(Some(_))),
                "{backend}: {end:?}"
            );
        }
    }

    fn stopped() -> Rebasing {
        return Rebasing {
            branch: Some(branch_name("cart")),
            commit: Some("count".to_owned()),
            number: 2,
            onto: "main".to_owned(),
            total: 3,
        };
    }

    fn tip(worktree: &WorktreePath, name: &str) -> Oid {
        let repo = git::open(worktree).unwrap();
        return repo.revparse_single(name).unwrap().id();
    }

    fn write(worktree: &WorktreePath, name: &str, text: &str) {
        fs::write(worktree.as_path().join(name), text).unwrap();
    }
}
