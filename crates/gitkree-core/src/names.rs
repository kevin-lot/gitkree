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

/// The start of the full name of a local branch.
pub(crate) const LOCAL_PREFIX: &str = "refs/heads/";
/// The start of the full name of a branch of a remote.
pub(crate) const REMOTE_PREFIX: &str = "refs/remotes/";
/// The start of the full name of a tag.
pub(crate) const TAG_PREFIX: &str = "refs/tags/";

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
    pub fn full(&self) -> RefName {
        return RefName(format!("{LOCAL_PREFIX}{self}"));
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

/// The full name of a branch or of a tag, such as `refs/heads/feat/cart`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RefName(String);

impl RefName {
    #[must_use]
    pub fn as_str(&self) -> &str {
        return &self.0;
    }

    #[must_use]
    pub fn is_tag(&self) -> bool {
        return self.0.starts_with(TAG_PREFIX);
    }

    /// The local branch with this name. None for the name of another kind.
    #[must_use]
    pub fn local_branch(&self) -> Option<BranchName> {
        return self
            .0
            .strip_prefix(LOCAL_PREFIX)
            .map(|name| return BranchName(name.to_owned()));
    }

    /// Checks a full name.
    ///
    /// # Errors
    /// When git cannot store the name, or when it does not start with `refs/`.
    pub fn new(full: &str) -> Result<Self, InvalidName> {
        if full.starts_with("refs/") && Reference::is_valid_name(full) {
            return Ok(Self(full.to_owned()));
        }
        return Err(InvalidName(full.to_owned()));
    }

    /// The name of a branch as its remote has it.
    #[must_use]
    pub fn on_remote(remote: &RemoteName, branch: &BranchName) -> Self {
        return Self(format!("{REMOTE_PREFIX}{remote}/{branch}"));
    }

    /// The name with its remote, such as `origin/feat/cart`. None when it is not a branch of a remote.
    #[must_use]
    pub fn remote_branch(&self) -> Option<&str> {
        return self.0.strip_prefix(REMOTE_PREFIX);
    }

    /// The name without its start.
    #[must_use]
    pub fn short(&self) -> &str {
        return [LOCAL_PREFIX, REMOTE_PREFIX, TAG_PREFIX]
            .into_iter()
            .find_map(|prefix| return self.0.strip_prefix(prefix))
            .unwrap_or(&self.0);
    }
}

impl Display for RefName {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        return f.pad(&self.0);
    }
}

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
    pub fn full(&self) -> RefName {
        return RefName(format!("{TAG_PREFIX}{self}"));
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
            assert_eq!(branch.full().as_str(), format!("refs/heads/{name}"));
            assert_eq!(branch.full().local_branch(), Some(branch), "{name}");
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
    fn a_full_name_gives_its_short_name() {
        for (full, short) in [
            ("refs/heads/feat/cart", "feat/cart"),
            ("refs/remotes/origin/main", "origin/main"),
            ("refs/stash", "refs/stash"),
            ("refs/tags/v1", "v1"),
        ] {
            assert_eq!(RefName::new(full).unwrap().short(), short);
        }
        for name in ["", "HEAD", "main", "refs/heads/a b"] {
            assert_eq!(
                RefName::new(name),
                Err(InvalidName(name.to_owned())),
                "{name}"
            );
        }
        let (origin, main) = (
            RemoteName::new("origin").unwrap(),
            BranchName::new("main").unwrap(),
        );
        let on_remote = RefName::on_remote(&origin, &main);
        assert_eq!(on_remote.remote_branch(), Some("origin/main"));
        assert_eq!(on_remote.local_branch(), None);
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
        assert_eq!(tag.full().as_str(), "refs/tags/v1.2.0");
        for name in ["", "a b", "a:b"] {
            assert_eq!(
                TagName::new(name),
                Err(InvalidName(name.to_owned())),
                "{name}"
            );
        }
    }
}
