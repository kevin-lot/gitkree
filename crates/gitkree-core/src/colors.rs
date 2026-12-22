//! Gives each branch the number of its color. A local branch and its branch on a remote share it, and two
//! branches have different numbers as long as there are enough.

use std::collections::{
    BTreeMap,
    HashMap,
    HashSet,
};

use crate::git::{
    Item,
    LOCAL_PREFIX,
};
use crate::settings::Settings;

/// The number of the colors of the branches.
pub const COLOR_COUNT: usize = 12;

const REMOTE_PREFIX: &str = "refs/remotes/";

/// For each item, the number of its color. An item that owns no commit has none: it takes no color from the
/// others. `owners` has the positions of the items that own a commit.
pub(crate) fn assign(
    items: &[Item],
    owners: &HashSet<usize>,
    settings: &Settings,
) -> Vec<Option<usize>> {
    let locals: HashSet<&str> = items
        .iter()
        .filter_map(|item| return item.key.strip_prefix(LOCAL_PREFIX))
        .collect();
    // Sorted: two branches with the same upstream give the same result after each load
    let followers: BTreeMap<&str, &str> = settings
        .upstreams
        .iter()
        .filter(|(local, _)| return locals.contains(local.as_str()))
        .map(|(local, upstream)| return (local.as_str(), upstream.as_str()))
        .collect();
    let names: Vec<Option<&str>> = items
        .iter()
        .enumerate()
        .map(|(position, item)| {
            return owners
                .contains(&position)
                .then(|| return shared_name(item, &locals, &followers, settings));
        })
        .collect();
    let numbers = numbers(names.iter().copied().flatten());
    return names
        .iter()
        .map(|name| return name.and_then(|found| return numbers.get(found).copied()))
        .collect();
}

/// The number of a color, from the name of the branch: it is the same after each load.
fn hashed(name: &str) -> usize {
    // FNV-1a: the same name gives the same number on each computer
    let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        return (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    });
    let count = u64::try_from(COLOR_COUNT).unwrap_or(1);
    return usize::try_from(hash.checked_rem(count).unwrap_or(0)).unwrap_or(0);
}

/// The numbers of the names. The first name with a number keeps it, and the others take the next free one.
fn numbers<'name>(names: impl Iterator<Item = &'name str>) -> HashMap<&'name str, usize> {
    let mut found = HashMap::new();
    let mut taken = HashSet::new();
    let mut late = Vec::new();
    for name in names {
        if found.contains_key(name) || late.contains(&name) {
            continue;
        }
        let number = hashed(name);
        if taken.insert(number) {
            found.insert(name, number);
            continue;
        }
        late.push(name);
    }
    for name in late {
        let first = hashed(name);
        let number = (first..COLOR_COUNT)
            .chain(0..first)
            .find(|number| return !taken.contains(number))
            .unwrap_or(first);
        taken.insert(number);
        found.insert(name, number);
    }
    return found;
}

/// The name that gives the color. A branch of a remote has the one of the local branch with its name, or of
/// the local branch that follows it.
fn shared_name<'name>(
    item: &'name Item,
    locals: &HashSet<&str>,
    followers: &BTreeMap<&'name str, &'name str>,
    settings: &Settings,
) -> &'name str {
    let full = match item.key.strip_prefix(REMOTE_PREFIX) {
        None => return item.key.strip_prefix(LOCAL_PREFIX).unwrap_or(&item.key),
        Some(full) => full,
    };
    // The name of a remote can have a `/`: the longest one wins
    let short = settings
        .remotes
        .iter()
        .filter_map(|remote| return full.strip_prefix(remote.as_str()))
        .filter_map(|rest| return rest.strip_prefix('/'))
        .min_by_key(|rest| return rest.len())
        .unwrap_or(full);
    if locals.contains(short) {
        return short;
    }
    return followers
        .iter()
        .find(|(_, upstream)| return **upstream == full)
        .map_or(short, |(local, _)| return *local);
}

#[cfg(test)]
mod tests {
    use git2::Oid;

    use super::*;
    use crate::git::ItemKind;

    #[test]
    fn a_branch_and_its_branch_on_a_remote_share_a_color() {
        let items = [
            "refs/heads/feat/cart",
            "refs/heads/mine",
            "refs/remotes/my/fork/feat/cart",
            "refs/remotes/origin/feat/cart",
            "refs/remotes/origin/theirs",
        ]
        .map(item);
        let settings = Settings {
            remotes: vec!["my/fork".to_owned(), "origin".to_owned()],
            upstreams: HashMap::from([("mine".to_owned(), "origin/theirs".to_owned())]),
            ..Settings::default()
        };
        let found = assign(&items, &HashSet::from([0, 1, 2, 3, 4]), &settings);
        assert!(found.iter().all(Option::is_some), "{found:?}");
        assert_eq!([found[2], found[3]], [found[0]; 2], "the same name");
        assert_eq!(found[4], found[1], "the upstream");
        assert_ne!(found[0], found[1]);
    }

    #[test]
    fn an_item_without_a_commit_takes_no_color() {
        let items = ["refs/heads/fix", "refs/heads/merged"].map(item);
        let found = assign(&items, &HashSet::from([0]), &Settings::default());
        assert_eq!(found, [Some(hashed("fix")), None]);
    }

    #[test]
    fn colors_are_different_as_long_as_there_are_enough() {
        let named = |count: usize| -> Vec<Item> {
            return (0..count)
                .map(|number| return item(&format!("refs/heads/feat/{number}")))
                .collect();
        };
        let different = |count: usize| {
            let found = assign(&named(count), &(0..count).collect(), &Settings::default());
            assert_eq!(found.iter().flatten().count(), count);
            return found.into_iter().collect::<HashSet<_>>().len();
        };
        assert_eq!(different(COLOR_COUNT), COLOR_COUNT);
        assert_eq!(different(COLOR_COUNT + 5), COLOR_COUNT);
    }

    fn item(key: &str) -> Item {
        return Item {
            divergence: None,
            is_rewritten: false,
            key: key.to_owned(),
            kind: ItemKind::LocalBranch,
            name: key.to_owned(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
            worktree: None,
        };
    }
}
