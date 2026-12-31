//! Gives each branch the number of its color. A local branch and its branch on a remote share it, and two
//! branches have different numbers as long as there are enough.

use std::collections::HashMap;
use std::collections::HashSet;

use gitkree_exit::OrNone as _;

use crate::git::Item;
use crate::git::ItemKey;
use crate::names::RemoteName;
use crate::positions::ColorIndex;
use crate::positions::ItemIndex;
use crate::settings::Settings;

/// The number of the colors of the branches.
pub const COLOR_COUNT: usize = 12;

/// For each item, the number of its color. An item that owns no commit has none: it takes no color from the
/// others. `owners` has the positions of the items that own a commit.
pub(crate) fn assign(
    items: &[Item],
    owners: &HashSet<ItemIndex>,
    settings: &Settings,
) -> Vec<Option<ColorIndex>> {
    let names: Vec<Option<String>> = items
        .iter()
        .enumerate()
        .map(|(position, item)| {
            return owners
                .contains(&ItemIndex::new(position))
                .then(|| return shared_name(item, &settings.remotes));
        })
        .collect();
    let numbers = numbers(names.iter().flatten().map(String::as_str));
    return names
        .iter()
        .map(|name| return numbers.get(name.as_deref().or_none()?).copied())
        .collect();
}

/// The number of a color, from the name of the branch: it is the same after each load.
fn hashed(name: &str) -> ColorIndex {
    // FNV-1a: the same name gives the same number on each computer
    let hash = name.bytes().fold(
        0xcbf2_9ce4_8422_2325_u64,
        |hash, byte| {
            return (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        },
    );
    let count = u64::try_from(COLOR_COUNT).unwrap_or(1);
    return ColorIndex::new(usize::try_from(hash.checked_rem(count).unwrap_or(0)).unwrap_or(0));
}

/// The numbers of the names. The first name with a number keeps it, and the others take the next free one.
fn numbers<'name>(names: impl Iterator<Item = &'name str>) -> HashMap<&'name str, ColorIndex> {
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
        let number = (first.get()..COLOR_COUNT)
            .chain(0..first.get())
            .map(ColorIndex::new)
            .find(|number| return !taken.contains(number))
            .unwrap_or(first);
        taken.insert(number);
        found.insert(name, number);
    }
    return found;
}

/// The name that gives the color: a branch of a remote loses the name of the remote. The upstream does not
/// count: it can be the branch that a new one starts from.
fn shared_name(
    item: &Item,
    remotes: &[RemoteName],
) -> String {
    let full = match &item.key {
        ItemKey::Ref(full) => full,
        ItemKey::Worktree(folder) => return format!("worktree:{folder}"),
    };
    // The name of a remote can have a `/`: the longest one wins
    return full
        .remote_branch()
        .and_then(|name| {
            return remotes
                .iter()
                .filter_map(|remote| return name.strip_prefix(remote.as_str()))
                .filter_map(|rest| return rest.strip_prefix('/'))
                .min_by_key(|rest| return rest.len());
        })
        .unwrap_or_else(|| return full.short())
        .to_owned();
}

#[cfg(test)]
mod tests {
    use crate::names::Upstream;
    use git2::Oid;

    use super::*;
    use crate::fixture::branch_name;
    use crate::fixture::ref_name;
    use crate::fixture::remote_name;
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
            remotes: vec![
                remote_name("my/fork"),
                remote_name("origin"),
            ],
            upstreams: HashMap::from([(
                branch_name("mine"),
                Upstream::new("origin/theirs"),
            )]),
            ..Settings::default()
        };
        let found = assign(
            &items,
            &(0..5).map(ItemIndex::new).collect(),
            &settings,
        );
        assert!(
            found.iter().all(Option::is_some),
            "{found:?}"
        );
        assert_eq!(
            [found[2], found[3]],
            [found[0]; 2],
            "the same name"
        );
        assert_ne!(
            found[4], found[1],
            "the start of the branch is its upstream"
        );
        assert_ne!(found[0], found[1]);
    }

    #[test]
    fn an_item_without_a_commit_takes_no_color() {
        let items = ["refs/heads/fix", "refs/heads/merged"].map(item);
        let found = assign(
            &items,
            &HashSet::from([ItemIndex::new(0)]),
            &Settings::default(),
        );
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
            let owners = (0..count).map(ItemIndex::new).collect();
            let found = assign(
                &named(count),
                &owners,
                &Settings::default(),
            );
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
            key: ItemKey::Ref(ref_name(key)),
            kind: ItemKind::LocalBranch,
            name: key.to_owned(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
            worktree: None,
        };
    }
}
