//! The repositories and the files that the tests of more than one module use.

use git2::Repository;
use tempfile::TempDir;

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

pub(crate) const fn text_file<'text>(name: &'text str, text: &'text str) -> TestFile<'text> {
    return TestFile { name, text };
}
