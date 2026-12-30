//! The git repositories of a folder that the user chose: its folders, on one level only.

use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

use git2::Repository;
use gitkree_exit::OrError as _;

use crate::git;
use crate::paths::ProjectPath;
use crate::paths::ScannedFolder;

/// The folder of git at the root of a main worktree. A linked worktree and a submodule have a file with this name.
const GIT: &str = ".git";

/// Why a folder gives no list of repositories.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("cannot read {0}: {1}")]
    Read(ScannedFolder, #[source] io::Error),
    #[error("{0} is a repository: choose its parent folder")]
    Repository(ScannedFolder),
}

/// True for the main worktree of a repository.
#[must_use]
pub fn is_main_worktree(folder: &Path) -> bool {
    return folder.join(GIT).is_dir();
}

/// The repositories of a folder, in the order of their names. A symbolic link is not followed.
///
/// # Errors
///
/// [`Refusal`] when the system refuses to read the folder, or when the folder itself is a repository.
pub fn repositories(folder: &ScannedFolder) -> Result<Vec<ProjectPath>, Refusal> {
    if folder.as_path().join(GIT).exists() {
        return Err(Refusal::Repository(folder.clone()));
    }
    let refuse = |error| return Refusal::Read(folder.clone(), error);
    let mut found = Vec::new();
    for read in fs::read_dir(folder.as_path()).map_err(refuse).or_error()? {
        let entry = read.map_err(refuse).or_error()?;
        let is_folder = entry.file_type().is_ok_and(|kind| return kind.is_dir());
        let path = entry.path();
        if is_folder && is_main_worktree(&path) {
            found.push(path);
        }
    }
    found.sort_by_key(|path| {
        let name = path
            .file_name()
            .map(|name| return name.to_ascii_lowercase());
        return (name, path.clone());
    });
    return Ok(found.into_iter().filter_map(project).collect());
}

/// The project of a repository, with the root that its load gives. None when `core.worktree` puts the main worktree in a
/// folder that has no `.git`: git cannot open this root.
fn project(folder: PathBuf) -> Option<ProjectPath> {
    match Repository::open(&folder) {
        // The load tells why git refuses the folder
        Err(_) => return Some(ProjectPath::new(folder)),
        Ok(repo) => {
            let root = git::main_root(&repo);
            let can_open = repo.is_bare() || root.join(GIT).exists();
            return can_open.then(|| return ProjectPath::new(root));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(folder: &ScannedFolder) -> Vec<String> {
        return repositories(folder)
            .unwrap()
            .iter()
            .map(|project| {
                assert!(folder.has(project));
                let name = project.as_path().file_name().unwrap();
                return name.to_string_lossy().into_owned();
            })
            .collect();
    }

    #[test]
    fn repositories_are_the_main_worktrees_of_one_level() {
        let dir = tempfile::TempDir::new().unwrap();
        let folder = ScannedFolder::new(dir.path());
        assert_eq!(repositories(&folder).unwrap(), []);
        for path in [
            "website/.git",
            "Shop/.git",
            "old/kata/.git",
            "notes",
            "linked",
        ] {
            fs::create_dir_all(dir.path().join(path)).unwrap();
        }
        fs::write(dir.path().join("linked/.git"), "gitdir: ../shop").unwrap();
        fs::write(dir.path().join("file"), "").unwrap();
        assert_eq!(names(&folder), ["Shop", "website"]);
        let old = ScannedFolder::new(dir.path().join("old"));
        assert_eq!(names(&old), ["kata"]);
        assert!(!folder.has(&ProjectPath::new(dir.path().join("old/kata"))));
    }

    #[test]
    fn repositories_give_the_roots_that_git_can_open() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().canonicalize().unwrap();
        let [dev, home] = ["dev", "home"].map(|name| return real.join(name));
        fs::create_dir_all(&home).unwrap();
        let dotfiles = Repository::init(dev.join("dotfiles")).unwrap();
        let mut config = dotfiles.config().unwrap();
        config
            .set_str("core.worktree", &home.to_string_lossy())
            .unwrap();
        Repository::init_bare(dev.join("shop/.git")).unwrap();
        Repository::init(dev.join("website")).unwrap();
        let found = repositories(&ScannedFolder::new(dev.clone())).unwrap();
        let roots = [dev.join("shop/.git"), dev.join("website")].map(ProjectPath::new);
        assert_eq!(found, roots);
        for project in &found {
            assert!(ScannedFolder::new(dev.clone()).has(project));
            assert_eq!(git::load(project, 1).unwrap().path, *project);
        }
    }

    #[test]
    fn repositories_refuse_a_repository_and_a_missing_folder() {
        let dir = tempfile::TempDir::new().unwrap();
        let shop = dir.path().join("shop");
        let folder = ScannedFolder::new(shop.clone());
        let missing = repositories(&folder).unwrap_err();
        assert!(matches!(missing, Refusal::Read(..)), "{missing}");
        fs::create_dir_all(shop.join(GIT)).unwrap();
        let refused = repositories(&folder).unwrap_err();
        assert_eq!(
            refused.to_string(),
            format!("{folder} is a repository: choose its parent folder")
        );
    }
}
