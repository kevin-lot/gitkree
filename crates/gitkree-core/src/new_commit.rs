//! Writes a commit that no branch has yet. libgit2 does not sign: when the user signs, `git` writes it.

use std::io;

use git2::Commit;
use git2::Oid;
use git2::Repository;
use git2::Signature;
use git2::Time;
use git2::Tree;
use gitkree_exit::OrError as _;

use crate::git_program;
use crate::git_program::RunError;

/// Why a commit is not written.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("cannot give the message to git: {0}")]
    Message(#[source] io::Error),
    #[error(transparent)]
    Run(#[from] RunError),
    /// The message of `git`, for example about a key that it does not find.
    #[error("cannot sign the commit: {0}")]
    Sign(String),
}

/// A commit to write.
pub(crate) struct NewCommit<'commit> {
    pub author: &'commit Signature<'commit>,
    pub committer: &'commit Signature<'commit>,
    pub message: &'commit str,
    pub parent: &'commit Commit<'commit>,
    pub tree: &'commit Tree<'commit>,
}

impl NewCommit<'_> {
    /// Writes the commit, with a signature when the config asks for one.
    pub(crate) fn write<'repo>(
        &self,
        repo: &'repo Repository,
    ) -> Result<Commit<'repo>, WriteError> {
        let oid = match signs(repo) {
            Signing::Off => self.write_plain(repo).map_err(WriteError::Git).or_error()?,
            Signing::On => self.write_signed(repo).or_error()?,
        };
        return repo.find_commit(oid).map_err(WriteError::Git);
    }

    fn write_plain(
        &self,
        repo: &Repository,
    ) -> Result<Oid, git2::Error> {
        return repo.commit(
            None,
            self.author,
            self.committer,
            self.message,
            self.tree,
            &[self.parent],
        );
    }

    /// `git` reads the format and the key in the config of the user.
    fn write_signed(
        &self,
        repo: &Repository,
    ) -> Result<Oid, WriteError> {
        let input = git_program::input(self.message)
            .map_err(WriteError::Message)
            .or_error()?;
        let mut command = git_program::signing_command(repo);
        command
            // The message is a text of Rust, whatever the config tells
            .args(["-c", "i18n.commitEncoding=UTF-8"])
            .args(["commit-tree", "--gpg-sign", "-p"])
            .arg(self.parent.id().to_string())
            .arg(self.tree.id().to_string())
            // The errors are in English: `error_text` reads them
            .env("LANGUAGE", "C")
            .stdin(input);
        for (role, person) in [
            ("AUTHOR", self.author),
            ("COMMITTER", self.committer),
        ] {
            let name = person.name().map_err(WriteError::Git).or_error()?;
            let email = person.email().map_err(WriteError::Git).or_error()?;
            command
                .env(
                    format!("GIT_{role}_DATE"),
                    date(person.when()),
                )
                .env(format!("GIT_{role}_EMAIL"), email)
                .env(format!("GIT_{role}_NAME"), name);
        }
        // Not kept as the last command: the user sees the equivalent of the full action
        let read = git_program::read(&mut command).or_error()?;
        if !read.is_success {
            return Err(WriteError::Sign(
                git_program::error_text(&read.messages, "git gives no reason"),
            ));
        }
        return Oid::from_str(read.output.trim()).map_err(WriteError::Git);
    }
}

/// The choice of the user in `commit.gpgsign`, for GPG and for SSH.
enum Signing {
    Off,
    On,
}

/// A time as `git` reads it: the seconds, and the time zone in hours and minutes.
fn date(time: Time) -> String {
    let minutes = time.offset_minutes().unsigned_abs();
    return format!(
        "@{} {}{:02}{:02}",
        time.seconds(),
        time.sign(),
        minutes.div_euclid(60),
        minutes.rem_euclid(60)
    );
}

fn signs(repo: &Repository) -> Signing {
    let is_on = repo
        .config()
        .and_then(|config| return config.get_bool("commit.gpgsign"))
        .unwrap_or(false);
    if is_on {
        return Signing::On;
    }
    return Signing::Off;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::TestHistory;
    use crate::fixture::history;
    use crate::fixture::is_signed;
    use crate::fixture::sign;

    #[test]
    fn a_missing_key_gives_the_message_of_git() {
        let TestHistory {
            commits: [first, _],
            dir: _dir,
            repo,
        } = history();
        sign(&repo);
        let key = repo.path().join("missing.pub");
        repo.config()
            .unwrap()
            .set_str("user.signingkey", key.to_str().unwrap())
            .unwrap();
        let error = write(&repo, first).unwrap_err();
        assert!(
            matches!(&error, WriteError::Sign(text) if text.contains("missing.pub")),
            "{error}"
        );
    }

    #[test]
    fn a_signed_commit_is_the_same_as_the_plain_one() {
        let TestHistory {
            commits: [first, _],
            dir: _dir,
            repo,
        } = history();
        let plain = write(&repo, first).unwrap();
        sign(&repo);
        repo.config()
            .unwrap()
            .set_str("i18n.commitEncoding", "ISO-8859-1")
            .unwrap();
        let signed = write(&repo, first).unwrap();
        assert!(!is_signed(&repo, plain.id()) && is_signed(&repo, signed.id()));
        let without_signature = |commit: &Commit<'_>| {
            let mut is_in_signature = false;
            return commit
                .raw_header()
                .unwrap()
                .lines()
                .filter(|line| {
                    is_in_signature = line.starts_with("gpgsig") || (is_in_signature && line.starts_with(' '));
                    return !is_in_signature;
                })
                .map(str::to_owned)
                .collect::<Vec<_>>();
        };
        assert_eq!(
            without_signature(&signed),
            without_signature(&plain)
        );
        assert_eq!(
            signed.message_raw_bytes(),
            plain.message_raw_bytes()
        );
    }

    /// Writes a commit after `parent`, with a time zone on each side and no line feed at the end.
    fn write(
        repo: &Repository,
        parent: Oid,
    ) -> Result<Commit<'_>, WriteError> {
        let person = |name: &str, seconds: i64, offset: i32| {
            return Signature::new(
                name,
                "test@example.invalid",
                &Time::new(seconds, offset),
            )
            .map_err(WriteError::Git);
        };
        let parent = repo.find_commit(parent).map_err(WriteError::Git).or_error()?;
        let new = NewCommit {
            author: &person("Zoé", 1000, -210_i32).or_error()?,
            committer: &person("Ann", 2000, 60_i32).or_error()?,
            message: "fix: café\n\n# not a comment  ",
            parent: &parent,
            tree: &parent.tree().map_err(WriteError::Git).or_error()?,
        };
        return new.write(repo);
    }
}
