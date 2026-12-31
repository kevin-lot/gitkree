//! Finds the commits of a branch whose changes are already in a different branch.
//! A squash merge writes other ids: the same squash, in memory, must give the same files.

use crate::paths::RepoFilePath;
use std::collections::BTreeSet;
use std::slice;

use git2::Commit;
use git2::ErrorCode;
use git2::Oid;
use git2::Repository;
use git2::Sort;
use git2::Tree;
use gitkree_exit::OrError as _;

/// More than the one of the files of the project: git2 writes in the backend with the highest priority.
const MEMORY_PRIORITY: i32 = 1000;

/// A commit of a branch whose changes are already in the other branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The commit of the other branch that has the changes.
    pub into: Oid,
    pub oid: Oid,
    pub summary: String,
}

/// The first commits of a branch, as one change.
struct Prefix<'repo> {
    /// The files that they change.
    paths: BTreeSet<RepoFilePath>,
    tree: Tree<'repo>,
}

/// A commit that has the first commits of a branch.
struct Squash<'list> {
    /// The number of the commits that it has.
    count: usize,
    /// The candidates after it.
    later: &'list [Oid],
    oid: Oid,
}

/// The first commits of `commits` whose changes `onto` already has. `commits` are the ones that only the branch has,
/// the oldest first. A branch with a merge commit gives all of them or none: it has no first commits.
pub(crate) fn skipped(
    repo: &Repository,
    commits: &[Oid],
    onto: Oid,
) -> Vec<Skipped> {
    // A partial clone does not have all the files: the search then finds nothing, and prevents nothing
    return search_in_memory(repo, commits, onto).unwrap_or_default();
}

/// The summary of a commit, or an empty text.
pub(crate) fn summary(commit: &Commit<'_>) -> String {
    return commit.summary().ok().flatten().unwrap_or("").to_owned();
}

/// The commits that only `onto` has, the oldest first.
fn candidates(
    repo: &Repository,
    onto: Oid,
    branch: Oid,
) -> Result<Vec<Oid>, git2::Error> {
    let mut walk = repo.revwalk().or_error()?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::REVERSE).or_error()?;
    walk.push(onto).or_error()?;
    walk.hide(branch).or_error()?;
    return walk.collect();
}

/// The files that are different in two trees.
fn changed_paths(
    repo: &Repository,
    old: &Tree<'_>,
    new: &Tree<'_>,
) -> Result<BTreeSet<RepoFilePath>, git2::Error> {
    let diff = repo.diff_tree_to_tree(Some(old), Some(new), None).or_error()?;
    return Ok(diff
        .deltas()
        .flat_map(|delta| return [delta.old_file(), delta.new_file()])
        .filter_map(|file| return file.path().map(RepoFilePath::new))
        .collect());
}

/// The first commits of a branch without a merge that the candidates have.
fn first_commits(
    repo: &Repository,
    own: &[Commit<'_>],
    candidates: &[Oid],
) -> Result<Vec<Skipped>, git2::Error> {
    let first = match own.first() {
        None => return Ok(Vec::new()),
        Some(first) => first,
    };
    let mut base = first.parent(0).or_error()?.tree().or_error()?;
    let mut left = prefixes(repo, &base, own).or_error()?;
    let mut found: Vec<Skipped> = Vec::new();
    let mut later = candidates;
    while let Some(squash) = next_squash(repo, &base, &left, later).or_error()? {
        let rest = own.get(found.len()..).unwrap_or_default();
        found.extend(
            rest.iter()
                .take(squash.count)
                .map(|commit| return skip(commit, squash.oid)),
        );
        // A next squash has only the commits after these ones
        base = own
            .get(found.len().saturating_sub(1))
            .map_or_else(|| return Ok(base), Commit::tree)
            .or_error()?;
        left = prefixes(
            repo,
            &base,
            own.get(found.len()..).unwrap_or_default(),
        )
        .or_error()?;
        later = squash.later;
    }
    return Ok(found);
}

/// True when each commit is the only parent of the next one, and when the first one has a parent.
fn is_line(commits: &[Commit<'_>]) -> bool {
    return commits.iter().all(|commit| return commit.parent_count() == 1)
        && commits.iter().zip(commits.iter().skip(1)).all(|(commit, next)| {
            return next.parent_id(0).is_ok_and(|id| return id == commit.id());
        });
}

/// True when `squash` is reverted by one of the commits after it: the changes are not there any more.
fn is_reverted(
    repo: &Repository,
    squash: &Commit<'_>,
    later: &[Oid],
) -> Result<bool, git2::Error> {
    let before = squash.parent(0).or_error()?.tree().or_error()?;
    let after = squash.tree().or_error()?;
    let paths = changed_paths(repo, &before, &after).or_error()?;
    // A revert is the opposite change
    let opposite = [Prefix { paths, tree: before }];
    for oid in later {
        let commit = repo.find_commit(*oid).or_error()?;
        if squashed(repo, &after, &opposite, &commit).or_error()?.is_some() {
            return Ok(true);
        }
    }
    return Ok(false);
}

/// The first candidate that has the first commits of a branch, and that no later one reverts.
fn next_squash<'list>(
    repo: &Repository,
    base: &Tree<'_>,
    left: &[Prefix<'_>],
    candidates: &'list [Oid],
) -> Result<Option<Squash<'list>>, git2::Error> {
    for (position, oid) in candidates.iter().enumerate() {
        let commit = repo.find_commit(*oid).or_error()?;
        let count = match squashed(repo, base, left, &commit).or_error()? {
            None => continue,
            Some(count) => count,
        };
        let later = candidates.get(position.saturating_add(1)..).unwrap_or_default();
        if !is_reverted(repo, &commit, later).or_error()? {
            return Ok(Some(Squash {
                count,
                later,
                oid: *oid,
            }));
        }
    }
    return Ok(None);
}

/// Each number of the first commits, as one change after `base`.
fn prefixes<'repo>(
    repo: &'repo Repository,
    base: &Tree<'_>,
    commits: &[Commit<'repo>],
) -> Result<Vec<Prefix<'repo>>, git2::Error> {
    return commits
        .iter()
        .map(|commit| {
            let tree = commit.tree().or_error()?;
            let paths = changed_paths(repo, base, &tree).or_error()?;
            return Ok(Prefix { paths, tree });
        })
        .collect();
}

/// Does the work of [`skipped`]. It writes objects in `repo`.
fn search(
    repo: &Repository,
    commits: &[Oid],
    onto: Oid,
) -> Result<Vec<Skipped>, git2::Error> {
    let own: Vec<Commit<'_>> = commits
        .iter()
        .map(|oid| return repo.find_commit(*oid))
        .collect::<Result<_, _>>()
        .or_error()?;
    let last = match own.last() {
        None => return Ok(Vec::new()),
        Some(last) => last,
    };
    let candidates = candidates(repo, onto, last.id()).or_error()?;
    if is_line(&own) {
        return first_commits(repo, &own, &candidates);
    }
    let into = whole_branch(repo, last, onto, &candidates).or_error()?;
    return Ok(into.map_or_default(|oid| {
        return own.iter().map(|commit| return skip(commit, oid)).collect();
    }));
}

/// Does the search in a second handle of the project: its merges write objects, and they stay in memory.
fn search_in_memory(
    repo: &Repository,
    commits: &[Oid],
    onto: Oid,
) -> Result<Vec<Skipped>, git2::Error> {
    let memory = Repository::open(repo.path()).or_error()?;
    let objects = memory.odb().or_error()?;
    let _backend = objects.add_new_mempack_backend(MEMORY_PRIORITY).or_error()?;
    return search(&memory, commits, onto);
}

fn skip(
    commit: &Commit<'_>,
    into: Oid,
) -> Skipped {
    return Skipped {
        into,
        oid: commit.id(),
        summary: summary(commit),
    };
}

/// The number of the first commits that `squash` has. The largest number wins.
fn squashed(
    repo: &Repository,
    base: &Tree<'_>,
    left: &[Prefix<'_>],
    squash: &Commit<'_>,
) -> Result<Option<usize>, git2::Error> {
    if left.is_empty() || squash.parent_count() != 1 {
        return Ok(None);
    }
    let before = squash.parent(0).or_error()?.tree().or_error()?;
    let paths = changed_paths(
        repo,
        &before,
        &squash.tree().or_error()?,
    )
    .or_error()?;
    if paths.is_empty() {
        return Ok(None);
    }
    // Fast: most of the commits change other files
    if !left.iter().any(|prefix| return paths.is_subset(&prefix.paths)) {
        return Ok(None);
    }
    // Fast too: a file of the branch that nobody changed here means that its changes are not there
    let mut known = changed_paths(repo, base, &before).or_error()?;
    known.extend(paths.iter().cloned());
    for (position, prefix) in left.iter().enumerate().rev() {
        if !paths.is_subset(&prefix.paths) || !prefix.paths.is_subset(&known) {
            continue;
        }
        let mut index = repo.merge_trees(base, &before, &prefix.tree, None).or_error()?;
        if !index.has_conflicts() && index.write_tree_to(repo).or_error()? == squash.tree_id() {
            return Ok(Some(position.saturating_add(1)));
        }
    }
    return Ok(None);
}

/// The candidate that has all the changes of a branch, with its merge commits.
fn whole_branch(
    repo: &Repository,
    tip: &Commit<'_>,
    onto: Oid,
    candidates: &[Oid],
) -> Result<Option<Oid>, git2::Error> {
    let base = match repo.merge_base(tip.id(), onto) {
        Err(error) if error.code() == ErrorCode::NotFound => return Ok(None),
        Err(error) => return Err(error),
        Ok(oid) => repo.find_commit(oid).or_error()?.tree().or_error()?,
    };
    let branch = prefixes(repo, &base, slice::from_ref(tip)).or_error()?;
    let squash = next_squash(repo, &base, &branch, candidates).or_error()?;
    return Ok(squash.map(|found| return found.oid));
}

#[cfg(test)]
mod tests {
    use std::fs;

    use git2::Signature;
    use tempfile::TempDir;

    use super::*;
    use crate::fixture::TestRepository;

    /// The new text of a line, by its number.
    struct Change<'text> {
        line: usize,
        text: &'text str,
    }

    #[test]
    fn a_change_near_the_same_lines_does_not_hide_the_squash() {
        let TestRepository { dir: _dir, repo } = repository();
        let root = commit(&repo, &lines(&[]), &[]);
        let own = branch(
            &repo,
            root,
            &[&[at(10, "ten")], &[at(10, "TEN")]],
        );
        let near = commit(
            &repo,
            &lines(&[at(12, "twelve")]),
            &[root],
        );
        let squash = commit(
            &repo,
            &lines(&[at(10, "TEN"), at(12, "twelve")]),
            &[near],
        );
        assert_eq!(
            found(&repo, &own, squash),
            [squash, squash]
        );
    }

    #[test]
    fn a_different_change_of_the_same_file_is_not_a_squash() {
        let TestRepository { dir: _dir, repo } = repository();
        let root = commit(&repo, &lines(&[]), &[]);
        let own = branch(
            &repo,
            root,
            &[&[at(10, "ten")], &[at(10, "TEN")]],
        );
        let rival = commit(
            &repo,
            &lines(&[at(10, "rival")]),
            &[root],
        );
        let near = commit(
            &repo,
            &lines(&[at(10, "rival"), at(3, "three")]),
            &[rival],
        );
        assert_eq!(found(&repo, &own, near), []);
        assert_eq!(found(&repo, &[], near), []);
    }

    #[test]
    fn a_merge_in_the_branch_gives_all_the_commits_or_none() {
        let TestRepository { dir: _dir, repo } = repository();
        let root = commit(&repo, &lines(&[]), &[]);
        let own = branch(&repo, root, &[&[at(10, "ten")]]);
        let side = commit(
            &repo,
            &lines(&[at(3, "three")]),
            &[root],
        );
        // The branch merges the other one, then continues
        let merge = commit(
            &repo,
            &lines(&[at(3, "three"), at(10, "ten")]),
            &[own[0], side],
        );
        let text = lines(&[at(3, "three"), at(10, "TEN")]);
        let last = commit(&repo, &text, &[merge]);
        let squash = commit(&repo, &text, &[side]);
        let commits = [own[0], merge, last];
        assert_eq!(
            found(&repo, &commits, squash),
            [squash; 3]
        );
        let part = commit(
            &repo,
            &lines(&[at(3, "three"), at(10, "ten")]),
            &[side],
        );
        assert_eq!(found(&repo, &commits, part), []);
        let alone = commit(&repo, "alone", &[]);
        assert_eq!(
            found(&repo, &commits, alone),
            [],
            "no common commit"
        );
    }

    #[test]
    fn a_reverted_squash_does_not_count_until_a_new_one() {
        let TestRepository { dir: _dir, repo } = repository();
        let root = commit(&repo, &lines(&[]), &[]);
        let own = branch(
            &repo,
            root,
            &[&[at(10, "ten")], &[at(10, "TEN")]],
        );
        let squash = commit(&repo, &lines(&[at(10, "TEN")]), &[root]);
        let near = commit(
            &repo,
            &lines(&[at(10, "TEN"), at(3, "three")]),
            &[squash],
        );
        assert_eq!(found(&repo, &own, near), [squash; 2]);
        let revert = commit(
            &repo,
            &lines(&[at(3, "three")]),
            &[near],
        );
        assert_eq!(found(&repo, &own, revert), []);
        let again = commit(
            &repo,
            &lines(&[at(10, "TEN"), at(3, "three")]),
            &[revert],
        );
        assert_eq!(found(&repo, &own, again), [again; 2]);
    }

    #[test]
    fn a_search_writes_nothing_in_the_project() {
        let TestRepository { dir, repo } = repository();
        let root = commit(&repo, &lines(&[]), &[]);
        let own = branch(&repo, root, &[&[at(10, "ten")]]);
        let near = commit(
            &repo,
            &lines(&[at(3, "three")]),
            &[root],
        );
        let rival = commit(
            &repo,
            &lines(&[at(3, "three"), at(17, "rival")]),
            &[near],
        );
        let count = || {
            return fs::read_dir(dir.path().join(".git/objects"))
                .unwrap()
                .flat_map(|folder| return fs::read_dir(folder.unwrap().path()).unwrap())
                .count();
        };
        let before = count();
        assert_eq!(found(&repo, &own, rival), []);
        assert_eq!(count(), before);
    }

    const fn at(
        line: usize,
        text: &str,
    ) -> Change<'_> {
        return Change { line, text };
    }

    /// The commits of a branch: each one has these lines.
    fn branch(
        repo: &Repository,
        root: Oid,
        changes: &[&[Change<'_>]],
    ) -> Vec<Oid> {
        let mut last = root;
        return changes
            .iter()
            .map(|change| {
                last = commit(repo, &lines(change), &[last]);
                return last;
            })
            .collect();
    }

    fn commit(
        repo: &Repository,
        text: &str,
        parents: &[Oid],
    ) -> Oid {
        let mut builder = repo.treebuilder(None).unwrap();
        let blob = repo.blob(text.as_bytes()).unwrap();
        builder.insert("shop", blob, 0o100_644_i32).unwrap();
        let tree = repo.find_tree(builder.write().unwrap()).unwrap();
        let author = Signature::now("Ann", "ann@example.invalid").unwrap();
        let commits: Vec<Commit<'_>> = parents
            .iter()
            .map(|parent| return repo.find_commit(*parent).unwrap())
            .collect();
        let links: Vec<&Commit<'_>> = commits.iter().collect();
        return repo
            .commit(
                None,
                &author,
                &author,
                text,
                &tree,
                &links,
            )
            .unwrap();
    }

    #[test]
    fn each_squash_of_a_pile_of_branches_is_found() {
        let TestRepository { dir: _dir, repo } = repository();
        let root = commit(&repo, &lines(&[]), &[]);
        // The second branch changes the line of the first one
        let own = branch(
            &repo,
            root,
            &[
                &[at(10, "a")],
                &[at(10, "b")],
                &[at(10, "c")],
                &[at(10, "d")],
            ],
        );
        let first = commit(&repo, &lines(&[at(10, "b")]), &[root]);
        let other = commit(
            &repo,
            &lines(&[at(10, "b"), at(3, "three")]),
            &[first],
        );
        let second = commit(
            &repo,
            &lines(&[at(10, "c"), at(3, "three")]),
            &[other],
        );
        assert_eq!(
            found(&repo, &own, second),
            [first, first, second]
        );
    }

    /// The commit of `onto` that has each skipped commit.
    fn found(
        repo: &Repository,
        own: &[Oid],
        onto: Oid,
    ) -> Vec<Oid> {
        let commits = search_in_memory(repo, own, onto).unwrap();
        for (commit, oid) in commits.iter().zip(own) {
            assert_eq!(commit.oid, *oid);
        }
        return commits.iter().map(|commit| return commit.into).collect();
    }

    /// A file of 20 lines, with these changes.
    fn lines(changes: &[Change<'_>]) -> String {
        return (1..=20_usize)
            .map(|number| {
                let text = changes.iter().find(|change| return change.line == number).map_or_else(
                    || return number.to_string(),
                    |change| return change.text.to_owned(),
                );
                return format!("{text}\n");
            })
            .collect();
    }

    fn repository() -> TestRepository {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        return TestRepository { dir, repo };
    }
}
