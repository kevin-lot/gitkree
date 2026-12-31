//! A cherry-pick or a revert that `git` did not finish: the files that it keeps in the folder of the worktree.

use std::fs;
use std::io;
use std::path::PathBuf;

use git2::Oid;
use git2::Repository;
use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;

use crate::git;
use crate::resolve::Operation;
use crate::resolve::Progress;
use crate::squash;

/// The operations that `git` does with the same files.
const OPERATIONS: [Operation; 2] = [Operation::CherryPick, Operation::Revert];

/// A cherry-pick or a revert that waits for the user.
pub(crate) struct Sequence {
    folder: PathBuf,
    operation: Operation,
}

impl Sequence {
    /// The commit that waits for the user. None when they made the commit in a terminal.
    pub(crate) fn commit(&self) -> Option<Oid> {
        return self.oid(head_file(self.operation));
    }

    /// None when no cherry-pick and no revert is in progress.
    pub(crate) fn find(repo: &Repository) -> Option<Self> {
        let folder = repo.path().to_path_buf();
        let operation = OPERATIONS
            .into_iter()
            .find(|operation| return folder.join(head_file(*operation)).exists())
            .or_else(|| {
                // Without this file, the list still has the next commits
                let todo = fs::read_to_string(folder.join("sequencer/todo")).ok().or_none()?;
                let step = todo.split_whitespace().next().or_none()?;
                // The step of a cherry-pick is "pick"
                return OPERATIONS
                    .into_iter()
                    .find(|operation| return operation.name().ends_with(step));
            })
            .or_none()?;
        return Some(Self { folder, operation });
    }

    /// True when the branch has a commit that `git` did not make: "abort" would leave the branch where it is.
    pub(crate) fn has_other_commit(
        &self,
        repo: &Repository,
    ) -> bool {
        return self
            .oid("sequencer/abort-safety")
            .is_some_and(|last| return repo.refname_to_id("HEAD").ok() != Some(last));
    }

    /// The message of the next commit, with the comments of `git`.
    pub(crate) fn message(&self) -> String {
        return self.read("MERGE_MSG").unwrap_or_default();
    }

    pub(crate) fn progress(
        &self,
        repo: &Repository,
    ) -> Progress {
        let waiting = self.commit();
        let done = self.done(repo).unwrap_or_default();
        // The list starts with the commit that waits, also when the user made its commit
        let left = self.read("sequencer/todo").map_or(1, |todo| {
            return todo
                .lines()
                .filter(|line| return !line.trim().is_empty())
                .count()
                .saturating_sub(usize::from(waiting.is_none()));
        });
        let total = done.saturating_add(left).max(1);
        return Progress {
            branch: repo.head().ok().and_then(|head| return git::head_branch(&head)),
            commit: waiting
                .and_then(|oid| return repo.find_commit(oid).ok())
                .map(|found| return squash::summary(&found)),
            number: done.saturating_add(1).min(total),
            onto: None,
            operation: self.operation,
            total,
        };
    }

    /// The last commit of the branch before the first commit. A commit alone has no list: the branch did not move.
    pub(crate) fn start(
        &self,
        repo: &Repository,
    ) -> Option<Oid> {
        return self
            .oid("sequencer/head")
            .or_else(|| return repo.refname_to_id("HEAD").ok());
    }

    /// Puts the text of the user in place of the message of `git`. The names of the files in conflict stay.
    pub(crate) fn write_message(
        &self,
        text: &str,
        mark: char,
    ) -> Result<(), io::Error> {
        let hint = format!("{mark} Conflicts:");
        let written = self.message();
        let comments = written
            .lines()
            .skip_while(|line| return *line != hint)
            .collect::<Vec<_>>()
            .join("\n");
        let message = format!("{}\n\n{comments}\n", text.trim_end());
        return fs::write(self.folder.join("MERGE_MSG"), message);
    }

    /// The number of the commits that the branch got.
    fn done(
        &self,
        repo: &Repository,
    ) -> Result<usize, git2::Error> {
        let mut walk = repo.revwalk().or_error()?;
        walk.push_head().or_error()?;
        match self.start(repo) {
            None => {}
            Some(oid) => walk.hide(oid).or_error()?,
        }
        return Ok(walk.count());
    }

    fn oid(
        &self,
        file: &str,
    ) -> Option<Oid> {
        return self.read(file).or_none()?.trim().parse().ok();
    }

    fn read(
        &self,
        file: &str,
    ) -> Option<String> {
        return fs::read_to_string(self.folder.join(file)).ok();
    }
}

/// The file with the commit that waits for the user.
const fn head_file(operation: Operation) -> &'static str {
    match operation {
        Operation::CherryPick => return "CHERRY_PICK_HEAD",
        Operation::Rebase => return "REBASE_HEAD",
        Operation::Revert => return "REVERT_HEAD",
    }
}
