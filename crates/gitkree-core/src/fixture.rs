//! The repositories and the files that the tests of more than one module use.

use git2::Repository;
use tempfile::TempDir;

use crate::names::{
    BranchName,
    RefName,
    RemoteName,
    TagName,
};

/// A file of a commit.
pub(crate) struct TestFile<'text> {
    pub name: &'text str,
    pub text: &'text str,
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

pub(crate) fn ref_name(full: &str) -> RefName {
    return RefName::new(full).unwrap();
}

pub(crate) fn remote_name(name: &str) -> RemoteName {
    return RemoteName::new(name).unwrap();
}

pub(crate) fn tag_name(name: &str) -> TagName {
    return TagName::new(name).unwrap();
}

pub(crate) const fn text_file<'text>(name: &'text str, text: &'text str) -> TestFile<'text> {
    return TestFile { name, text };
}
