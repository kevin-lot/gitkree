//! The pattern of the folder of a new worktree: a path with the names `{branch}` and `{project}`.

use gitkree_core::paths::{
    ProjectPath,
    WorktreePath,
};
use std::env;
use std::path::{
    Component,
    Path,
    PathBuf,
};

use gitkree_exit::OrError as _;

pub(crate) const BRANCH: &str = "{branch}";
pub(crate) const DEFAULT: &str = "../.worktrees/{project}/{branch}";
pub(crate) const PROJECT: &str = "{project}";

/// Why a pattern gives no folder.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum PatternError {
    #[error("Only ~/ gives a home folder")]
    Home,
    #[error("Add {{branch}}: each worktree needs its own folder")]
    NoBranch,
    #[error("Unknown pattern {0}")]
    Unknown(String),
}

/// The name of the folder of a branch.
pub(crate) fn directory(branch: &str) -> String {
    return branch.replace('/', "-");
}

/// The folder of a new worktree of the project. `name` takes the place of `{branch}`. A path that is not full
/// starts in the folder of the project.
pub(crate) fn folder(
    pattern: &str,
    project: &ProjectPath,
    name: &str,
) -> Result<WorktreePath, PatternError> {
    return resolve(pattern, project, name, env::home_dir());
}

/// The path with `~` in place of the home folder.
pub(crate) fn short_path(folder: &WorktreePath) -> String {
    return shorten(folder.as_path(), env::home_dir().as_deref());
}

/// Puts the names in the pattern. One pass: a name that contains `{branch}` stays as it is.
fn expand(pattern: &str, project: &str, name: &str) -> Result<String, PatternError> {
    let mut path = String::new();
    let mut has_branch = false;
    let mut rest = pattern;
    while let Some((before, after)) = rest.split_once('{') {
        path.push_str(before);
        let (word, next) = after
            .split_once('}')
            .ok_or_else(|| return PatternError::Unknown(format!("{{{after}")))
            .or_error()?;
        match word {
            "branch" => {
                has_branch = true;
                path.push_str(name);
            }
            "project" => path.push_str(project),
            _ => return Err(PatternError::Unknown(format!("{{{word}}}"))),
        }
        rest = next;
    }
    if !has_branch {
        return Err(PatternError::NoBranch);
    }
    path.push_str(rest);
    return Ok(path);
}

/// The path without `.` and `..`. The folder does not exist yet: the disk cannot give it.
fn normal(path: &Path) -> PathBuf {
    let mut found = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(_) | Component::Prefix(_) | Component::RootDir => {
                found.push(component);
            }
            Component::ParentDir => {
                found.pop();
            }
        }
    }
    return found;
}

fn resolve(
    pattern: &str,
    project: &ProjectPath,
    name: &str,
    home: Option<PathBuf>,
) -> Result<WorktreePath, PatternError> {
    let (base, rest) = match pattern.strip_prefix("~/") {
        None if pattern.starts_with('~') => return Err(PatternError::Home),
        None => (project.as_path().to_path_buf(), pattern),
        Some(rest) => (
            home.ok_or(PatternError::Home).or_error()?,
            rest.trim_start_matches('/'),
        ),
    };
    let project_name = project
        .as_path()
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let path = expand(rest, &project_name, name).or_error()?;
    return Ok(WorktreePath::new(normal(&base.join(path))));
}

fn shorten(path: &Path, home: Option<&Path>) -> String {
    return home
        .and_then(|folder| return path.strip_prefix(folder).ok())
        .map_or_else(
            || return path.display().to_string(),
            |rest| return format!("~/{}", rest.display()),
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_with_a_pattern_stays_as_it_is() {
        let found = resolve(
            "/t/{project}/{branch}",
            &ProjectPath::new("/{branch}"),
            "a",
            None,
        );
        assert_eq!(found, Ok(WorktreePath::new("/t/{branch}/a")));
    }

    #[test]
    fn a_pattern_gives_the_folder_of_a_worktree() {
        for (pattern, expected) in [
            (DEFAULT, "/dev/.worktrees/shop/feat-cart"),
            (
                "../.worktrees/{project}-{branch}",
                "/dev/.worktrees/shop-feat-cart",
            ),
            (
                "~/trees/{project}/{branch}",
                "/home/ann/trees/shop/feat-cart",
            ),
            ("~//trees/{branch}", "/home/ann/trees/feat-cart"),
            ("/trees/./{branch}/", "/trees/feat-cart"),
            ("trees/{branch}", "/dev/shop/trees/feat-cart"),
        ] {
            assert_eq!(at(pattern), Ok(WorktreePath::new(expected)), "{pattern}");
        }
    }

    #[test]
    fn a_wrong_pattern_gives_its_reason() {
        let unknown = |text: &str| return PatternError::Unknown(text.to_owned());
        for (pattern, expected) in [
            ("", PatternError::NoBranch),
            ("~", PatternError::Home),
            ("~bob/{branch}", PatternError::Home),
            ("/trees/{project}", PatternError::NoBranch),
            ("/trees/{branch}/{name}", unknown("{name}")),
            ("/trees/{branch", unknown("{branch")),
        ] {
            assert_eq!(at(pattern), Err(expected), "{pattern}");
        }
        let no_home = resolve("~/{branch}", &ProjectPath::new("/dev/shop"), "a", None);
        assert_eq!(no_home, Err(PatternError::Home));
    }

    fn at(pattern: &str) -> Result<WorktreePath, PatternError> {
        let home = Some(PathBuf::from("/home/ann"));
        return resolve(pattern, &ProjectPath::new("/dev/shop"), "feat-cart", home);
    }

    #[test]
    fn shorten_hides_the_home_folder() {
        let home = Some(Path::new("/home/ann"));
        assert_eq!(shorten(Path::new("/home/ann/dev/shop"), home), "~/dev/shop");
        assert_eq!(
            shorten(Path::new("/home/anna/shop"), home),
            "/home/anna/shop"
        );
        assert_eq!(shorten(Path::new("/dev/shop"), None), "/dev/shop");
    }
}
