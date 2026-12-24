//! Creates a tag on a commit, and pushes it to a remote with the `git` program.

use git2::{
    ObjectType,
    Oid,
    Tag,
};
use gitkree_exit::OrError as _;

use crate::git::{
    self,
    OpenError,
};
use crate::names::RemoteName;
use crate::names::TagName;
use crate::paths::ProjectPath;
use crate::push;

/// Why a tag is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("{0} is not a valid name for a tag")]
    InvalidName(String),
    #[error(transparent)]
    Open(#[from] OpenError),
    /// The tag exists in the repository then.
    #[error("the tag is created, but not pushed: {0}")]
    Push(#[from] push::Refusal),
    #[error(
        "the tag is created, but not pushed: {0} has a tag with this name at a different commit"
    )]
    Taken(RemoteName),
}

/// A tag to create.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub at: Oid,
    pub name: TagName,
    /// The remote that gets the tag.
    pub remote: Option<RemoteName>,
}

/// Creates a lightweight tag. A tag with this name stays as it is.
///
/// # Errors
/// When the name is not valid, when the tag exists, or when the commit does not exist.
pub fn create(project: &ProjectPath, order: &Order) -> Result<(), Refusal> {
    let repo = git::open_main(project).or_error()?;
    if !Tag::is_valid_name(order.name.as_str()) {
        return Err(Refusal::InvalidName(order.name.to_string()));
    }
    let commit = repo
        .find_object(order.at, Some(ObjectType::Commit))
        .map_err(Refusal::Git)
        .or_error()?;
    return repo
        .tag_lightweight(order.name.as_str(), &commit, false)
        .map(drop)
        .map_err(Refusal::Git);
}

/// Pushes a tag to a remote. It blocks until the end of the push.
///
/// # Errors
/// When `git`, a hook or the server refuses.
pub fn push(project: &ProjectPath, name: &TagName, remote: &RemoteName) -> Result<(), Refusal> {
    let repo = git::open_main(project).or_error()?;
    let full = name.full();
    match push::send(&repo, remote, &[], &format!("{full}:{full}")) {
        // For a tag, git refuses only a name that the remote has
        Err(push::Refusal::Rejected) => return Err(Refusal::Taken(remote.clone())),
        Err(refusal) => return Err(refusal.into()),
        Ok(()) => return Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use git2::{
        Repository,
        Signature,
    };
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::{
        remote_name,
        tag_name,
    };

    #[test]
    fn a_tag_is_created_then_pushed_and_never_moved() {
        let dir = TempDir::new().unwrap();
        let server = Repository::init_bare(dir.path().join("server")).unwrap();
        let project = dir.path().join("shop");
        let repo = Repository::init(&project).unwrap();
        repo.remote("origin", server.path().to_str().unwrap())
            .unwrap();
        let tree = repo
            .find_tree(repo.index().unwrap().write_tree().unwrap())
            .unwrap();
        let ann = Signature::now("Ann", "ann@example.invalid").unwrap();
        let at = repo
            .commit(Some("HEAD"), &ann, &ann, "one", &tree, &[])
            .unwrap();
        let order = |name: &str| {
            return Order {
                at,
                name: tag_name(name),
                remote: None,
            };
        };
        create(&ProjectPath::new(&project), &order("v1")).unwrap();
        assert_eq!(repo.refname_to_id("refs/tags/v1").unwrap(), at);
        let again = create(&ProjectPath::new(&project), &order("v1")).unwrap_err();
        assert!(matches!(again, Refusal::Git(_)), "{again}");
        let invalid = create(&ProjectPath::new(&project), &order("-d")).unwrap_err();
        assert!(matches!(invalid, Refusal::InvalidName(_)), "{invalid}");
        push(
            &ProjectPath::new(&project),
            &tag_name("v1"),
            &remote_name("origin"),
        )
        .unwrap();
        assert_eq!(server.refname_to_id("refs/tags/v1").unwrap(), at);
        let refused = push(
            &ProjectPath::new(&project),
            &tag_name("v2"),
            &remote_name("origin"),
        )
        .unwrap_err();
        assert!(matches!(refused, Refusal::Push(_)), "{refused}");
        let next = repo.commit(None, &ann, &ann, "two", &tree, &[]).unwrap();
        let other = repo.find_object(next, None).unwrap();
        repo.tag_lightweight("v1", &other, true).unwrap();
        let taken = push(
            &ProjectPath::new(&project),
            &tag_name("v1"),
            &remote_name("origin"),
        )
        .unwrap_err();
        assert!(matches!(taken, Refusal::Taken(_)), "{taken}");
        assert_eq!(server.refname_to_id("refs/tags/v1").unwrap(), at);
    }
}
