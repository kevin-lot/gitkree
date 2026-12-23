//! Finds the commits of a branch whose changes are already in a different branch, such as after a squash merge.
//!
//! A squash merge writes one commit with other ids: git does not see that the work is there, and a rebase of the
//! branch has a conflict with its own changes. So each candidate is tested: the same squash is done in memory, and it
//! must give the same files.

use std::collections::BTreeSet;
use std::slice;

use git2::{
    Commit,
    ErrorCode,
    Oid,
    Repository,
    Sort,
    Tree,
};
use gitkree_exit::OrError as _;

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
    paths: BTreeSet<Vec<u8>>,
    tree: Tree<'repo>,
}

/// The first commits of `commits` whose changes `onto` already has. `commits` are the ones that only the branch has, the
/// oldest first. A branch with a merge commit gives all of them or none: it has no first commits.
pub(crate) fn skipped(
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

/// The summary of a commit, or an empty text.
pub(crate) fn summary(commit: &Commit<'_>) -> String {
    return commit.summary().ok().flatten().unwrap_or("").to_owned();
}

/// The commits that only `onto` has, the oldest first.
fn candidates(repo: &Repository, onto: Oid, branch: Oid) -> Result<Vec<Oid>, git2::Error> {
    let mut walk = repo.revwalk().or_error()?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::REVERSE)
        .or_error()?;
    walk.push(onto).or_error()?;
    walk.hide(branch).or_error()?;
    return walk.collect();
}

/// The files that are different in two trees.
fn changed_paths(
    repo: &Repository,
    old: &Tree<'_>,
    new: &Tree<'_>,
) -> Result<BTreeSet<Vec<u8>>, git2::Error> {
    let diff = repo
        .diff_tree_to_tree(Some(old), Some(new), None)
        .or_error()?;
    return Ok(diff
        .deltas()
        .flat_map(|delta| return [delta.old_file(), delta.new_file()])
        .filter_map(|file| return file.path_bytes().map(<[u8]>::to_vec))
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
    for oid in candidates {
        let squash = repo.find_commit(*oid).or_error()?;
        let count = match squashed(repo, &base, &left, &squash).or_error()? {
            None => continue,
            Some(count) => count,
        };
        let rest = own.get(found.len()..).unwrap_or_default();
        found.extend(
            rest.iter()
                .take(count)
                .map(|commit| return skip(commit, *oid)),
        );
        // A next squash has only the commits after these ones
        base = own
            .get(found.len().saturating_sub(1))
            .map_or_else(|| return Ok(base), Commit::tree)
            .or_error()?;
        left = prefixes(repo, &base, own.get(found.len()..).unwrap_or_default()).or_error()?;
    }
    return Ok(found);
}

/// True when each commit is the only parent of the next one, and when the first one has a parent.
fn is_line(commits: &[Commit<'_>]) -> bool {
    return commits
        .iter()
        .all(|commit| return commit.parent_count() == 1)
        && commits
            .iter()
            .zip(commits.iter().skip(1))
            .all(|(commit, next)| {
                return next.parent_id(0).is_ok_and(|id| return id == commit.id());
            });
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

fn skip(commit: &Commit<'_>, into: Oid) -> Skipped {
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
    let paths = changed_paths(repo, &before, &squash.tree().or_error()?).or_error()?;
    if paths.is_empty() {
        return Ok(None);
    }
    for (position, prefix) in left.iter().enumerate().rev() {
        // Fast: most of the commits change other files
        if !paths.is_subset(&prefix.paths) {
            continue;
        }
        let mut index = repo
            .merge_trees(base, &before, &prefix.tree, None)
            .or_error()?;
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
    for oid in candidates {
        let squash = repo.find_commit(*oid).or_error()?;
        if squashed(repo, &base, &branch, &squash)
            .or_error()?
            .is_some()
        {
            return Ok(Some(*oid));
        }
    }
    return Ok(None);
}

#[cfg(test)]
mod tests {
    use git2::Signature;
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn a_change_near_the_same_lines_does_not_hide_the_squash() {
        let (_dir, repo) = repository();
        let root = commit(&repo, &lines(&[]), &[]);
        let own = branch(&repo, root, &[&[(10, "ten")], &[(10, "TEN")]]);
        let near = commit(&repo, &lines(&[(12, "twelve")]), &[root]);
        let squash = commit(&repo, &lines(&[(10, "TEN"), (12, "twelve")]), &[near]);
        assert_eq!(found(&repo, &own, squash), [squash, squash]);
    }

    #[test]
    fn a_different_change_of_the_same_file_is_not_a_squash() {
        let (_dir, repo) = repository();
        let root = commit(&repo, &lines(&[]), &[]);
        let own = branch(&repo, root, &[&[(10, "ten")], &[(10, "TEN")]]);
        let rival = commit(&repo, &lines(&[(10, "rival")]), &[root]);
        let near = commit(&repo, &lines(&[(10, "rival"), (3, "three")]), &[rival]);
        assert_eq!(found(&repo, &own, near), []);
        assert_eq!(found(&repo, &[], near), []);
    }

    #[test]
    fn a_merge_in_the_branch_gives_all_the_commits_or_none() {
        let (_dir, repo) = repository();
        let root = commit(&repo, &lines(&[]), &[]);
        let own = branch(&repo, root, &[&[(10, "ten")]]);
        let side = commit(&repo, &lines(&[(3, "three")]), &[root]);
        // The branch merges the other one, then continues
        let merge = commit(&repo, &lines(&[(3, "three"), (10, "ten")]), &[own[0], side]);
        let text = lines(&[(3, "three"), (10, "TEN")]);
        let last = commit(&repo, &text, &[merge]);
        let squash = commit(&repo, &text, &[side]);
        let commits = [own[0], merge, last];
        assert_eq!(found(&repo, &commits, squash), [squash; 3]);
        let part = commit(&repo, &lines(&[(3, "three"), (10, "ten")]), &[side]);
        assert_eq!(found(&repo, &commits, part), []);
        let alone = commit(&repo, "alone", &[]);
        assert_eq!(found(&repo, &commits, alone), [], "no common commit");
    }

    /// The commits of a branch: each one has these lines.
    fn branch(repo: &Repository, root: Oid, changes: &[&[(usize, &str)]]) -> Vec<Oid> {
        let mut last = root;
        return changes
            .iter()
            .map(|change| {
                last = commit(repo, &lines(change), &[last]);
                return last;
            })
            .collect();
    }

    fn commit(repo: &Repository, text: &str, parents: &[Oid]) -> Oid {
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
            .commit(None, &author, &author, text, &tree, &links)
            .unwrap();
    }

    #[test]
    fn each_squash_of_a_pile_of_branches_is_found() {
        let (_dir, repo) = repository();
        let root = commit(&repo, &lines(&[]), &[]);
        // The second branch changes the line of the first one
        let own = branch(
            &repo,
            root,
            &[&[(10, "a")], &[(10, "b")], &[(10, "c")], &[(10, "d")]],
        );
        let first = commit(&repo, &lines(&[(10, "b")]), &[root]);
        let other = commit(&repo, &lines(&[(10, "b"), (3, "three")]), &[first]);
        let second = commit(&repo, &lines(&[(10, "c"), (3, "three")]), &[other]);
        assert_eq!(found(&repo, &own, second), [first, first, second]);
    }

    /// The commit of `onto` that has each skipped commit.
    fn found(repo: &Repository, own: &[Oid], onto: Oid) -> Vec<Oid> {
        let commits = skipped(repo, own, onto).unwrap();
        for (commit, oid) in commits.iter().zip(own) {
            assert_eq!(commit.oid, *oid);
        }
        return commits.iter().map(|commit| return commit.into).collect();
    }

    /// A file of 20 lines, with these changes.
    fn lines(changes: &[(usize, &str)]) -> String {
        return (1..=20_usize)
            .map(|number| {
                let text = changes
                    .iter()
                    .find(|(line, _)| return *line == number)
                    .map_or_else(
                        || return number.to_string(),
                        |(_, text)| return (*text).to_owned(),
                    );
                return format!("{text}\n");
            })
            .collect();
    }

    fn repository() -> (TempDir, Repository) {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        return (dir, repo);
    }
}
