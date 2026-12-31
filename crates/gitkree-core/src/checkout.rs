//! Switches a worktree to a branch, as `git switch` does, and creates a worktree for a branch, as
//! `git worktree add` does. The checkout is safe: it refuses to lose a change that is not committed.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::iter;
use std::path::PathBuf;

use git2::Branch;
use git2::BranchType;
use git2::CheckoutNotificationType;
use git2::Commit;
use git2::Diff;
use git2::ObjectType;
use git2::Oid;
use git2::Repository;
use git2::RepositoryState;
use git2::Tree;
use git2::TreeWalkMode;
use git2::TreeWalkResult;
use git2::WorktreeAddOptions;
use git2::build::CheckoutBuilder;
use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;

use crate::git;
use crate::git::OpenError;
use crate::names::BranchName;
use crate::names::RefName;
use crate::names::Upstream;
use crate::names::WorktreeName;
use crate::paths;
use crate::paths::ProjectPath;
use crate::paths::RepoFilePath;
use crate::paths::WorktreePath;

/// Where a new worktree starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// The full name of a local or of a remote branch, as for [`switch`].
    Branch(RefName),
    /// A new branch at a commit.
    Commit { at: Oid, name: BranchName },
}

/// Why the switch is refused.
#[derive(Debug, thiserror::Error)]
pub enum SwitchError {
    /// The branch, and the folder of the worktree that has it.
    #[error("{0} is checked out in the worktree {1}")]
    CheckedOut(BranchName, WorktreePath),
    #[error("the changes that are not committed would be lost in: {}", paths::list(.0))]
    Conflicts(Vec<RepoFilePath>),
    /// The folder of a new worktree.
    #[error("cannot create the worktree {0}: the folder exists, or it has no name")]
    Folder(WorktreePath),
    #[error("git refuses: {}", .0.message())]
    Git(#[source] git2::Error),
    /// A merge, a rebase or another operation of git is not finished in the worktree.
    #[error("a {0} is in progress: finish it first")]
    InProgress(&'static str),
    #[error("{0} is not a valid name for a branch")]
    InvalidName(String),
    #[error("cannot make the folder {}: {source}", .folder.display())]
    MakeFolder { folder: PathBuf, source: io::Error },
    #[error("{0} is not a branch")]
    NotABranch(RefName),
    #[error(transparent)]
    Open(#[from] OpenError),
    /// The repository uses something that libgit2 does not know: a switch would write wrong files.
    #[error("the repository uses {0}: switch the branch with git")]
    Unsupported(&'static str),
}

/// The local branch to check out.
pub(crate) struct Target {
    /// The remote branch that the new local branch starts from, and its upstream.
    pub create: Option<RefName>,
    pub local: BranchName,
}

/// Creates a linked worktree in `folder`, and gives its local branch.
///
/// # Errors
/// When a worktree has the branch, or when the folder exists. Nothing changes then.
pub fn add_worktree(
    project: &ProjectPath,
    start: &Start,
    folder: &WorktreePath,
) -> Result<BranchName, SwitchError> {
    let repo = git::open_main(project).or_error()?;
    if is_sparse(&repo) {
        return Err(SwitchError::Unsupported(
            "a sparse checkout",
        ));
    }
    let target = start_target(&repo, start).or_error()?;
    match worktree_of(&repo, &target.local) {
        None => {}
        Some(worktree) => {
            return Err(SwitchError::CheckedOut(
                target.local,
                worktree,
            ));
        }
    }
    let refused = || return SwitchError::Folder(folder.clone());
    let folder_name = folder
        .as_path()
        .file_name()
        .and_then(|name| return name.to_str())
        .ok_or_else(refused)
        .or_error()?;
    if folder.as_path().symlink_metadata().is_ok() {
        return Err(refused());
    }
    let commit = start_commit(&repo, start, &target).or_error()?;
    if uses_filter(&repo, &commit) {
        return Err(SwitchError::Unsupported(
            "a filter of files, such as Git LFS",
        ));
    }
    // libgit2 makes the folder of the worktree, but not its parent
    let parent = folder.as_path().parent().unwrap_or(folder.as_path());
    fs::create_dir_all(parent)
        .map_err(|source| {
            return SwitchError::MakeFolder {
                folder: parent.to_path_buf(),
                source,
            };
        })
        .or_error()?;
    let is_created = create_start(&repo, start, &target, &commit).or_error()?;
    match add_linked(
        &repo,
        &target.local,
        &free_name(&repo, folder_name),
        folder,
    ) {
        Err(error) => {
            if is_created {
                delete_branch(&repo, &target.local);
            }
            return Err(SwitchError::Git(error));
        }
        Ok(()) => return Ok(target.local),
    }
}

/// The worktree, other than the main one, whose HEAD is the branch. As git, it reads the HEAD in the
/// `.git` folder: a worktree whose folder is missing keeps its branch until `git worktree prune`.
pub(crate) fn checked_out_elsewhere(
    repo: &Repository,
    local: &BranchName,
) -> Option<WorktreePath> {
    let expected = format!("ref: {}", local.full());
    let names = repo.worktrees().ok().or_none()?;
    return names.iter().flatten().find_map(|name| {
        let head_file = repo.path().join("worktrees").join(name).join("HEAD");
        let head = fs::read_to_string(head_file).ok().or_none()?;
        if head.trim() != expected {
            return None;
        }
        let worktree = repo.find_worktree(name).ok().or_none()?;
        return Some(WorktreePath::new(worktree.path()));
    });
}

/// Puts the files of the commit in the worktree of `repo`. It refuses to lose a change.
pub(crate) fn checkout(
    repo: &Repository,
    commit: &Commit<'_>,
) -> Result<(), SwitchError> {
    // libgit2 compares only the folder with HEAD: it would replace a change that is only in the index
    let staged = staged_conflicts(repo, commit).map_err(SwitchError::Git).or_error()?;
    if !staged.is_empty() {
        return Err(SwitchError::Conflicts(staged));
    }
    let mut conflicts: Vec<RepoFilePath> = Vec::new();
    let result = {
        let mut builder = CheckoutBuilder::new();
        builder
            .safe()
            .notify_on(CheckoutNotificationType::CONFLICT)
            .notify(|_, path, _, _, _| {
                match path {
                    None => {}
                    Some(conflict) => conflicts.push(RepoFilePath::new(conflict)),
                }
                return true;
            });
        repo.checkout_tree(commit.as_object(), Some(&mut builder))
    };
    match (result, conflicts.is_empty()) {
        (Err(_), false) => return Err(SwitchError::Conflicts(conflicts)),
        (Err(error), true) => return Err(SwitchError::Git(error)),
        (Ok(()), _) => return Ok(()),
    }
}

/// True when the worktree of `repo` has only a part of the files.
pub(crate) fn is_sparse(repo: &Repository) -> bool {
    return repo
        .config()
        .and_then(|config| return config.get_bool("core.sparseCheckout"))
        .unwrap_or(false);
}

/// The operation of git that is not finished. git refuses a switch then.
pub(crate) const fn operation(state: RepositoryState) -> Option<&'static str> {
    match state {
        RepositoryState::ApplyMailbox | RepositoryState::ApplyMailboxOrRebase => {
            return Some("git am");
        }
        RepositoryState::Bisect => return Some("bisect"),
        RepositoryState::CherryPick | RepositoryState::CherryPickSequence => {
            return Some("cherry-pick");
        }
        RepositoryState::Clean => return None,
        RepositoryState::Merge => return Some("merge"),
        RepositoryState::Rebase | RepositoryState::RebaseInteractive | RepositoryState::RebaseMerge => {
            return Some("rebase");
        }
        RepositoryState::Revert | RepositoryState::RevertSequence => return Some("revert"),
    }
}

/// True when the two paths are the same folder: a path of git can end with a `/`, or be a link.
pub(crate) fn same_folder(
    first: &WorktreePath,
    second: &WorktreePath,
) -> bool {
    if first == second {
        return true;
    }
    return fs::canonicalize(first.as_path()).is_ok_and(|real| {
        return fs::canonicalize(second.as_path()).is_ok_and(|other| return other == real);
    });
}

/// Switches the worktree in this folder to the full name of a branch, and gives the local branch.
/// A remote branch gives its local branch, which the switch can create.
///
/// # Errors
/// When the switch would lose a change that is not committed. Nothing changes then.
pub fn switch(
    project: &ProjectPath,
    worktree: &WorktreePath,
    full: &RefName,
) -> Result<BranchName, SwitchError> {
    let main = git::open_main(project).or_error()?;
    let repo = git::open(worktree).or_error()?;
    if is_sparse(&repo) {
        return Err(SwitchError::Unsupported(
            "a sparse checkout",
        ));
    }
    match operation(repo.state()) {
        None => {}
        Some(name) => return Err(SwitchError::InProgress(name)),
    }
    let target = target(&repo, full).or_error()?;
    // Only the main repository knows the HEAD of the main worktree
    match worktree_of(&main, &target.local) {
        None => {}
        Some(holder) if same_folder(&holder, worktree) => {}
        Some(holder) => {
            return Err(SwitchError::CheckedOut(
                target.local,
                holder,
            ));
        }
    }
    // The objects of the checkout must come from `repo`: libgit2 refuses the ones of `main`
    let commit = source_commit(&repo, &target, full).or_error()?;
    if uses_filter(&repo, &commit) {
        return Err(SwitchError::Unsupported(
            "a filter of files, such as Git LFS",
        ));
    }
    // Before the checkout: a branch that cannot be created changes no file
    let is_created = create_target(&repo, &target, &commit).or_error()?;
    match checkout(&repo, &commit) {
        Err(error) => {
            if is_created {
                delete_branch(&repo, &target.local);
            }
            return Err(error);
        }
        Ok(()) => {}
    }
    repo.set_head(target.local.full().as_str())
        .map_err(SwitchError::Git)
        .or_error()?;
    return Ok(target.local);
}

/// The branches of a switch to `full`, the full name of a local or of a remote branch.
pub(crate) fn target(
    repo: &Repository,
    full: &RefName,
) -> Result<Target, SwitchError> {
    let not_a_branch = || return SwitchError::NotABranch(full.clone());
    match full.local_branch() {
        None => {}
        Some(local) => {
            return Ok(Target { create: None, local });
        }
    }
    let short = full.remote_branch().ok_or_else(not_a_branch).or_error()?;
    let remote = repo
        .branch_remote_name(full.as_str())
        .map_err(SwitchError::Git)
        .or_error()?;
    let remote_name = remote.as_str().map_err(|_not_utf8| return not_a_branch()).or_error()?;
    let local = short
        .strip_prefix(remote_name)
        .and_then(|rest| return rest.strip_prefix('/'))
        .and_then(|name| return BranchName::new(name).ok())
        .ok_or_else(not_a_branch)
        .or_error()?;
    let create = repo
        .find_branch(local.as_str(), BranchType::Local)
        .is_err()
        .then(|| return full.clone());
    return Ok(Target { create, local });
}

/// True when a `.gitattributes` of HEAD or of the commit, or `info/attributes`, gives a file a filter
/// with a driver. libgit2 does not run the drivers: it would write the files without their filter.
pub(crate) fn uses_filter(
    repo: &Repository,
    commit: &Commit<'_>,
) -> bool {
    let drivers = filter_drivers(repo);
    if drivers.is_empty() {
        return false;
    }
    let tokens: Vec<String> = drivers.iter().map(|driver| return format!("filter={driver}")).collect();
    let has_filter = |text: &str| {
        return text
            .split_whitespace()
            .any(|token| return tokens.iter().any(|filter| return filter == token));
    };
    let info = fs::read_to_string(repo.commondir().join("info").join("attributes")).unwrap_or_default();
    let global = global_attributes(repo).map_or_default(|path| {
        return fs::read_to_string(path).unwrap_or_default();
    });
    let head = repo.head().and_then(|head| return head.peel_to_tree()).ok();
    let trees = [commit.tree().ok(), head];
    return has_filter(&info)
        || has_filter(&global)
        || trees
            .iter()
            .flatten()
            .any(|tree| return attributes_have(repo, tree, &has_filter));
}

/// The folder of the worktree that has the local branch: the main worktree, or a linked one. `repo` is
/// the main repository.
pub(crate) fn worktree_of(
    repo: &Repository,
    local: &BranchName,
) -> Option<WorktreePath> {
    let full = local.full();
    let is_main = repo.find_reference("HEAD").is_ok_and(|head| {
        return head.symbolic_target().ok().flatten() == Some(full.as_str());
    });
    // A bare repository has a HEAD but no folder: a linked worktree can have its branch
    return repo
        .workdir()
        .filter(|_| return is_main)
        .map(WorktreePath::new)
        .or_else(|| return checked_out_elsewhere(repo, local));
}

/// True when a `.gitattributes` of the tree has a text that `matches`.
/// Adds the linked worktree `name` in `folder`, with the local branch as its HEAD.
fn add_linked(
    repo: &Repository,
    local: &BranchName,
    name: &WorktreeName,
    folder: &WorktreePath,
) -> Result<(), git2::Error> {
    let reference = repo.find_reference(local.full().as_str()).or_error()?;
    let mut options = WorktreeAddOptions::new();
    options.reference(Some(&reference));
    repo.worktree(
        name.as_str(),
        folder.as_path(),
        Some(&options),
    )
    .or_error()?;
    return Ok(());
}

fn attributes_have(
    repo: &Repository,
    tree: &Tree<'_>,
    matches: &dyn Fn(&str) -> bool,
) -> bool {
    let mut found = false;
    let walk = tree.walk(TreeWalkMode::PreOrder, |_, entry| {
        let is_attributes = entry.name().ok() == Some(".gitattributes") && entry.kind() == Some(ObjectType::Blob);
        let text = is_attributes
            .then(|| return repo.find_blob(entry.id()).ok())
            .flatten()
            .map(|blob| return String::from_utf8_lossy(blob.content()).into_owned());
        found = text.is_some_and(|attributes| return matches(&attributes));
        if found {
            return TreeWalkResult::Abort;
        }
        return TreeWalkResult::Ok;
    });
    return match walk {
        Err(_) | Ok(()) => found,
    };
}

/// The paths of a diff.
fn changed_paths(diff: &Diff<'_>) -> BTreeSet<RepoFilePath> {
    return diff
        .deltas()
        .flat_map(|delta| {
            return [
                delta.old_file().path(),
                delta.new_file().path(),
            ];
        })
        .flatten()
        .map(RepoFilePath::new)
        .collect();
}

/// Creates a local branch that follows a remote branch.
fn create_branch(
    repo: &Repository,
    local: &BranchName,
    commit: &Commit<'_>,
    upstream: &Upstream,
) -> Result<(), SwitchError> {
    let mut branch = repo
        .branch(local.as_str(), commit, false)
        .map_err(SwitchError::Git)
        .or_error()?;
    return branch.set_upstream(Some(upstream.as_str())).map_err(SwitchError::Git);
}

/// Creates the branch of a new worktree, when it needs one, and tells if it does.
fn create_start(
    repo: &Repository,
    start: &Start,
    target: &Target,
    commit: &Commit<'_>,
) -> Result<bool, SwitchError> {
    match start {
        Start::Branch(_) => return create_target(repo, target, commit),
        Start::Commit { name, .. } => {
            return repo
                .branch(name.as_str(), commit, false)
                .map(|_| return true)
                .map_err(SwitchError::Git);
        }
    }
}

/// Creates the local branch of a remote branch, when the switch needs one, and tells if it does. A
/// branch that is half made is deleted.
fn create_target(
    repo: &Repository,
    target: &Target,
    commit: &Commit<'_>,
) -> Result<bool, SwitchError> {
    let upstream = match &target.create {
        None => return Ok(false),
        Some(upstream) => upstream,
    };
    match create_branch(
        repo,
        &target.local,
        commit,
        &Upstream::new(upstream.short()),
    ) {
        Err(error) => {
            delete_branch(repo, &target.local);
            return Err(error);
        }
        Ok(()) => return Ok(true),
    }
}

/// Deletes a branch that the switch created. A branch that stays is not an error: the user can
/// delete it.
fn delete_branch(
    repo: &Repository,
    local: &BranchName,
) {
    match repo.find_branch(local.as_str(), BranchType::Local) {
        Err(_) => {}
        Ok(mut branch) => {
            let _ignored = branch.delete();
        }
    }
}

/// The names of the filter drivers of the config, such as `lfs`: the ones with a command. A config
/// that cannot be read gives no driver.
fn filter_drivers(repo: &Repository) -> Vec<String> {
    return read_filter_drivers(repo).unwrap_or_default();
}

/// A name that no worktree of the repository has: the name of its folder, or this name with a number, as git does. Two
/// worktrees in different places can have folders with the same name.
fn free_name(
    repo: &Repository,
    folder_name: &str,
) -> WorktreeName {
    let known = repo.commondir().join("worktrees");
    let free = iter::once(folder_name.to_owned())
        .chain((1_u32..1000).map(|number| return format!("{folder_name}{number}")))
        .find(|name| return known.join(name).symlink_metadata().is_err())
        .unwrap_or_else(|| return folder_name.to_owned());
    return WorktreeName::new(free);
}

/// The global attributes file: `core.attributesFile`, or `git/attributes` in the XDG config folder.
fn global_attributes(repo: &Repository) -> Option<PathBuf> {
    let configured = repo
        .config()
        .and_then(|config| return config.get_path("core.attributesFile"))
        .ok();
    if configured.is_some() {
        return configured;
    }
    let xdg = git2::Config::find_xdg().ok().or_none()?;
    return xdg.parent().map(|folder| return folder.join("attributes"));
}

fn read_filter_drivers(repo: &Repository) -> Result<Vec<String>, git2::Error> {
    let mut config = repo.config().or_error()?;
    let snapshot = config.snapshot().or_error()?;
    let mut names = Vec::new();
    snapshot
        .entries(Some(r"^filter\..*\.(smudge|process)$"))
        .or_error()?
        .for_each(|entry| {
            let driver = entry
                .name()
                .ok()
                .and_then(|key| return key.strip_prefix("filter."))
                .and_then(|rest| return rest.rsplit_once('.'))
                .map(|(driver, _)| return driver.to_owned());
            names.extend(driver);
        })
        .or_error()?;
    return Ok(names);
}

/// The commit of the branch to check out: the local branch, or the remote branch of a new one.
fn source_commit<'repo>(
    repo: &'repo Repository,
    target: &Target,
    full: &RefName,
) -> Result<Commit<'repo>, SwitchError> {
    let source = match &target.create {
        None => target.local.full(),
        Some(_) => full.clone(),
    };
    return repo
        .find_reference(source.as_str())
        .and_then(|reference| return reference.peel_to_commit())
        .map_err(SwitchError::Git);
}

/// The files whose staged change the checkout of the commit would replace.
fn staged_conflicts(
    repo: &Repository,
    commit: &Commit<'_>,
) -> Result<Vec<RepoFilePath>, git2::Error> {
    // A HEAD without a commit has an empty tree
    let head = repo.head().and_then(|head| return head.peel_to_tree()).ok();
    let staged = repo.diff_tree_to_index(head.as_ref(), None, None).or_error()?;
    let mut lost = changed_paths(&staged);
    if lost.is_empty() {
        return Ok(Vec::new());
    }
    let tree = commit.tree().or_error()?;
    let received = repo.diff_tree_to_tree(head.as_ref(), Some(&tree), None).or_error()?;
    let different = repo.diff_tree_to_index(Some(&tree), None, None).or_error()?;
    for changed in [
        changed_paths(&received),
        changed_paths(&different),
    ] {
        lost.retain(|path| return changed.contains(path));
    }
    return Ok(lost.into_iter().collect());
}

/// The commit of a new worktree.
fn start_commit<'repo>(
    repo: &'repo Repository,
    start: &Start,
    target: &Target,
) -> Result<Commit<'repo>, SwitchError> {
    match start {
        Start::Branch(full) => return source_commit(repo, target, full),
        Start::Commit { at, .. } => return repo.find_commit(*at).map_err(SwitchError::Git),
    }
}

/// The local branch of a new worktree.
fn start_target(
    repo: &Repository,
    start: &Start,
) -> Result<Target, SwitchError> {
    match start {
        Start::Branch(full) => return target(repo, full),
        Start::Commit { name, .. } => {
            if !Branch::name_is_valid(name.as_str()).unwrap_or(false) {
                return Err(SwitchError::InvalidName(
                    name.to_string(),
                ));
            }
            return Ok(Target {
                create: None,
                local: name.clone(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use git2::Oid;
    use git2::Signature;
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::TestFile;
    use crate::fixture::TestRepository;
    use crate::fixture::branch_name;
    use crate::fixture::ref_name;
    use crate::fixture::text_file;

    #[test]
    fn a_branch_gets_a_new_worktree_in_the_folder() {
        let dir = TempDir::new().unwrap();
        let project = dir.path().join("project");
        let repo = Repository::init(&project).unwrap();
        repo.set_head("refs/heads/main").unwrap();
        let root = commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "main")],
            &[],
        );
        commit(
            &repo,
            "refs/heads/feat/x",
            &[text_file("a", "feature")],
            &[root],
        );
        let folder = dir.path().join("trees/project/feat-x");
        let local = add_worktree(
            &ProjectPath::new(&project),
            &branch("refs/heads/feat/x"),
            &WorktreePath::new(&folder),
        )
        .unwrap();
        assert_eq!(local, branch_name("feat/x"));
        assert_eq!(
            fs::read_to_string(folder.join("a")).unwrap(),
            "feature"
        );
        assert_eq!(
            worktree_of(&repo, &branch_name("feat/x")),
            Some(WorktreePath::new(folder.clone()))
        );
        let free = dir.path().join("free");
        let again = add_worktree(
            &ProjectPath::new(&project),
            &branch("refs/heads/feat/x"),
            &WorktreePath::new(&free),
        )
        .unwrap_err();
        assert!(
            matches!(again, SwitchError::CheckedOut(..)),
            "{again}"
        );
        let main = add_worktree(
            &ProjectPath::new(&project),
            &branch("refs/heads/main"),
            &WorktreePath::new(&free),
        )
        .unwrap_err();
        assert!(
            matches!(main, SwitchError::CheckedOut(..)),
            "{main}"
        );
        repo.branch(
            "other",
            &repo.find_commit(root).unwrap(),
            false,
        )
        .unwrap();
        let exists = add_worktree(
            &ProjectPath::new(&project),
            &branch("refs/heads/other"),
            &WorktreePath::new(&folder),
        )
        .unwrap_err();
        assert!(
            matches!(exists, SwitchError::Folder(_)),
            "{exists}"
        );
        let same_name = dir.path().join("elsewhere/feat-x");
        add_worktree(
            &ProjectPath::new(&project),
            &branch("refs/heads/other"),
            &WorktreePath::new(&same_name),
        )
        .unwrap();
        assert_eq!(
            worktree_of(&repo, &branch_name("other")),
            Some(WorktreePath::new(same_name))
        );
    }

    #[test]
    fn a_branch_of_a_worktree_without_its_folder_is_refused() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "main")],
            &[],
        );
        commit(
            &repo,
            "refs/heads/feature",
            &[text_file("a", "feature")],
            &[root],
        );
        let folder = dir.path().join("linked");
        let reference = repo.find_reference("refs/heads/feature").unwrap();
        let mut options = git2::WorktreeAddOptions::new();
        repo.worktree(
            "linked",
            &folder,
            Some(options.reference(Some(&reference))),
        )
        .unwrap();
        fs::remove_dir_all(&folder).unwrap();
        let error = switch(
            &ProjectPath::new(dir.path()),
            &WorktreePath::new(dir.path()),
            &ref_name("refs/heads/feature"),
        )
        .unwrap_err();
        assert!(
            matches!(error, SwitchError::CheckedOut(..)),
            "{error}"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("a")).unwrap(),
            "main"
        );
    }

    #[test]
    fn a_branch_of_another_worktree_is_refused() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "main")],
            &[],
        );
        repo.branch(
            "feature",
            &repo.find_commit(root).unwrap(),
            false,
        )
        .unwrap();
        let folder = dir.path().join("linked");
        let reference = repo.find_reference("refs/heads/feature").unwrap();
        let mut options = git2::WorktreeAddOptions::new();
        repo.worktree(
            "linked",
            &folder,
            Some(options.reference(Some(&reference))),
        )
        .unwrap();
        let error = switch(
            &ProjectPath::new(dir.path()),
            &WorktreePath::new(dir.path()),
            &ref_name("refs/heads/feature"),
        )
        .unwrap_err();
        assert!(
            matches!(&error, SwitchError::CheckedOut(branch, worktree) if branch.as_str() == "feature" && worktree.as_path().ends_with("linked")),
            "{error}"
        );
        assert_eq!(head(&repo), "refs/heads/main");
    }

    #[test]
    fn a_change_of_another_file_stays() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            "refs/heads/main",
            &[
                text_file("a", "main"),
                text_file("b", "b"),
            ],
            &[],
        );
        commit(
            &repo,
            "refs/heads/feature",
            &[
                text_file("a", "feature"),
                text_file("b", "b"),
            ],
            &[root],
        );
        fs::write(dir.path().join("b"), "mine").unwrap();
        assert_eq!(
            switch(
                &ProjectPath::new(dir.path()),
                &WorktreePath::new(dir.path()),
                &ref_name("refs/heads/feature")
            )
            .unwrap(),
            branch_name("feature")
        );
        assert_eq!(head(&repo), "refs/heads/feature");
        assert_eq!(
            fs::read_to_string(dir.path().join("a")).unwrap(),
            "feature"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("b")).unwrap(),
            "mine"
        );
    }

    #[test]
    fn a_change_that_the_switch_would_lose_is_refused() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "main")],
            &[],
        );
        commit(
            &repo,
            "refs/heads/feature",
            &[text_file("a", "feature")],
            &[root],
        );
        fs::write(dir.path().join("a"), "mine").unwrap();
        let error = switch(
            &ProjectPath::new(dir.path()),
            &WorktreePath::new(dir.path()),
            &ref_name("refs/heads/feature"),
        )
        .unwrap_err();
        assert!(
            matches!(&error, SwitchError::Conflicts(files) if files == &[RepoFilePath::new("a")]),
            "{error}"
        );
        assert_eq!(head(&repo), "refs/heads/main");
        assert_eq!(
            fs::read_to_string(dir.path().join("a")).unwrap(),
            "mine"
        );
    }

    #[test]
    fn a_commit_gets_a_new_worktree_with_a_new_branch() {
        let dir = TempDir::new().unwrap();
        let project = dir.path().join("project");
        let repo = Repository::init(&project).unwrap();
        repo.set_head("refs/heads/main").unwrap();
        let old = commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "old")],
            &[],
        );
        commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "new")],
            &[old],
        );
        let folder = dir.path().join("fix-typo");
        let start = |name: &str| {
            return Start::Commit {
                at: old,
                name: branch_name(name),
            };
        };
        let invalid = add_worktree(
            &ProjectPath::new(&project),
            &start("-x"),
            &WorktreePath::new(&folder),
        )
        .unwrap_err();
        assert!(
            matches!(invalid, SwitchError::InvalidName(_)),
            "{invalid}"
        );
        let local = add_worktree(
            &ProjectPath::new(&project),
            &start("fix/typo"),
            &WorktreePath::new(&folder),
        )
        .unwrap();
        assert_eq!(local, branch_name("fix/typo"));
        assert_eq!(
            fs::read_to_string(folder.join("a")).unwrap(),
            "old"
        );
        assert_eq!(
            repo.refname_to_id("refs/heads/fix/typo").unwrap(),
            old
        );
        let free = dir.path().join("free");
        repo.branch(
            "taken",
            &repo.find_commit(old).unwrap(),
            false,
        )
        .unwrap();
        let taken = add_worktree(
            &ProjectPath::new(&project),
            &start("taken"),
            &WorktreePath::new(&free),
        )
        .unwrap_err();
        assert!(
            matches!(taken, SwitchError::Git(_)),
            "{taken}"
        );
        repo.find_branch("taken", BranchType::Local).unwrap();
    }

    #[test]
    fn a_filter_driver_without_attributes_does_not_stop_the_switch() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "main")],
            &[],
        );
        commit(
            &repo,
            "refs/heads/feature",
            &[text_file("a", "feature")],
            &[root],
        );
        // As `git lfs install` writes it in the global config
        let mut config = repo.config().unwrap();
        config
            .set_str(
                "filter.lfs.process",
                "git-lfs filter-process",
            )
            .unwrap();
        assert_eq!(
            switch(
                &ProjectPath::new(dir.path()),
                &WorktreePath::new(dir.path()),
                &ref_name("refs/heads/feature")
            )
            .unwrap(),
            branch_name("feature")
        );
    }

    #[test]
    fn a_linked_worktree_switches_to_a_free_branch() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "main")],
            &[],
        );
        repo.branch(
            "feature",
            &repo.find_commit(root).unwrap(),
            false,
        )
        .unwrap();
        commit(
            &repo,
            "refs/heads/free",
            &[text_file("a", "free")],
            &[root],
        );
        let folder = dir.path().join("linked");
        let reference = repo.find_reference("refs/heads/feature").unwrap();
        let mut options = git2::WorktreeAddOptions::new();
        repo.worktree(
            "linked",
            &folder,
            Some(options.reference(Some(&reference))),
        )
        .unwrap();
        let taken = switch(
            &ProjectPath::new(dir.path()),
            &WorktreePath::new(&folder),
            &ref_name("refs/heads/main"),
        )
        .unwrap_err();
        assert!(
            matches!(&taken, SwitchError::CheckedOut(branch, _) if branch.as_str() == "main"),
            "{taken}"
        );
        assert_eq!(
            switch(
                &ProjectPath::new(dir.path()),
                &WorktreePath::new(&folder),
                &ref_name("refs/heads/free")
            )
            .unwrap(),
            branch_name("free")
        );
        let linked = Repository::open(&folder).unwrap();
        assert_eq!(head(&linked), "refs/heads/free");
        assert_eq!(
            fs::read_to_string(folder.join("a")).unwrap(),
            "free"
        );
        assert_eq!(
            head(&repo),
            "refs/heads/main",
            "the main worktree stays"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("a")).unwrap(),
            "main"
        );
    }

    #[test]
    fn a_merge_in_progress_is_refused() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "main")],
            &[],
        );
        let feature = commit(
            &repo,
            "refs/heads/feature",
            &[text_file("a", "feature")],
            &[root],
        );
        fs::write(
            repo.path().join("MERGE_HEAD"),
            format!("{feature}\n"),
        )
        .unwrap();
        let error = switch(
            &ProjectPath::new(dir.path()),
            &WorktreePath::new(dir.path()),
            &ref_name("refs/heads/feature"),
        )
        .unwrap_err();
        assert!(
            matches!(error, SwitchError::InProgress("merge")),
            "{error}"
        );
        assert_eq!(head(&repo), "refs/heads/main");
    }

    #[test]
    fn a_remote_branch_creates_a_local_branch_that_follows_it() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "main")],
            &[],
        );
        commit(
            &repo,
            "refs/remotes/origin/feat/x",
            &[text_file("a", "remote")],
            &[root],
        );
        repo.remote(
            "origin",
            "https://example.invalid/repo.git",
        )
        .unwrap();
        assert_eq!(
            switch(
                &ProjectPath::new(dir.path()),
                &WorktreePath::new(dir.path()),
                &ref_name("refs/remotes/origin/feat/x")
            )
            .unwrap(),
            branch_name("feat/x")
        );
        assert_eq!(head(&repo), "refs/heads/feat/x");
        assert_eq!(
            fs::read_to_string(dir.path().join("a")).unwrap(),
            "remote"
        );
        let branch = repo.find_branch("feat/x", BranchType::Local).unwrap();
        assert_eq!(
            branch.upstream().unwrap().name().unwrap(),
            "origin/feat/x"
        );
    }

    #[test]
    fn a_remote_branch_that_cannot_be_checked_out_creates_no_branch() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "main")],
            &[],
        );
        commit(
            &repo,
            "refs/remotes/origin/feature",
            &[text_file("a", "remote")],
            &[root],
        );
        repo.remote(
            "origin",
            "https://example.invalid/repo.git",
        )
        .unwrap();
        fs::write(dir.path().join("a"), "mine").unwrap();
        let error = switch(
            &ProjectPath::new(dir.path()),
            &WorktreePath::new(dir.path()),
            &ref_name("refs/remotes/origin/feature"),
        )
        .unwrap_err();
        assert!(
            matches!(error, SwitchError::Conflicts(_)),
            "{error}"
        );
        assert!(repo.find_branch("feature", BranchType::Local).is_err());
    }

    #[test]
    fn a_remote_branch_uses_the_local_branch_with_its_name() {
        let TestRepository { dir, repo } = repository();
        let root = commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "main")],
            &[],
        );
        commit(
            &repo,
            "refs/heads/feature",
            &[text_file("a", "local")],
            &[root],
        );
        commit(
            &repo,
            "refs/remotes/origin/feature",
            &[text_file("a", "remote")],
            &[root],
        );
        repo.remote(
            "origin",
            "https://example.invalid/repo.git",
        )
        .unwrap();
        switch(
            &ProjectPath::new(dir.path()),
            &WorktreePath::new(dir.path()),
            &ref_name("refs/remotes/origin/feature"),
        )
        .unwrap();
        assert_eq!(head(&repo), "refs/heads/feature");
        assert_eq!(
            fs::read_to_string(dir.path().join("a")).unwrap(),
            "local"
        );
    }

    #[test]
    fn a_sparse_checkout_or_a_filter_is_refused() {
        for (key, value, attributes) in [
            ("core.sparseCheckout", "true", ""),
            (
                "filter.lfs.process",
                "git-lfs filter-process",
                "*.bin filter=lfs -text",
            ),
        ] {
            let TestRepository { dir, repo } = repository();
            let root = commit(
                &repo,
                "refs/heads/main",
                &[text_file("a", "main")],
                &[],
            );
            let files = [
                text_file("a", "feature"),
                text_file(".gitattributes", attributes),
            ];
            commit(
                &repo,
                "refs/heads/feature",
                &files,
                &[root],
            );
            repo.config().unwrap().set_str(key, value).unwrap();
            let error = switch(
                &ProjectPath::new(dir.path()),
                &WorktreePath::new(dir.path()),
                &ref_name("refs/heads/feature"),
            )
            .unwrap_err();
            assert!(
                matches!(error, SwitchError::Unsupported(_)),
                "{key}: {error}"
            );
            assert_eq!(head(&repo), "refs/heads/main", "{key}");
        }
    }

    #[test]
    fn a_tag_is_not_a_branch() {
        let TestRepository { dir, repo } = repository();
        commit(
            &repo,
            "refs/heads/main",
            &[text_file("a", "main")],
            &[],
        );
        let error = switch(
            &ProjectPath::new(dir.path()),
            &WorktreePath::new(dir.path()),
            &ref_name("refs/tags/v1"),
        )
        .unwrap_err();
        assert!(
            matches!(error, SwitchError::NotABranch(_)),
            "{error}"
        );
    }

    fn branch(full: &str) -> Start {
        return Start::Branch(ref_name(full));
    }

    /// Writes a commit with these files on a ref, and gives its id. A commit on the ref of HEAD also
    /// puts its files in the worktree.
    fn commit(
        repo: &Repository,
        reference: &str,
        files: &[TestFile<'_>],
        parents: &[Oid],
    ) -> Oid {
        let mut builder = repo.treebuilder(None).unwrap();
        for TestFile { name, text } in files {
            let blob = repo.blob(text.as_bytes()).unwrap();
            builder.insert(name, blob, 0o100_644_i32).unwrap();
        }
        let tree = repo.find_tree(builder.write().unwrap()).unwrap();
        let author = Signature::now("Test", "test@example.com").unwrap();
        let commits: Vec<Commit<'_>> = parents
            .iter()
            .map(|parent| return repo.find_commit(*parent).unwrap())
            .collect();
        let links: Vec<&Commit<'_>> = commits.iter().collect();
        let oid = repo
            .commit(
                Some(reference),
                &author,
                &author,
                "test",
                &tree,
                &links,
            )
            .unwrap();
        if head(repo) == reference {
            repo.checkout_head(Some(CheckoutBuilder::new().force())).unwrap();
        }
        return oid;
    }

    fn head(repo: &Repository) -> String {
        let head = repo.find_reference("HEAD").unwrap();
        return head.symbolic_target().unwrap().unwrap().to_owned();
    }

    /// A repository whose HEAD is `main`.
    fn repository() -> TestRepository {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        repo.set_head("refs/heads/main").unwrap();
        return TestRepository { dir, repo };
    }
}
