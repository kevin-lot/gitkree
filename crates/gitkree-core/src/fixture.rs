//! The repositories and the files that the tests of more than one module use.

use std::fs;
use std::path::Path;
use std::process::Command;

use git2::Oid;
use git2::Repository;
use git2::Signature;
use tempfile::TempDir;

use crate::names::BranchName;
use crate::names::RefName;
use crate::names::RemoteName;
use crate::names::TagName;

/// A file of a commit.
pub(crate) struct TestFile<'text> {
    pub name: &'text str,
    pub text: &'text str,
}

/// A repository with its two commits, the oldest one first.
pub(crate) struct TestHistory {
    pub commits: [Oid; 2],
    pub dir: TempDir,
    pub repo: Repository,
}

/// A clone and its server, two folders of `dir`: they go away with it.
pub(crate) struct TestRemote {
    pub clone: Repository,
    pub dir: TempDir,
    pub server: Repository,
}

/// A repository in `dir`: it goes away with it.
pub(crate) struct TestRepository {
    pub dir: TempDir,
    pub repo: Repository,
}

pub(crate) fn branch_name(name: &str) -> BranchName {
    return BranchName::new(name).unwrap();
}

/// A repository whose `main` has the commits `first` then `second`: each one writes the file `f`.
pub(crate) fn history() -> TestHistory {
    let dir = TempDir::new().unwrap();
    let repo = Repository::init(dir.path()).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    let author = Signature::now("Test", "test@example.com").unwrap();
    let mut parent = None;
    let mut oids = Vec::new();
    for text in ["first", "second"] {
        fs::write(dir.path().join("f"), text).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("f")).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let parents: Vec<_> = parent
            .map(|oid| return repo.find_commit(oid).unwrap())
            .into_iter()
            .collect();
        let parents: Vec<_> = parents.iter().collect();
        let oid = repo
            .commit(
                Some("HEAD"),
                &author,
                &author,
                text,
                &tree,
                &parents,
            )
            .unwrap();
        parent = Some(oid);
        oids.push(oid);
    }
    let [first, second] = oids.try_into().unwrap();
    return TestHistory {
        commits: [first, second],
        dir,
        repo,
    };
}

/// True for a commit with a signature of SSH.
pub(crate) fn is_signed(
    repo: &Repository,
    commit: Oid,
) -> bool {
    return repo
        .extract_signature(&commit, None)
        .is_ok_and(|parts| return parts.0.starts_with(b"-----BEGIN SSH SIGNATURE-----"));
}

pub(crate) fn ref_name(full: &str) -> RefName {
    return RefName::new(full).unwrap();
}

pub(crate) fn remote_name(name: &str) -> RemoteName {
    return RemoteName::new(name).unwrap();
}

/// Signs the next commits of the repository, with a new SSH key in its `.git` folder.
pub(crate) fn sign(repo: &Repository) {
    let key = repo.path().join("test-key");
    let made = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(made.success());
    let mut config = repo.config().unwrap();
    for (name, value) in [
        ("commit.gpgsign", "true"),
        ("gpg.format", "ssh"),
        ("gpg.ssh.program", "ssh-keygen"),
        ("user.signingkey", key.to_str().unwrap()),
    ] {
        config.set_str(name, value).unwrap();
    }
}

pub(crate) fn tag_name(name: &str) -> TagName {
    return TagName::new(name).unwrap();
}

pub(crate) const fn text_file<'text>(
    name: &'text str,
    text: &'text str,
) -> TestFile<'text> {
    return TestFile { name, text };
}
