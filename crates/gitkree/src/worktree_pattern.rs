//! The pattern of the folder of a new worktree: a path with the names `{branch}` and `{project}`.

use std::env;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

use gitkree_core::paths::ProjectPath;
use gitkree_core::paths::WorktreePath;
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

/// A pattern that is correct: it has `{branch}` and no unknown word, and `~` is only in a `~/` at the start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WorktreePattern(String);

impl WorktreePattern {
    #[cfg(test)]
    pub(crate) fn as_str(&self) -> &str {
        return &self.0;
    }

    /// The folder of a new worktree of the project. `name` takes the place of `{branch}`. A path that is not
    /// full starts in the folder of the project.
    pub(crate) fn folder(
        &self,
        project: &ProjectPath,
        name: &str,
    ) -> Result<WorktreePath, PatternError> {
        return self.resolve(project, name, env::home_dir());
    }

    pub(crate) fn new(text: &str) -> Result<Self, PatternError> {
        if text.starts_with('~') && !text.starts_with("~/") {
            return Err(PatternError::Home);
        }
        let mut has_branch = false;
        let mut rest = text;
        while let Some((_, after)) = rest.split_once('{') {
            let (word, next) = after
                .split_once('}')
                .ok_or_else(|| return PatternError::Unknown(format!("{{{after}")))
                .or_error()?;
            match word {
                "branch" => has_branch = true,
                "project" => {}
                _ => {
                    return Err(PatternError::Unknown(format!(
                        "{{{word}}}"
                    )));
                }
            }
            rest = next;
        }
        if has_branch {
            return Ok(Self(text.to_owned()));
        }
        return Err(PatternError::NoBranch);
    }

    /// A pattern that gives a folder on this computer: one without a home folder cannot use `~/`.
    pub(crate) fn usable(text: &str) -> Result<Self, PatternError> {
        let pattern = Self::new(text).or_error()?;
        pattern.folder(&ProjectPath::new("/project"), "branch").or_error()?;
        return Ok(pattern);
    }

    fn resolve(
        &self,
        project: &ProjectPath,
        name: &str,
        home: Option<PathBuf>,
    ) -> Result<WorktreePath, PatternError> {
        let (base, rest) = match self.0.strip_prefix("~/") {
            None => (
                project.as_path().to_path_buf(),
                self.0.as_str(),
            ),
            Some(rest) => (
                home.ok_or(PatternError::Home).or_error()?,
                rest.trim_start_matches('/'),
            ),
        };
        let project_name = project.as_path().file_name().unwrap_or_default().to_string_lossy();
        // The branch goes in last: a name that contains `{project}` or `{branch}` stays as it is
        let parts: Vec<String> = rest
            .split(BRANCH)
            .map(|part| return part.replace(PROJECT, &project_name))
            .collect();
        return Ok(WorktreePath::new(normal(
            &base.join(parts.join(name)),
        )));
    }
}

impl Default for WorktreePattern {
    fn default() -> Self {
        return Self(DEFAULT.to_owned());
    }
}

/// The name of the folder of a branch.
pub(crate) fn directory(branch: &str) -> String {
    return branch.replace('/', "-");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_with_a_pattern_stays_as_it_is() {
        let pattern = WorktreePattern::new("/t/{project}/{branch}").unwrap();
        let folder = ProjectPath::new("/{branch}");
        let found = pattern.resolve(&folder, "{project}", None);
        assert_eq!(
            found,
            Ok(WorktreePath::new(
                "/t/{branch}/{project}"
            ))
        );
    }

    #[test]
    fn a_pattern_gives_the_folder_of_a_worktree() {
        for (pattern, expected) in [
            (
                DEFAULT,
                "/dev/.worktrees/shop/feat-cart",
            ),
            (
                "../.worktrees/{project}-{branch}",
                "/dev/.worktrees/shop-feat-cart",
            ),
            (
                "~/trees/{project}/{branch}",
                "/home/ann/trees/shop/feat-cart",
            ),
            (
                "~//trees/{branch}",
                "/home/ann/trees/feat-cart",
            ),
            ("/trees/./{branch}/", "/trees/feat-cart"),
            (
                "trees/{branch}",
                "/dev/shop/trees/feat-cart",
            ),
        ] {
            assert_eq!(
                at(pattern),
                Ok(WorktreePath::new(expected)),
                "{pattern}"
            );
        }
    }

    #[test]
    fn a_wrong_pattern_gives_its_reason() {
        let unknown = |text: &str| return PatternError::Unknown(text.to_owned());
        for (pattern, expected) in [
            ("", PatternError::NoBranch),
            ("~", PatternError::Home),
            ("~bob/{branch}", PatternError::Home),
            (
                "/trees/{project}",
                PatternError::NoBranch,
            ),
            (
                "/trees/{branch}/{name}",
                unknown("{name}"),
            ),
            ("/trees/{branch", unknown("{branch")),
        ] {
            assert_eq!(at(pattern), Err(expected), "{pattern}");
        }
        let of_home = WorktreePattern::new("~/{branch}").unwrap();
        let no_home = of_home.resolve(
            &ProjectPath::new("/dev/shop"),
            "a",
            None,
        );
        assert_eq!(no_home, Err(PatternError::Home));
    }

    fn at(pattern: &str) -> Result<WorktreePath, PatternError> {
        let home = Some(PathBuf::from("/home/ann"));
        return WorktreePattern::new(pattern).or_error()?.resolve(
            &ProjectPath::new("/dev/shop"),
            "feat-cart",
            home,
        );
    }
}
