//! The selection of more than one commit in the graph, and the menu of the selected commits. The menu has the
//! actions of `main`, then a submenu for each other checked out branch that has the commits.

use eframe::egui;
use eframe::egui::Modifiers;
use eframe::egui::RichText;
use git2::Oid;
use gitkree_core::changes::CommitRange;
use gitkree_core::git::CommitRow;
use gitkree_core::git::Item;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::names::BranchName;
use gitkree_core::reset;
use gitkree_core::rewrite;
use gitkree_core::rewrite::Edit;
use gitkree_exit::OrNone as _;

use crate::action::ProjectAction;
use crate::dialog::Topic;
use crate::rewrite_dialog;
use crate::theme;

/// The branch whose actions show without a submenu.
const MAIN: &str = "main";

/// The commits that a click marks.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Marks {
    /// The last one first.
    pub marked: Vec<Oid>,
    /// The commit that the details show.
    pub shown: Oid,
}

/// The blocks of the last menu. They read all the history: an open menu does not calculate them again at each frame.
/// A load needs a new value.
#[derive(Default)]
pub(crate) struct MenuBlocks {
    blocks: Vec<Block>,
    commits: Vec<Oid>,
}

impl MenuBlocks {
    /// Whether the menu of the `commits` has something to show. More than one commit has at least the reason why
    /// there is no squash.
    pub(crate) fn has_menu(
        &mut self,
        snap: &RepoSnapshot,
        commits: &[Oid],
    ) -> bool {
        return commits.len() > 1 || !self.of(snap, commits).is_empty();
    }

    fn of(
        &mut self,
        snap: &RepoSnapshot,
        commits: &[Oid],
    ) -> &[Block] {
        if self.commits != commits {
            self.blocks = blocks(snap, commits);
            self.commits = commits.to_vec();
        }
        return &self.blocks;
    }
}

/// The actions on a branch.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Block {
    branch: BranchName,
    buttons: Vec<MenuButton>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MenuButton {
    action: ProjectAction,
    text: String,
}

/// The parts of the menu.
#[derive(Debug, PartialEq, Eq)]
struct MenuParts {
    /// The branch whose actions show at once.
    first: Option<Block>,
    /// The branches with a submenu.
    others: Vec<Block>,
}

/// The branch of the item, when a worktree with a folder has it.
pub(crate) fn checked_out(
    snap: &RepoSnapshot,
    item: &Item,
) -> Option<BranchName> {
    let worktree = item
        .worktree
        .and_then(|position| return snap.worktrees.get(position.get()))
        .or_none()?;
    if worktree.prunable {
        return None;
    }
    return item.local_branch();
}

/// The marked commits after a click with Ctrl or Shift. `selected` is the commit of the details before the click:
/// Shift marks from it to the clicked commit.
pub(crate) fn mark(
    snap: &RepoSnapshot,
    marked: &[Oid],
    selected: Option<Oid>,
    clicked: Oid,
    modifiers: Modifiers,
) -> Marks {
    let alone = || {
        return Marks {
            marked: Vec::new(),
            shown: clicked,
        };
    };
    let start = match selected {
        None => return alone(),
        Some(start) => start,
    };
    if modifiers.shift {
        let line = snap
            .first_parent_line(start, clicked)
            .or_else(|| return snap.first_parent_line(clicked, start));
        return line.map_or_else(alone, |commits| {
            return Marks {
                marked: commits.iter().map(|commit| return commit.oid).collect(),
                shown: start,
            };
        });
    }
    let mut all = marked.to_vec();
    if all.is_empty() {
        all.push(start);
    }
    let count = all.len();
    all.retain(|oid| return *oid != clicked);
    if all.len() == count {
        all.push(clicked);
        all.sort_by_key(|oid| return snap.index.get(oid).copied());
        return Marks {
            marked: all,
            shown: clicked,
        };
    }
    return Marks {
        shown: all.first().copied().unwrap_or(clicked),
        marked: all,
    };
}

/// The marked commits, the last one first, when each one is the first parent of the one before it.
pub(crate) fn range(
    snap: &RepoSnapshot,
    marked: &[Oid],
) -> Option<CommitRange> {
    let (newest, oldest) = (
        *marked.first().or_none()?,
        *marked.last().or_none()?,
    );
    let is_line = marked.windows(2).all(|pair| {
        let parent = pair
            .first()
            .and_then(|child| return snap.commit(*child))
            .and_then(|child| return child.parents.first());
        return parent == pair.last();
    });
    return is_line.then_some(CommitRange { newest, oldest });
}

/// Shows the menu of the `commits`, the last one first, and gives what the user chooses.
pub(crate) fn show(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    known: &mut MenuBlocks,
    commits: &[Oid],
) -> Option<ProjectAction> {
    theme::menu_rows(ui);
    let mut chosen = None;
    let MenuParts { first, others } = menu_parts(known.of(snap, commits).to_vec());
    let is_empty = first.is_none() && others.is_empty();
    match first {
        None => {}
        Some(block) => {
            theme::menu_text(
                ui,
                RichText::new(block.branch.as_str()).small(),
            );
            chosen = buttons(ui, block.buttons);
            if !others.is_empty() {
                ui.separator();
            }
        }
    }
    for block in others {
        let name = block.branch.as_str();
        // After a refresh, an open submenu must not show the actions of a different branch. `push_id` is not enough:
        // its id changes with the number of the widgets above
        let own_id = egui::UiBuilder::new().scope_id(ui.scope_id().with(name));
        let submenu = ui.scope_builder(own_id, |row| {
            return row.menu_button(name, |inside| {
                theme::menu_rows(inside);
                return buttons(inside, block.buttons);
            });
        });
        chosen = submenu.inner.inner.flatten().or(chosen);
    }
    let has_reason = commits.len() > 1;
    if is_empty && has_reason {
        let reason = "No squash: a checked out branch must have them in a row";
        theme::menu_text(ui, RichText::new(reason));
    }
    // A refresh can take the actions of one commit away while its menu is open
    if chosen.is_some() || (is_empty && !has_reason) {
        ui.close();
    }
    return chosen;
}

/// The marked commits that the snapshot still has. They go away when the selected commit is not `shown` any
/// more, the one of the last frame: the keyboard or a link selects one commit.
pub(crate) fn valid_marks(
    snap: &RepoSnapshot,
    mut marked: Vec<Oid>,
    [shown, selected]: [Option<Oid>; 2],
) -> Vec<Oid> {
    marked.retain(|oid| return snap.index.contains_key(oid));
    let is_valid = marked.len() > 1 && shown == selected && selected.is_some_and(|oid| return marked.contains(&oid));
    if is_valid {
        return marked;
    }
    return Vec::new();
}

/// The blocks of the checked out branches that have all the commits. A branch without an action has none.
fn blocks(
    snap: &RepoSnapshot,
    commits: &[Oid],
) -> Vec<Block> {
    let oldest = match commits.last() {
        None => return Vec::new(),
        Some(oldest) => *oldest,
    };
    return snap
        .items_with(oldest)
        .into_iter()
        .filter_map(|item| {
            let branch = checked_out(snap, item).or_none()?;
            let buttons = match commits {
                [at] => commit_actions(snap, &branch, item.tip, *at),
                [] | [_, _, ..] => squash_action(snap, &branch, item.tip, commits).into_iter().collect(),
            };
            return (!buttons.is_empty()).then_some(Block { branch, buttons });
        })
        .collect();
}

/// Shows the actions of a branch, and gives the one that the user clicks.
fn buttons(
    ui: &mut egui::Ui,
    buttons: Vec<MenuButton>,
) -> Option<ProjectAction> {
    let mut chosen = None;
    for button in buttons {
        if ui.button(button.text).clicked() {
            chosen = Some(button.action);
        }
    }
    return chosen;
}

/// The possible actions on one commit of a branch whose last commit is `tip`.
fn commit_actions(
    snap: &RepoSnapshot,
    branch: &BranchName,
    tip: Oid,
    at: Oid,
) -> Vec<MenuButton> {
    let commit = match snap.commit(at) {
        None => return Vec::new(),
        Some(commit) => commit,
    };
    let order = |edit: Edit| {
        return rewrite::Order {
            branch: branch.clone(),
            edit,
            tip,
        };
    };
    let open = |text: &str, edit: Edit| {
        return MenuButton {
            action: ProjectAction::Open(Topic::Rewrite(order(edit))),
            text: text.to_owned(),
        };
    };
    let is_last = tip == at;
    // Without a line, a merge is in the way: the commits cannot be written again
    let is_in_line = snap.commit_line(tip, at).is_some();
    let parent = commit.parents.first().copied();
    let can_go_down = is_in_line && parent.is_some_and(|oid| return snap.commit_line(tip, oid).is_some());
    let reset = ProjectAction::Open(Topic::Reset(reset::Order {
        branch: branch.clone(),
        target: at,
        tip,
    }));
    return [
        (is_in_line && !is_last).then(|| return moved(snap, "Move up", order(Edit::MoveUp(at)))),
        can_go_down.then(|| {
            return moved(
                snap,
                "Move down",
                order(Edit::MoveDown(at)),
            );
        }),
        (!is_last).then(|| {
            return MenuButton {
                action: reset,
                text: "Reset to here…".to_owned(),
            };
        }),
        (commit.parents.len() < 2).then(|| {
            let text = revert_text(commit);
            return open(
                "Revert…",
                Edit::Revert { commit: at, text },
            );
        }),
    ]
    .into_iter()
    .flatten()
    .collect();
}

/// Puts `main` first. A branch alone has no submenu.
fn menu_parts(mut blocks: Vec<Block>) -> MenuParts {
    let main = blocks.iter().position(|block| return block.branch.as_str() == MAIN);
    let first = match (main, blocks.len()) {
        (Some(position), _) => Some(blocks.remove(position)),
        (None, 1) => blocks.pop(),
        (None, _) => None,
    };
    return MenuParts { first, others: blocks };
}

/// The button of a move. A dialog asks first when a remote has the commits.
fn moved(
    snap: &RepoSnapshot,
    text: &str,
    order: rewrite::Order,
) -> MenuButton {
    if rewrite_dialog::pushed(snap, &order) == 0 {
        return MenuButton {
            action: ProjectAction::Rewrite(order),
            text: text.to_owned(),
        };
    }
    return MenuButton {
        action: ProjectAction::Open(Topic::Rewrite(order)),
        text: format!("{text}…"),
    };
}

/// The message that `git revert` writes.
fn revert_text(commit: &CommitRow) -> String {
    return format!(
        "Revert \"{}\"\n\nThis reverts commit {}.",
        commit.summary, commit.oid
    );
}

/// The squash of commits that follow each other in a branch.
fn squash_action(
    snap: &RepoSnapshot,
    branch: &BranchName,
    tip: Oid,
    commits: &[Oid],
) -> Option<MenuButton> {
    let (newest, oldest) = (
        *commits.first().or_none()?,
        *commits.last().or_none()?,
    );
    let line = snap.commit_line(tip, oldest).or_none()?;
    let oids: Vec<Oid> = line.iter().map(|commit| return commit.oid).collect();
    if !oids.ends_with(commits) {
        return None;
    }
    let messages: Vec<&str> = commits
        .iter()
        .rev()
        .filter_map(|oid| return snap.commit(*oid))
        .map(|commit| return commit.message.trim())
        .collect();
    let order = rewrite::Order {
        branch: branch.clone(),
        edit: Edit::Squash {
            newest,
            oldest,
            text: messages.join("\n\n"),
        },
        tip,
    };
    return Some(MenuButton {
        action: ProjectAction::Open(Topic::Rewrite(order)),
        text: format!("Squash {} commits…", commits.len()),
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use gitkree_core::paths::GitFolder;
    use gitkree_core::paths::ProjectPath;
    use gitkree_core::paths::WorktreePath;
    use gitkree_core::positions::CommitIndex;
    use gitkree_core::positions::WorktreeIndex;
    use std::collections::HashMap;

    use gitkree_core::changes::WorktreeStatus;
    use gitkree_core::git;
    use gitkree_core::git::ItemKey;
    use gitkree_core::git::ItemKind;
    use gitkree_core::git::WorktreeInfo;
    use gitkree_core::graph::Layout;
    use gitkree_core::names::RefName;
    use gitkree_core::names::RemoteName;
    use gitkree_core::names::TagName;
    use gitkree_core::names::WorktreeName;
    use gitkree_core::people::Person;
    use gitkree_core::settings::Settings;
    use gitkree_core::stash::Stash;

    use super::*;

    pub(crate) fn branch_name(name: &str) -> BranchName {
        return BranchName::new(name).unwrap();
    }

    pub(crate) fn commit(
        byte: u8,
        parents: &[u8],
    ) -> CommitRow {
        return CommitRow {
            author: Person::default(),
            author_time: 0,
            co_authors: Vec::new(),
            committer: Person::default(),
            description: String::new(),
            heads_of: Vec::new(),
            message: format!("message {byte}\n"),
            oid: oid(byte),
            owner: None,
            parents: parents.iter().map(|&parent| return oid(parent)).collect(),
            refs: Vec::new(),
            short: git::short_id(oid(byte)),
            summary: format!("message {byte}"),
            time: 0,
            wt_mask: 0,
        };
    }

    /// The key of a branch, or of a worktree without a branch for a text that is not a full name.
    pub(crate) fn item_key(text: &str) -> ItemKey {
        return RefName::new(text).map_or_else(
            |_| return ItemKey::Worktree(WorktreePath::new(text)),
            ItemKey::Ref,
        );
    }

    pub(crate) fn oid(byte: u8) -> Oid {
        return Oid::from_bytes(&[byte; 20]).unwrap();
    }

    /// `shop-cart` is at 4, after 3, 2 and 1. `shop` is at 6, a merge of 2 and 5. `fix/typo` is free at 5.
    /// `origin/shop` is at 2.
    pub(crate) fn ref_name(full: &str) -> RefName {
        return RefName::new(full).unwrap();
    }

    pub(crate) fn remote_name(name: &str) -> RemoteName {
        return RemoteName::new(name).unwrap();
    }

    pub(crate) fn snapshot() -> RepoSnapshot {
        let commits = vec![
            commit(6, &[2, 5]),
            commit(5, &[1]),
            commit(4, &[3]),
            commit(3, &[2]),
            commit(2, &[1]),
            commit(1, &[]),
        ];
        let item = |key: &str, kind: ItemKind, tip: u8, worktree: Option<usize>| {
            return Item {
                divergence: None,
                is_rewritten: false,
                key: item_key(key),
                kind,
                name: key.to_owned(),
                tip: oid(tip),
                worktree: worktree.map(WorktreeIndex::new),
            };
        };
        let worktree = |name: &str, head: u8| {
            return WorktreeInfo {
                branch: Some(branch_name(name)),
                changes: WorktreeStatus::default(),
                head: Some(oid(head)),
                locked: false,
                name: WorktreeName::new(name.to_owned()),
                path: WorktreePath::new(format!("/wt/{name}")),
                prunable: false,
                progress: None,
                versus_main: None,
            };
        };
        return RepoSnapshot {
            colors: Vec::new(),
            index: commits
                .iter()
                .enumerate()
                .map(|(row, found)| return (found.oid, CommitIndex::new(row)))
                .collect::<HashMap<Oid, CommitIndex>>(),
            commits,
            git_dir: GitFolder::new(""),
            graph: Layout::default(),
            items: vec![
                item(
                    "refs/heads/fix/typo",
                    ItemKind::LocalBranch,
                    5,
                    None,
                ),
                item(
                    "refs/heads/shop-cart",
                    ItemKind::Worktree,
                    4,
                    Some(1),
                ),
                item(
                    "refs/heads/shop",
                    ItemKind::Worktree,
                    6,
                    Some(0),
                ),
                item(
                    "refs/remotes/origin/shop",
                    ItemKind::RemoteBranch,
                    2,
                    None,
                ),
            ],
            name: String::new(),
            path: ProjectPath::new("/wt/shop"),
            settings: Settings::default(),
            stashes: Vec::new(),
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: vec![
                worktree("shop", 6),
                worktree("shop-cart", 4),
            ],
        };
    }

    /// A stash of the branch `shop`.
    pub(crate) fn stash(name: &str) -> Stash {
        return Stash {
            branch: Some(branch_name("shop")),
            has_untracked: false,
            name: name.to_owned(),
            oid: oid(9),
            text: format!("On shop: {name}"),
            time: 0,
        };
    }

    pub(crate) fn tag_name(name: &str) -> TagName {
        return TagName::new(name).unwrap();
    }

    #[test]
    fn a_click_with_ctrl_or_shift_marks_commits() {
        let snap = snapshot();
        let ctrl = |marked: &[Oid], shown: u8, clicked: u8| {
            return mark(
                &snap,
                marked,
                Some(oid(shown)),
                oid(clicked),
                Modifiers::COMMAND,
            );
        };
        let marks = |marked: Vec<Oid>, shown: u8| {
            return Marks {
                marked,
                shown: oid(shown),
            };
        };
        let two = vec![oid(4), oid(2)];
        assert_eq!(
            ctrl(&[], 2, 4),
            marks(two.clone(), 4),
            "in their order"
        );
        assert_eq!(
            ctrl(&two, 4, 4),
            marks(vec![oid(2)], 2),
            "taken away"
        );
        let shift = |from: Option<u8>, clicked: u8| {
            return mark(
                &snap,
                &two,
                from.map(oid),
                oid(clicked),
                Modifiers::SHIFT,
            );
        };
        let three = vec![oid(4), oid(3), oid(2)];
        assert_eq!(
            shift(Some(2), 4),
            marks(three.clone(), 2)
        );
        assert_eq!(shift(Some(4), 2), marks(three, 4));
        let merged = vec![oid(6), oid(2)];
        assert_eq!(
            shift(Some(6), 2),
            marks(merged, 6),
            "through a merge"
        );
        assert_eq!(
            shift(Some(5), 4),
            marks(Vec::new(), 4),
            "no line"
        );
        assert_eq!(shift(None, 4), marks(Vec::new(), 4));
    }

    #[test]
    fn a_commit_has_the_possible_actions_of_each_checked_out_branch() {
        let snap = snapshot();
        let of = |id: u8| {
            return blocks(&snap, &[oid(id)])
                .into_iter()
                .map(|block| {
                    let texts: Vec<String> = block.buttons.into_iter().map(|button| return button.text).collect();
                    return format!("{}: {}", block.branch, texts.join(" "));
                })
                .collect::<Vec<_>>();
        };
        let cart = |texts: &str| return format!("shop-cart: {texts}");
        assert_eq!(of(4), [cart("Move down Revert…")]);
        assert_eq!(
            of(3),
            [cart(
                "Move up Move down… Reset to here… Revert…"
            )],
            "a remote has the parent"
        );
        // 1 is the first commit: 2 cannot go below it
        assert_eq!(
            of(2),
            [
                cart("Move up… Reset to here… Revert…"),
                "shop: Reset to here… Revert…".to_owned()
            ],
            "shop has a merge after it"
        );
        assert_eq!(
            of(5),
            ["shop: Reset to here… Revert…".to_owned()],
            "fix/typo has no worktree"
        );
        assert_eq!(of(6), [""; 0], "a merge at the end");
    }

    #[test]
    fn a_menu_calculates_its_blocks_again_only_for_other_commits() {
        let snap = snapshot();
        let mut known = MenuBlocks::default();
        assert_eq!(
            known.of(&snap, &[oid(4)]),
            blocks(&snap, &[oid(4)])
        );
        let mut empty = snapshot();
        empty.items.clear();
        assert_eq!(
            known.of(&empty, &[oid(4)]),
            blocks(&snap, &[oid(4)])
        );
        assert_eq!(
            known.of(&snap, &[oid(2)]),
            blocks(&snap, &[oid(2)])
        );
    }

    #[test]
    fn marks_go_away_with_the_selection() {
        let snap = snapshot();
        let marked = vec![oid(4), oid(3)];
        let valid = |marks: Vec<Oid>, [shown, selected]: [u8; 2]| {
            return valid_marks(
                &snap,
                marks,
                [Some(oid(shown)), Some(oid(selected))],
            );
        };
        assert_eq!(valid(marked.clone(), [3, 3]), marked);
        assert_eq!(
            valid(marked.clone(), [4, 3]),
            [],
            "the keyboard moved"
        );
        assert_eq!(valid(marked, [2, 2]), []);
        assert_eq!(
            valid(vec![oid(4), oid(9)], [4, 4]),
            [],
            "one is gone"
        );
    }

    #[test]
    fn menu_shows_main_first_and_the_other_branches_in_submenus() {
        let of = |names: &[&str]| {
            let blocks = names
                .iter()
                .map(|name| {
                    return Block {
                        branch: branch_name(name),
                        buttons: Vec::new(),
                    };
                })
                .collect();
            let MenuParts { first, others } = menu_parts(blocks);
            return (
                first.map(|block| return block.branch.to_string()),
                others
                    .iter()
                    .map(|block| return block.branch.to_string())
                    .collect::<Vec<_>>(),
            );
        };
        let texts = |names: &[&str]| -> Vec<String> {
            return names.iter().map(|name| return (*name).to_owned()).collect();
        };
        assert_eq!(
            of(&["shop", "main", "shop-cart"]),
            (
                Some("main".to_owned()),
                texts(&["shop", "shop-cart"])
            )
        );
        assert_eq!(
            of(&["shop"]),
            (Some("shop".to_owned()), Vec::new())
        );
        assert_eq!(
            of(&["shop", "shop-cart"]),
            (None, texts(&["shop", "shop-cart"])),
            "main does not have the commit"
        );
        assert_eq!(of(&[]), (None, Vec::new()));
    }

    #[test]
    fn range_needs_commits_that_follow_each_other() {
        let snap = snapshot();
        let of = |ids: &[u8]| {
            let marked: Vec<Oid> = ids.iter().map(|&id| return oid(id)).collect();
            return range(&snap, &marked);
        };
        let expected = |newest: u8, oldest: u8| {
            return Some(CommitRange {
                newest: oid(newest),
                oldest: oid(oldest),
            });
        };
        assert_eq!(of(&[4, 3, 2]), expected(4, 2));
        assert_eq!(
            of(&[6, 2, 1]),
            expected(6, 1),
            "a merge, and the first commit"
        );
        assert_eq!(of(&[4, 2]), None, "3 is between them");
        assert_eq!(of(&[6, 5]), None, "the second parent");
        assert_eq!(of(&[]), None);
    }

    #[test]
    fn squash_needs_commits_that_follow_each_other() {
        let snap = snapshot();
        let of = |ids: &[u8]| {
            let commits: Vec<Oid> = ids.iter().map(|&id| return oid(id)).collect();
            return blocks(&snap, &commits);
        };
        let expected = rewrite::Order {
            branch: branch_name("shop-cart"),
            edit: Edit::Squash {
                newest: oid(3),
                oldest: oid(2),
                text: "message 2\n\nmessage 3".to_owned(),
            },
            tip: oid(4),
        };
        assert_eq!(
            of(&[3, 2]),
            [Block {
                branch: branch_name("shop-cart"),
                buttons: vec![MenuButton {
                    action: ProjectAction::Open(Topic::Rewrite(expected)),
                    text: "Squash 2 commits…".to_owned(),
                }],
            }]
        );
        assert_eq!(of(&[4, 2]), [], "3 is between them");
        assert_eq!(of(&[5, 3]), [], "two lines");
    }
}
