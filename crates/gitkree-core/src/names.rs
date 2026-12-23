//! The names of git, each kind with its type: the compiler refuses one in the place of another.
//! A type accepts each name that git can store.

use std::fmt::{
    self,
    Display,
    Formatter,
};

use git2::{
    Reference,
    Remote,
};

use crate::git::LOCAL_PREFIX;
use crate::tag::TAG_PREFIX;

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

/// The name of a remote, such as `origin`. It can have a `/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteName(String);

impl RemoteName {
    #[must_use]
    pub fn as_str(&self) -> &str {
        return &self.0;
    }

    /// Checks a name.
    ///
    /// # Errors
    /// When git cannot store the name, for example the URL of a branch without a remote.
    pub fn new(name: &str) -> Result<Self, InvalidName> {
        if Remote::is_valid_name(name) {
            return Ok(Self(name.to_owned()));
        }
        return Err(InvalidName(name.to_owned()));
    }
}

impl Display for RemoteName {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        return f.pad(&self.0);
    }
}

/// The name of a tag, such as `v1.2.0`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagName(String);

impl TagName {
    #[must_use]
    pub fn as_str(&self) -> &str {
        return &self.0;
    }

    /// The full name of the tag.
    #[must_use]
    pub fn full(&self) -> String {
        return format!("{TAG_PREFIX}{self}");
    }

    /// Checks a name, without the start `refs/tags/`.
    ///
    /// # Errors
    /// When git cannot store the name.
    pub fn new(name: &str) -> Result<Self, InvalidName> {
        if Reference::is_valid_name(&format!("{TAG_PREFIX}{name}")) {
            return Ok(Self(name.to_owned()));
        }
        return Err(InvalidName(name.to_owned()));
    }
}

impl Display for TagName {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        return f.pad(&self.0);
    }
}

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

    #[test]
    fn a_remote_has_a_name_and_no_url() {
        for name in ["origin", "my/fork"] {
            assert_eq!(RemoteName::new(name).unwrap().as_str(), name);
        }
        for name in ["", ".", "a b", "https://example.invalid/me/repo.git"] {
            assert_eq!(
                RemoteName::new(name),
                Err(InvalidName(name.to_owned())),
                "{name}"
            );
        }
    }

    #[test]
    fn a_tag_has_each_name_that_git_can_store() {
        let tag = TagName::new("v1.2.0").unwrap();
        assert_eq!(tag.full(), "refs/tags/v1.2.0");
        for name in ["", "a b", "a:b"] {
            assert_eq!(
                TagName::new(name),
                Err(InvalidName(name.to_owned())),
                "{name}"
            );
        }
    }
}
