//! The names of git, each kind with its type: the compiler refuses one in the place of another.
//! A type accepts each name that git can store.

use std::fmt::{
    self,
    Display,
    Formatter,
};

use git2::Reference;

use crate::git::LOCAL_PREFIX;

/// The short name of a branch, such as `feat/cart`: a local branch, or a branch of a remote.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BranchName(String);

impl BranchName {
    #[must_use]
    pub fn as_str(&self) -> &str {
        return &self.0;
    }

    /// The full name of the local branch.
    #[must_use]
    pub fn full(&self) -> String {
        return format!("{LOCAL_PREFIX}{self}");
    }

    /// Checks a name, without the start `refs/heads/`.
    ///
    /// # Errors
    /// When git cannot store the name.
    pub fn new(name: &str) -> Result<Self, InvalidName> {
        if Reference::is_valid_name(&format!("{LOCAL_PREFIX}{name}")) {
            return Ok(Self(name.to_owned()));
        }
        return Err(InvalidName(name.to_owned()));
    }
}

impl Display for BranchName {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        return f.pad(&self.0);
    }
}

/// A text that git cannot store as a name.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("\"{0}\" is not a valid name")]
pub struct InvalidName(pub String);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_has_each_name_that_git_can_store() {
        for name in ["main", "feat/cart", "-x", "HEAD", "été"] {
            let branch = BranchName::new(name).unwrap();
            assert_eq!(branch.as_str(), name);
            assert_eq!(branch.full(), format!("refs/heads/{name}"));
        }
        for name in ["", "a b", "a..b", "/a", "a/", "a.lock", "a:b"] {
            assert_eq!(
                BranchName::new(name),
                Err(InvalidName(name.to_owned())),
                "{name}"
            );
        }
    }
}
