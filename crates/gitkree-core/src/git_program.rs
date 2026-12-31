//! Runs the `git` program, for what libgit2 does not do: the network, the hooks and the signature.

use std::env;
use std::fs::File;
use std::io;
use std::io::BufReader;
use std::io::Read as _;
use std::io::Seek as _;
use std::io::Write as _;
use std::process::Command;
use std::process::Stdio;

use git2::Repository;
use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;

use crate::git_command;

/// The number of the lines of `git` that an error shows.
const MAX_LINES: usize = 3;
/// The app has no terminal: ssh must fail and not ask, and a dead connection must end.
const SSH_OPTIONS: &str = "-o BatchMode=yes -o ConnectTimeout=15 -o ServerAliveInterval=15";

/// Why `git` gives no result.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("cannot read the messages of git: {0}")]
    Output(#[source] io::Error),
    #[error("cannot start git: {0}")]
    Start(#[source] io::Error),
}

/// The end of a command.
pub(crate) struct Ended {
    pub is_success: bool,
    /// What the command wrote, its errors too.
    pub messages: String,
}

/// The end of a command whose output the app reads.
pub(crate) struct Read {
    pub is_success: bool,
    /// The errors, and the warnings of ssh.
    pub messages: String,
    pub output: String,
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

/// The error of `git` and the lines before it, on one line and without the passwords of the URLs. The
/// warnings of ssh come first, and the advice of `git` comes after its error. `default` is for no message.
pub(crate) fn error_text(
    messages: &str,
    default: &str,
) -> String {
    let lines: Vec<&str> = messages.lines().filter(|line| return !line.trim().is_empty()).collect();
    let end = lines
        .iter()
        .position(|line| return is_end(line))
        .map_or(lines.len(), |position| {
            return position.saturating_add(1);
        });
    let words: Vec<String> = lines
        .iter()
        .take(end)
        .skip(end.saturating_sub(MAX_LINES))
        .flat_map(|line| return line.split_whitespace())
        .map(without_password)
        .collect();
    if words.is_empty() {
        return default.to_owned();
    }
    return words.join(" ");
}

/// A text as a file, for the input of a command: `git` can end before it reads all of it.
pub(crate) fn input(text: &str) -> Result<File, io::Error> {
    let mut file = tempfile::tempfile().or_error()?;
    file.write_all(text.as_bytes()).or_error()?;
    file.rewind().or_error()?;
    return Ok(file);
}

/// A `git` command that uses the network. The app has no terminal: `git` and `ssh` must fail and not ask.
pub(crate) fn network_command(repo: &Repository) -> Command {
    let mut network = command(repo);
    network
        // A dead HTTPS connection must end
        .args([
            "-c",
            "http.lowSpeedLimit=1",
            "-c",
            "http.lowSpeedTime=120",
        ])
        .env("GIT_ASKPASS", "")
        .env("GIT_TERMINAL_PROMPT", "0")
        // The errors are in English: `error_text` reads them. The hooks keep the locale of the user
        .env("LANGUAGE", "C")
        .stdin(Stdio::null());
    let configured = configured_ssh(repo);
    // GIT_SSH is a program without options: git uses it only without a command
    if configured.is_some() || env::var_os("GIT_SSH").is_none() {
        network.env(
            "GIT_SSH_COMMAND",
            ssh_command(configured.as_deref()),
        );
    }
    return network;
}

/// Runs a command whose output the app reads. The user does not see it as the last command.
pub(crate) fn read(command: &mut Command) -> Result<Read, RunError> {
    // Not a pipe, as in `run_as`
    let output = tempfile::tempfile().map_err(RunError::Output).or_error()?;
    let messages = tempfile::tempfile().map_err(RunError::Output).or_error()?;
    let status = command
        .stdout(output.try_clone().map_err(RunError::Output).or_error()?)
        .stderr(messages.try_clone().map_err(RunError::Output).or_error()?)
        .status()
        .map_err(RunError::Start)
        .or_error()?;
    return Ok(Read {
        is_success: status.success(),
        messages: written(messages).or_error()?,
        output: written(output).or_error()?,
    });
}

/// Runs the command and waits for its end.
pub(crate) fn run(command: &mut Command) -> Result<Ended, RunError> {
    return run_as(command, None);
}

/// Runs the command as [`run`]. The user sees `words` in place of its words after the folder.
pub(crate) fn run_as(
    command: &mut Command,
    words: Option<Vec<String>>,
) -> Result<Ended, RunError> {
    // Not a pipe: a program that stays in the background would keep it open
    let messages = tempfile::tempfile().map_err(RunError::Output).or_error()?;
    let stdout = messages.try_clone().map_err(RunError::Output).or_error()?;
    let stderr = messages.try_clone().map_err(RunError::Output).or_error()?;
    let status = command
        .stdout(stdout)
        .stderr(stderr)
        .status()
        .map_err(RunError::Start)
        .or_error()?;
    git_command::record(command, words);
    return Ok(Ended {
        is_success: status.success(),
        messages: written(messages).or_error()?,
    });
}

/// A `git` command that can sign. The app has no terminal: a key with a passphrase must fail, or ask in a window.
pub(crate) fn signing_command(repo: &Repository) -> Command {
    let mut signing = command(repo);
    signing.env("SSH_ASKPASS_REQUIRE", "force").env_remove("GPG_TTY");
    return signing;
}

/// Removes the user and the password of a URL.
pub(crate) fn without_password(word: &str) -> String {
    let (start, rest) = match word.split_once("://") {
        None => return word.to_owned(),
        Some(parts) => parts,
    };
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let place = host.rsplit_once('@').map_or(host, |(_, place)| return place);
    return format!("{start}://{place}{path}");
}

/// The SSH command that the user chose. `git` reads its config itself: libgit2 does not know all the
/// conditions of `includeIf`.
fn configured_ssh(repo: &Repository) -> Option<String> {
    return env::var("GIT_SSH_COMMAND").ok().or_else(|| {
        let output = command(repo)
            .args(["config", "--get", "core.sshCommand"])
            .stdin(Stdio::null())
            .output()
            .ok()
            .or_none()?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        return (!text.is_empty()).then_some(text);
    });
}

/// True for the line that ends the message: the error of `git`, or the end of a refused push.
fn is_end(line: &str) -> bool {
    return line.starts_with("fatal:") || line.starts_with("error: failed to push");
}

/// The SSH command of the user, with the options that stop the questions.
fn ssh_command(configured: Option<&str>) -> String {
    return format!(
        "{} {SSH_OPTIONS}",
        configured.unwrap_or("ssh")
    );
}

/// The text that a command wrote in a file.
fn written(mut file: File) -> Result<String, RunError> {
    let mut bytes = Vec::new();
    file.rewind().map_err(RunError::Output).or_error()?;
    BufReader::new(file)
        .read_to_end(&mut bytes)
        .map_err(RunError::Output)
        .or_error()?;
    return Ok(String::from_utf8_lossy(&bytes).into_owned());
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::ConfigLevel;
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn configured_ssh_reads_an_include_with_a_condition_on_the_url() {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path().join("clone")).unwrap();
        let include = dir.path().join("include");
        fs::write(
            &include,
            "[core]\n\tsshCommand = ssh -i work\n",
        )
        .unwrap();
        let mut config = repo.config().unwrap().open_level(ConfigLevel::Local).unwrap();
        config
            .set_str(
                "includeIf.hasconfig:remote.*.url:git@example.invalid:work/**.path",
                include.to_str().unwrap(),
            )
            .unwrap();
        repo.remote(
            "origin",
            "git@example.invalid:work/a.git",
        )
        .unwrap();
        assert_eq!(
            configured_ssh(&repo).as_deref(),
            Some("ssh -i work")
        );
    }

    #[test]
    fn error_text_has_the_error_and_no_password() {
        assert_eq!(
            error_text(
                "fatal: Authentication failed for 'https://ann:secret@example.invalid/a.git/'\n",
                ""
            ),
            "fatal: Authentication failed for 'https://example.invalid/a.git/'"
        );
        assert_eq!(
            error_text("one\n\ntwo\nthree\nfour\n", ""),
            "two three four"
        );
        let refused = "** WARNING: one\n** two\n** three\n\
            ann@example.invalid: Permission denied (publickey).\r\n\
            fatal: Could not read from remote repository.\n\n\
            Please make sure you have the correct access rights\n";
        assert_eq!(
            error_text(refused, ""),
            "** three ann@example.invalid: Permission denied (publickey). \
             fatal: Could not read from remote repository."
        );
        assert_eq!(error_text("\n", "nothing"), "nothing");
        let hook = "To https://example.invalid/a.git\n ! [remote rejected] a -> a (hook declined)\n\
            error: failed to push some refs to 'https://ann:secret@example.invalid/a.git'\nhint: one\n";
        assert_eq!(
            error_text(hook, ""),
            "To https://example.invalid/a.git ! [remote rejected] a -> a (hook declined) \
             error: failed to push some refs to 'https://example.invalid/a.git'"
        );
    }

    #[test]
    fn ssh_command_keeps_the_command_of_the_user() {
        assert_eq!(
            ssh_command(None),
            format!("ssh {SSH_OPTIONS}")
        );
        assert_eq!(
            ssh_command(Some("ssh -i key")),
            format!("ssh -i key {SSH_OPTIONS}")
        );
    }
}
