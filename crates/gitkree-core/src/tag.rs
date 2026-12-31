//! Creates and deletes a tag. `origin` has the tags: the app writes there first, and the local tag is a copy.

use git2::ErrorCode;
use git2::ObjectType;
use git2::Oid;
use git2::Repository;
use git2::Tag;
use gitkree_exit::OrError as _;

use crate::fetch;
use crate::git;
use crate::git::OpenError;
use crate::names::RemoteName;
use crate::names::TagName;
use crate::paths::ProjectPath;
use crate::push;

/// Why a tag is refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error(transparent)]
    Fetch(#[from] fetch::Refusal),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    #[error("the repository does not have the tag any more")]
    Gone,
    #[error("{0} is not a valid name for a tag")]
    InvalidName(String),
    #[error("the tag moved on {0}: look at its new commit, then try again")]
    Moved(RemoteName),
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error(transparent)]
    Push(#[from] push::Refusal),
    #[error("{0} has a tag with this name at a different commit")]
    Taken(RemoteName),
}

/// A tag to delete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deletion {
    pub name: TagName,
    /// The remote that has the tag. None in a project without `origin`.
    pub remote: Option<RemoteName>,
}

/// A tag to create.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub at: Oid,
    pub name: TagName,
    /// The remote that gets the tag. None in a project without `origin`.
    pub remote: Option<RemoteName>,
}

/// Creates a lightweight tag on its remote, then its local copy. It blocks until the end of the push. A refusal of the
/// remote creates nothing.
///
/// # Errors
/// When the name is not valid, when the tag exists, when the commit does not exist, or when the push fails.
pub fn create(
    project: &ProjectPath,
    order: &Order,
) -> Result<(), Refusal> {
    let repo = git::open_main(project).or_error()?;
    if !Tag::is_valid_name(order.name.as_str()) {
        return Err(Refusal::InvalidName(
            order.name.to_string(),
        ));
    }
    let commit = repo
        .find_object(order.at, Some(ObjectType::Commit))
        .map_err(Refusal::Git)
        .or_error()?;
    match &order.remote {
        None => {}
        Some(remote) => push(&repo, order, remote).or_error()?,
    }
    // The remote accepted the tag: a local one with this name is an old copy
    return repo
        .tag_lightweight(
            order.name.as_str(),
            &commit,
            order.remote.is_some(),
        )
        .map(drop)
        .map_err(Refusal::Git);
}

/// Deletes a tag on its remote, then its local copy, and gives the object that it had. It blocks until the end of the
/// push. A refusal of the remote deletes nothing.
///
/// # Errors
/// When the repository does not have the tag, when it moved on the remote, or when the push fails.
pub fn delete(
    project: &ProjectPath,
    order: &Deletion,
) -> Result<Oid, Refusal> {
    let repo = git::open_main(project).or_error()?;
    let tip = target(&repo, &order.name).or_error()?.ok_or(Refusal::Gone);
    let old = tip.or_error()?;
    match &order.remote {
        None => {}
        Some(remote) => delete_on(project, &repo, order, remote, old).or_error()?,
    }
    match repo.find_reference(order.name.full().as_str()) {
        // The fetch of a tag that the remote did not have any more
        Err(error) if error.code() == ErrorCode::NotFound => return Ok(old),
        Err(error) => return Err(Refusal::Git(error)),
        Ok(mut copy) => return copy.delete().map(|()| return old).map_err(Refusal::Git),
    }
}

/// Deletes the tag on the remote, if it is still at `old` there. A remote without the tag is not an error.
fn delete_on(
    project: &ProjectPath,
    repo: &Repository,
    order: &Deletion,
    remote: &RemoteName,
    old: Oid,
) -> Result<(), Refusal> {
    let full = order.name.full();
    let lease = format!("--force-with-lease={full}:{old}");
    // A push of nothing deletes the tag
    match push::send(
        repo,
        remote,
        &[&lease],
        &format!(":{full}"),
    ) {
        Err(push::Refusal::Rejected) => {}
        Err(refusal) => return Err(refusal.into()),
        Ok(()) => return Ok(()),
    }
    // git gives the same refusal for a tag that moved and for one that is gone: the fetch tells which
    fetch::remote(project, remote).or_error()?;
    match target(repo, &order.name).or_error()? {
        None => return Ok(()),
        // The remote does not have it: a fetch that does not prune keeps the copy
        Some(found) if found == old => return Ok(()),
        Some(_) => return Err(Refusal::Moved(remote.clone())),
    }
}

/// Creates the tag on the remote.
fn push(
    repo: &Repository,
    order: &Order,
    remote: &RemoteName,
) -> Result<(), Refusal> {
    let spec = format!("{}:{}", order.at, order.name.full());
    match push::send(repo, remote, &[], &spec) {
        // For a tag, git refuses only a name that the remote has
        Err(push::Refusal::Rejected) => return Err(Refusal::Taken(remote.clone())),
        Err(refusal) => return Err(refusal.into()),
        Ok(()) => return Ok(()),
    }
}

/// The object of a local tag: a commit, or a tag with a message.
fn target(
    repo: &Repository,
    name: &TagName,
) -> Result<Option<Oid>, Refusal> {
    match repo.refname_to_id(name.full().as_str()) {
        Err(error) if error.code() == ErrorCode::NotFound => return Ok(None),
        Err(error) => return Err(Refusal::Git(error)),
        Ok(found) => return Ok(Some(found)),
    }
}

#[cfg(test)]
mod tests {
    use git2::Signature;
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::remote_name;
    use crate::fixture::tag_name;
    use crate::names::ORIGIN;

    const V1: &str = "refs/tags/v1";

    /// A project with two commits, and its `origin`, which has only the tags.
    struct Shop {
        commits: [Oid; 2],
        dir: TempDir,
        repo: Repository,
        server: Repository,
    }

    impl Shop {
        fn create(
            &self,
            name: &str,
            at: Oid,
        ) -> Result<(), Refusal> {
            let order = Order {
                at,
                name: tag_name(name),
                remote: Some(remote_name(ORIGIN)),
            };
            return create(&self.project(), &order);
        }

        fn delete(
            &self,
            name: &str,
        ) -> Result<Oid, Refusal> {
            let order = Deletion {
                name: tag_name(name),
                remote: Some(remote_name(ORIGIN)),
            };
            return delete(&self.project(), &order);
        }

        fn new() -> Self {
            let dir = TempDir::new().unwrap();
            let server = Repository::init_bare(dir.path().join("server")).unwrap();
            let repo = Repository::init(dir.path().join("shop")).unwrap();
            repo.remote(ORIGIN, server.path().to_str().unwrap()).unwrap();
            let commits = {
                let tree = repo.find_tree(repo.index().unwrap().write_tree().unwrap()).unwrap();
                let ann = Signature::now("Ann", "ann@example.invalid").unwrap();
                ["one", "two"].map(|text| return repo.commit(None, &ann, &ann, text, &tree, &[]).unwrap())
            };
            return Self {
                commits,
                dir,
                repo,
                server,
            };
        }

        fn project(&self) -> ProjectPath {
            return ProjectPath::new(self.dir.path().join("shop"));
        }

        /// The objects of the tag in the repository and on `origin`.
        fn tag(&self) -> [Option<Oid>; 2] {
            return [&self.repo, &self.server].map(|repo| return repo.refname_to_id(V1).ok());
        }
    }

    #[test]
    fn create_writes_on_origin_then_here_or_nowhere() {
        let shop = Shop::new();
        let [one, two] = shop.commits;
        shop.create("v1", one).unwrap();
        assert_eq!(shop.tag(), [Some(one), Some(one)]);
        let taken = shop.create("v1", two).unwrap_err();
        assert!(
            matches!(taken, Refusal::Taken(_)),
            "{taken}"
        );
        assert_eq!(shop.tag(), [Some(one), Some(one)]);
        let invalid = shop.create("-d", one).unwrap_err();
        assert!(
            matches!(invalid, Refusal::InvalidName(_)),
            "{invalid}"
        );
        shop.server.find_reference(V1).unwrap().delete().unwrap();
        shop.create("v1", two).unwrap();
        assert_eq!(
            shop.tag(),
            [Some(two), Some(two)],
            "the old copy moves"
        );
        shop.repo.remote_set_url(ORIGIN, "/no/such/repository").unwrap();
        let offline = shop.create("v2", one).unwrap_err();
        assert!(
            matches!(offline, Refusal::Push(_)),
            "{offline}"
        );
        assert!(shop.repo.find_reference("refs/tags/v2").is_err());
    }

    #[test]
    fn delete_removes_the_tag_of_origin_and_the_copy_or_nothing() {
        let shop = Shop::new();
        let [one, two] = shop.commits;
        shop.create("v1", one).unwrap();
        let url = shop.server.path().to_str().unwrap();
        shop.repo.remote_set_url(ORIGIN, "/no/such/repository").unwrap();
        let offline = shop.delete("v1").unwrap_err();
        assert!(
            matches!(offline, Refusal::Push(_)),
            "{offline}"
        );
        assert_eq!(shop.tag(), [Some(one), Some(one)]);
        shop.repo.remote_set_url(ORIGIN, url).unwrap();
        assert_eq!(shop.delete("v1").unwrap(), one);
        assert_eq!(shop.tag(), [None, None]);
        let gone = shop.delete("v1").unwrap_err();
        assert!(matches!(gone, Refusal::Gone), "{gone}");
        shop.create("v1", one).unwrap();
        shop.server.find_reference(V1).unwrap().delete().unwrap();
        assert_eq!(
            shop.delete("v1").unwrap(),
            one,
            "origin deleted it before"
        );
        assert_eq!(shop.tag(), [None, None]);
        // With this refspec, the fetch does not prune
        shop.repo
            .remote_add_fetch(ORIGIN, "+refs/notes/*:refs/notes/*")
            .unwrap();
        shop.create("v1", one).unwrap();
        shop.server.find_reference(V1).unwrap().delete().unwrap();
        assert_eq!(
            shop.delete("v1").unwrap(),
            one,
            "without a prune"
        );
        assert_eq!(shop.tag(), [None, None]);
        shop.create("v2", two).unwrap();
        shop.create("v1", one).unwrap();
        shop.server.reference(V1, two, true, "test").unwrap();
        let moved = shop.delete("v1").unwrap_err();
        assert!(
            matches!(moved, Refusal::Moved(_)),
            "{moved}"
        );
        assert_eq!(shop.tag(), [Some(two), Some(two)]);
    }

    #[test]
    fn without_a_remote_the_tag_is_only_here() {
        let shop = Shop::new();
        let [one, two] = shop.commits;
        let order = |at: Oid| {
            return Order {
                at,
                name: tag_name("v1"),
                remote: None,
            };
        };
        create(&shop.project(), &order(one)).unwrap();
        let again = create(&shop.project(), &order(two)).unwrap_err();
        assert!(
            matches!(again, Refusal::Git(_)),
            "{again}"
        );
        assert_eq!(shop.tag(), [Some(one), None]);
        let deletion = Deletion {
            name: tag_name("v1"),
            remote: None,
        };
        assert_eq!(
            delete(&shop.project(), &deletion).unwrap(),
            one
        );
        assert_eq!(shop.tag(), [None, None]);
    }
}
