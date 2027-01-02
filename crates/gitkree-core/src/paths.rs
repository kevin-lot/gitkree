//! The folders and the files that identify something, each kind with its type: the compiler refuses one in the
//! place of another. A path of git or of the user can be anything: the types check nothing.

use std::fmt;
use std::fmt::Display;
use std::fmt::Formatter;
use std::path::Path;
use std::path::PathBuf;

/// A folder where git keeps its data: the common `.git` folder of a project, or the one of a linked
/// worktree.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GitFolder(PathBuf);

impl GitFolder {
    #[must_use = "it only reads a value"]
    pub fn as_path(&self) -> &Path {
        return &self.0;
    }

    pub fn new<P>(path: P) -> Self
    where
        P: Into<PathBuf>,
    {
        return Self(path.into());
    }
}

impl Display for GitFolder {
    fn fmt(
        &self,
        f: &mut Formatter<'_>,
    ) -> fmt::Result {
        return self.0.display().fmt(f);
    }
}

/// The folder of a project: the root of its main worktree, as a scan or git gives it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Deserialize, serde::Serialize)]
#[serde(transparent)]
pub struct ProjectPath(PathBuf);

impl ProjectPath {
    #[must_use = "it only reads a value"]
    pub fn as_path(&self) -> &Path {
        return &self.0;
    }

    /// The main worktree of the project.
    #[must_use = "it only makes a value"]
    pub fn main_worktree(&self) -> WorktreePath {
        return WorktreePath(self.0.clone());
    }

    pub fn new<P>(path: P) -> Self
    where
        P: Into<PathBuf>,
    {
        return Self(path.into());
    }
}

impl Display for ProjectPath {
    fn fmt(
        &self,
        f: &mut Formatter<'_>,
    ) -> fmt::Result {
        return self.0.display().fmt(f);
    }
}

/// The path of a file in its repository, such as `src/main.rs`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RepoFilePath(PathBuf);

impl RepoFilePath {
    #[must_use = "it only reads a value"]
    pub fn as_path(&self) -> &Path {
        return &self.0;
    }

    pub fn new<P>(path: P) -> Self
    where
        P: Into<PathBuf>,
    {
        return Self(path.into());
    }
}

impl Display for RepoFilePath {
    fn fmt(
        &self,
        f: &mut Formatter<'_>,
    ) -> fmt::Result {
        return self.0.display().fmt(f);
    }
}

/// A folder of the user that has repositories.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(transparent)]
pub struct ScannedFolder(PathBuf);

impl ScannedFolder {
    #[must_use = "it only reads a value"]
    pub fn as_path(&self) -> &Path {
        return &self.0;
    }

    /// True for a project that is directly in the folder. Without a main worktree, the root of a project is its `.git`.
    #[must_use = "it only calculates a value"]
    pub fn has(
        &self,
        project: &ProjectPath,
    ) -> bool {
        let root = project.as_path();
        let folder = root.parent().filter(|_| return root.ends_with(".git")).unwrap_or(root);
        return folder.parent() == Some(&self.0);
    }

    /// The path to show: `~` takes the place of the home folder.
    #[must_use = "it only calculates a value"]
    pub fn name(
        &self,
        home: Option<&Path>,
    ) -> String {
        match home.and_then(|start| return self.0.strip_prefix(start).ok()) {
            None => return self.to_string(),
            Some(rest) if rest.as_os_str().is_empty() => return "~".to_owned(),
            Some(rest) => return format!("~/{}", rest.display()),
        }
    }

    pub fn new<P>(path: P) -> Self
    where
        P: Into<PathBuf>,
    {
        return Self(path.into());
    }
}

impl Display for ScannedFolder {
    fn fmt(
        &self,
        f: &mut Formatter<'_>,
    ) -> fmt::Result {
        return self.0.display().fmt(f);
    }
}

/// The root folder of a worktree, the main one or a linked one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorktreePath(PathBuf);

impl WorktreePath {
    #[must_use = "it only reads a value"]
    pub fn as_path(&self) -> &Path {
        return &self.0;
    }

    pub fn new<P>(path: P) -> Self
    where
        P: Into<PathBuf>,
    {
        return Self(path.into());
    }
}

impl Display for WorktreePath {
    fn fmt(
        &self,
        f: &mut Formatter<'_>,
    ) -> fmt::Result {
        return self.0.display().fmt(f);
    }
}

/// The files in one text, for the message of a refusal.
pub(crate) fn list(files: &[RepoFilePath]) -> String {
    let texts: Vec<String> = files.iter().map(ToString::to_string).collect();
    return texts.join(", ");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_of_a_folder_starts_at_the_home_folder() {
        let home = Some(Path::new("/home/ann"));
        for (folder, start, name) in [
            ("/home/ann/dev/work", home, "~/dev/work"),
            ("/home/ann", home, "~"),
            ("/home/anna/dev", home, "/home/anna/dev"),
            ("/home/ann/dev", None, "/home/ann/dev"),
        ] {
            assert_eq!(
                ScannedFolder::new(folder).name(start),
                name
            );
        }
    }
}
