//! Runs the `git` program, for what libgit2 does not do: the network, the hooks and the signature.

use std::io::{
    self,
    BufReader,
    Read as _,
    Seek as _,
};
use std::process::Command;

use git2::Repository;
use gitkree_exit::OrError as _;

/// The end of a command.
pub(crate) struct Ended {
    pub is_success: bool,
    /// What the command wrote, its errors too.
    pub messages: String,
}

/// Why `git` gives no result.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("cannot read the messages of git: {0}")]
    Output(#[source] io::Error),
    #[error("cannot start git: {0}")]
    Start(#[source] io::Error),
}

/// A `git` command in the worktree of the repository. The folder gives the repository, not the shell
/// that started the app.
pub(crate) fn command(repo: &Repository) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(repo.workdir().unwrap_or_else(|| return repo.path()))
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE");
    return command;
}

/// Runs the command and waits for its end.
pub(crate) fn run(command: &mut Command) -> Result<Ended, RunError> {
    // Not a pipe: a program that stays in the background would keep it open
    let mut messages = tempfile::tempfile().map_err(RunError::Output).or_error()?;
    let stdout = messages.try_clone().map_err(RunError::Output).or_error()?;
    let stderr = messages.try_clone().map_err(RunError::Output).or_error()?;
    let status = command
        .stdout(stdout)
        .stderr(stderr)
        .status()
        .map_err(RunError::Start)
        .or_error()?;
    let mut bytes = Vec::new();
    messages.rewind().map_err(RunError::Output).or_error()?;
    BufReader::new(messages)
        .read_to_end(&mut bytes)
        .map_err(RunError::Output)
        .or_error()?;
    return Ok(Ended {
        is_success: status.success(),
        messages: String::from_utf8_lossy(&bytes).into_owned(),
    });
}
