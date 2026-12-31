//! The buttons of a drag: what the user can do with the branch, the commit or the worktree.
//! The ones of a commit replace the titles of the graph. The others are under the sidebar items.

use eframe::egui;
use eframe::egui::Color32;
use git2::Oid;
use gitkree_core::delete_remote_branch::Target;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::names::BranchName;
use gitkree_core::names::RefName;
use gitkree_core::names::TagName;
use gitkree_exit::OrNone as _;

use crate::action::ProjectAction;
use crate::button;
use crate::dialog::Topic;
use crate::drag;
use crate::drag::DragKind;
use crate::drag::DropRefusal;
use crate::drag::Offer;
use crate::settings_dialog::Field;
use crate::sidebar::RemoteParts;
use crate::sidebar::remote_parts;
use crate::theme;
use crate::worktree_dialog::Place;

/// The space between two buttons.
const GAP: f32 = theme::SMALL;
/// The color of a button that creates and deletes nothing.
const NEUTRAL: Color32 = Color32::from_rgb(136, 136, 144);

/// The buttons for a dragged commit: the last one shows when it has a tag. More than one commit has none: only a branch
/// gets them.
pub(crate) fn commit_offers(
    ctx: &egui::Context,
    snap: &RepoSnapshot,
) -> Option<Vec<Offer>> {
    let dragged = drag::current(ctx, snap).or_none()?;
    match &dragged.kind {
        DragKind::Commits(commits) if commits.len() == 1 => {
            let at = commits.first().copied().or_none()?;
            let [branch, worktree] = new_offers(
                Field::Create(at, None),
                Ok(Place::Commit(at)),
            );
            let tag = Offer::open("new tag", NEUTRAL, Topic::Tag(at));
            let tags = tags_at(snap, at);
            let delete = (!tags.is_empty()).then(|| {
                return Offer::open(
                    "delete tag",
                    theme::RED,
                    Topic::DeleteTag(tags),
                );
            });
            return Some([branch, worktree, tag].into_iter().chain(delete).collect());
        }
        DragKind::Branch(_) | DragKind::Commits(_) | DragKind::Origin | DragKind::Stash(_) | DragKind::Worktree(_) => {
            return None;
        }
    }
}

/// The height of the buttons for the dragged thing. None without a button.
pub(crate) fn height(
    ctx: &egui::Context,
    snap: &RepoSnapshot,
) -> Option<f32> {
    let dragged = drag::current(ctx, snap).or_none()?;
    let lines = offers(snap, &dragged.kind).or_none()?;
    let buttons: f32 = lines.iter().map(|_| return button::HEIGHT + GAP).sum();
    // The margin of the section is after the last line
    return Some(buttons - GAP);
}

/// The place of the buttons on the screen: `place`, or the bottom of the list when `place` is below it.
pub(crate) fn pinned(
    place: egui::Rect,
    list: egui::Rect,
) -> egui::Rect {
    let top = place.top().min(list.bottom() - place.height()).max(list.top());
    return place.translate(egui::vec2(0.0, top - place.top()));
}

/// Shows the buttons in `place` during a drag, and gives what a drop asks for.
pub(crate) fn show(
    ctx: &egui::Context,
    place: egui::Rect,
    snap: &RepoSnapshot,
) -> Option<ProjectAction> {
    let dragged = drag::current(ctx, snap).or_none()?;
    let lines = offers(snap, &dragged.kind).or_none()?;
    return egui::Area::new(egui::Id::unique("drop_zones"))
        .order(egui::Order::Foreground)
        .fixed_pos(place.min)
        .show(ctx, |area| {
            // Over the rows of a long list
            let back = area.visuals().window_fill;
            return egui::Frame::new()
                .fill(back)
                .show(area, |card| {
                    card.set_min_size(place.size());
                    card.set_max_width(place.width());
                    return button_lines(card, lines);
                })
                .inner;
        })
        .inner;
}

/// Shows the buttons of a commit from the left of `place`, each one as wide as its text. A button without space goes on
/// the next line, over the rows. It gives what a drop asks for.
pub(crate) fn show_line(
    ui: &mut egui::Ui,
    place: egui::Rect,
    offers: Vec<Offer>,
) -> Option<ProjectAction> {
    let mut found = None;
    let mut start = place.min;
    for shown in offers {
        let size = egui::vec2(
            button::width(ui, shown.label),
            button::HEIGHT,
        );
        if start.x > place.left() && start.x + size.x > place.right() {
            start = egui::pos2(
                place.left(),
                start.y + button::HEIGHT + GAP,
            );
        }
        let rect = egui::Rect::from_min_size(start, size);
        start.x = rect.right() + GAP;
        let response = ui.allocate_rect(rect, egui::Sense::hover());
        found = drop_button(ui, shown, &response).or_else(|| return found.take());
    }
    return found;
}

/// The buttons for a branch: its full name. None when the snapshot does not have it any more.
fn branch_offers(
    snap: &RepoSnapshot,
    full: &RefName,
) -> Option<Vec<Vec<Offer>>> {
    let item = snap
        .items
        .iter()
        .find(|item| return item.full_name() == Some(full))
        .or_none()?;
    let taken = drag::holder(snap, full).map(|worktree| {
        return DropRefusal::InWorktree(full.clone(), worktree.path.clone());
    });
    let new = new_offers(
        Field::Create(item.tip, Some(full.short().to_owned())),
        taken.clone().map_or_else(
            || return Ok(Place::Branch(full.clone())),
            Err,
        ),
    );
    let delete = Offer {
        action: deletion(snap, full, taken).map(ProjectAction::Open),
        color: theme::RED,
        label: "delete branch",
    };
    match item.local_branch() {
        None => {
            return Some(vec![
                new.into_iter().chain([delete]).collect(),
            ]);
        }
        Some(branch) => {
            let [rename, upstream] = [
                ("rename", Field::Rename(branch.clone())),
                ("set upstream", Field::Upstream(branch)),
            ]
            .map(|(label, field)| {
                return Offer::open(label, NEUTRAL, Topic::Setting(field));
            });
            return Some(vec![
                new.into(),
                vec![rename, upstream, delete],
            ]);
        }
    }
}

/// Draws a line of buttons that share the width. A button alone is as wide as its text, in the middle.
fn button_line(
    ui: &mut egui::Ui,
    offers: Vec<Offer>,
) -> Option<ProjectAction> {
    let count: f32 = offers.iter().map(|_| return 1.0).sum();
    let shared = (ui.available_width() - (count - 1.0) * GAP) / count;
    let width = match offers.as_slice() {
        [alone] => button::width(ui, alone.label),
        [] | [_, _, ..] => shared,
    };
    let size = egui::vec2(width, button::HEIGHT);
    let mut found = None;
    ui.horizontal(|line| {
        let used = count * width + (count - 1.0) * GAP;
        line.add_space((line.available_width() - used) / 2.0);
        for shown in offers {
            let (_, response) = line.allocate_exact_size(size, egui::Sense::hover());
            found = drop_button(line, shown, &response).or_else(|| return found.take());
        }
    });
    return found;
}

/// Draws the lines of buttons.
fn button_lines(
    ui: &mut egui::Ui,
    lines: Vec<Vec<Offer>>,
) -> Option<ProjectAction> {
    ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
    let mut found = None;
    for offers in lines {
        found = button_line(ui, offers).or_else(|| return found.take());
    }
    return found;
}

/// What deletes the branch, or why nothing can. `taken` tells which worktree has a local branch: a branch of a
/// remote can go away also then.
fn deletion(
    snap: &RepoSnapshot,
    full: &RefName,
    taken: Option<DropRefusal>,
) -> Result<Topic, DropRefusal> {
    match full.local_branch() {
        None => {}
        Some(branch) => {
            return taken.map_or(Ok(Topic::DeleteBranch(branch)), Err);
        }
    }
    let RemoteParts { branch, remote } = remote_parts(snap, full.short());
    let known = snap.settings.remotes.iter().find(|name| return name.as_str() == remote);
    match (BranchName::new(branch), known) {
        (Ok(found), Some(name)) => {
            return Ok(Topic::DeleteOnRemote(Target {
                branch: found,
                remote: name.clone(),
            }));
        }
        (Err(_), _) | (_, None) => return Err(DropRefusal::NoRemote(remote.to_owned())),
    }
}

/// Draws one button, and gives its action when the user drops the thing on it.
fn drop_button(
    ui: &egui::Ui,
    offer: Offer,
    response: &egui::Response,
) -> Option<ProjectAction> {
    let color = offer.action.is_ok().then_some(offer.color);
    button::drop(ui, response, offer.label, color);
    return offer.accept(response);
}

/// The buttons that create a branch or a worktree. `start` is where the worktree starts, or why it cannot.
fn new_offers(
    branch: Field,
    start: Result<Place, DropRefusal>,
) -> [Offer; 2] {
    return [
        Offer::open(
            "new branch",
            theme::BLUE,
            Topic::Setting(branch),
        ),
        Offer {
            action: start.map(|place| return ProjectAction::Open(Topic::NewWorktree(place))),
            color: theme::GREEN,
            label: "new worktree",
        },
    ];
}

/// The lines of buttons of the sidebar for the dragged thing. A commit has none.
fn offers(
    snap: &RepoSnapshot,
    kind: &DragKind,
) -> Option<Vec<Vec<Offer>>> {
    match kind {
        DragKind::Branch(full) => return branch_offers(snap, full),
        DragKind::Commits(_) => return None,
        DragKind::Origin => {
            return Some(vec![vec![Offer::open(
                "edit url",
                NEUTRAL,
                Topic::Setting(Field::Origin),
            )]]);
        }
        DragKind::Stash(stash) => {
            return Some(vec![vec![Offer::open(
                "drop stash",
                theme::RED,
                Topic::DropStash(stash.clone()),
            )]]);
        }
        DragKind::Worktree(folder) => {
            return Some(vec![vec![Offer::open(
                "remove worktree",
                theme::RED,
                Topic::RemoveWorktree(folder.clone()),
            )]]);
        }
    }
}

/// The tags of a commit.
fn tags_at(
    snap: &RepoSnapshot,
    at: Oid,
) -> Vec<TagName> {
    return snap
        .commits
        .iter()
        .filter(|commit| return commit.oid == at)
        .flat_map(|commit| return &commit.refs)
        .filter_map(|label| return TagName::from_full(&label.name))
        .collect();
}

#[cfg(test)]
mod tests {
    use gitkree_core::names::WorktreeName;
    use gitkree_core::paths::GitFolder;
    use gitkree_core::paths::ProjectPath;
    use gitkree_core::paths::WorktreePath;
    use gitkree_core::positions::WorktreeIndex;
    use std::collections::HashMap;

    use egui_kittest::Harness;
    use git2::Oid;
    use gitkree_core::changes::WorktreeStatus;
    use gitkree_core::git::Item;
    use gitkree_core::git::ItemKind;
    use gitkree_core::git::RefKind;
    use gitkree_core::git::RefLabel;
    use gitkree_core::git::WorktreeInfo;
    use gitkree_core::graph::Layout;
    use gitkree_core::settings::Settings;

    use super::*;
    use crate::commit_menu;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::item_key;
    use crate::commit_menu::tests::ref_name;
    use crate::commit_menu::tests::remote_name;
    use crate::commit_menu::tests::stash;
    use crate::commit_menu::tests::tag_name;
    use crate::drag::Dragged;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::show as show_window;

    #[test]
    fn a_button_alone_is_in_the_middle() {
        let place = egui::Rect::from_min_size(
            egui::pos2(300.0, 0.0),
            egui::vec2(400.0, 100.0),
        );
        let window = dragged(DragKind::Origin, place);
        let label = window.painted()[0].rect.center().x;
        assert!(
            (label - place.center().x).abs() < 2.0,
            "{label}"
        );
    }

    fn branch(full: &str) -> DragKind {
        return DragKind::Branch(ref_name(full));
    }

    #[test]
    fn button_of_a_stash_asks_for_its_deletion() {
        assert_eq!(
            drops(&DragKind::Stash(stash("form"))),
            [opens(Topic::DropStash(stash("form")))]
        );
    }

    #[test]
    fn button_of_a_worktree_asks_for_its_removal() {
        let folder = WorktreePath::new("/wt/cart");
        assert_eq!(
            drops(&DragKind::Worktree(folder.clone())),
            [opens(Topic::RemoveWorktree(folder))]
        );
    }

    #[test]
    fn button_of_origin_opens_its_url() {
        assert_eq!(
            drops(&DragKind::Origin),
            [opens(Topic::Setting(Field::Origin))]
        );
    }

    #[test]
    fn buttons_accept_what_git_can_do_with_the_branch() {
        let free = "refs/heads/fix";
        assert_eq!(
            drops(&branch(free)),
            [
                Some(new_branch("fix")),
                opens(Topic::NewWorktree(Place::Branch(
                    ref_name(free)
                ))),
                opens(Topic::Setting(Field::Rename(
                    branch_name("fix")
                ))),
                opens(Topic::Setting(Field::Upstream(
                    branch_name("fix")
                ))),
                opens(Topic::DeleteBranch(branch_name("fix"))),
            ]
        );
        assert_eq!(
            drops(&branch("refs/heads/feat/cart")),
            [
                Some(new_branch("feat/cart")),
                None,
                opens(Topic::Setting(Field::Rename(
                    branch_name("feat/cart")
                ))),
                opens(Topic::Setting(Field::Upstream(
                    branch_name("feat/cart")
                ))),
                None,
            ],
            "a worktree has it"
        );
        let remote = "refs/remotes/origin/new";
        assert_eq!(
            drops(&branch(remote)),
            [
                Some(new_branch("origin/new")),
                opens(Topic::NewWorktree(Place::Branch(
                    ref_name(remote)
                ))),
                Some(on_remote("origin", "new")),
            ]
        );
        let on_fork = drops(&branch("refs/remotes/fork/new")).pop();
        assert_eq!(
            on_fork,
            Some(Some(on_remote("fork", "new")))
        );
        assert_eq!(
            drops(&branch("refs/remotes/origin/feat/cart")),
            [
                Some(new_branch("origin/feat/cart")),
                None,
                Some(on_remote("origin", "feat/cart")),
            ],
            "a worktree has its local branch, which stays"
        );
    }

    #[test]
    fn buttons_of_a_commit_create_and_the_ones_of_a_selection_are_missing() {
        let at = Oid::from_bytes(&[2; 20]).unwrap();
        assert_eq!(
            drops(&DragKind::Commits(vec![at])),
            [
                opens(Topic::Setting(Field::Create(at, None))),
                opens(Topic::NewWorktree(Place::Commit(at))),
                opens(Topic::Tag(at)),
            ]
        );
        assert!(
            offers(
                &snapshot(),
                &DragKind::Commits(vec![at])
            )
            .is_none()
        );
        let ctx = theme::tests::context();
        egui::DragAndDrop::set_payload(
            &ctx,
            Dragged {
                holders: Vec::new(),
                kind: DragKind::Commits(vec![at, at]),
                project: snapshot().path,
            },
        );
        assert!(commit_offers(&ctx, &snapshot()).is_none());
    }

    #[test]
    fn buttons_of_a_commit_with_tags_delete_one() {
        let mut snap = commit_menu::tests::snapshot();
        let row = &mut snap.commits[1];
        let at = row.oid;
        row.refs = [
            ("refs/heads/v1", RefKind::LocalBranch),
            ("refs/tags/meteok-v0.4.0", RefKind::Tag),
            (
                "refs/tags/podkast-v1.10.0",
                RefKind::Tag,
            ),
        ]
        .map(|(name, kind)| {
            return RefLabel {
                kind,
                name: ref_name(name),
            };
        })
        .to_vec();
        let ctx = theme::tests::context();
        egui::DragAndDrop::set_payload(
            &ctx,
            Dragged {
                holders: Vec::new(),
                kind: DragKind::Commits(vec![at]),
                project: snap.path.clone(),
            },
        );
        let delete = commit_offers(&ctx, &snap).unwrap().pop().unwrap();
        assert_eq!(delete.label, "delete tag");
        let tags = ["meteok-v0.4.0", "podkast-v1.10.0"].map(tag_name).to_vec();
        assert_eq!(
            delete.action.ok(),
            opens(Topic::DeleteTag(tags))
        );
    }

    #[test]
    fn buttons_tell_why_they_are_off() {
        let reasons = |full: &str| {
            let found = offers(&snapshot(), &branch(full)).unwrap().into_iter();
            return found
                .flatten()
                .map(|offer| return offer.action.err().map(|refusal| return refusal.to_string()))
                .collect::<Vec<Option<String>>>();
        };
        let taken = Some("feat/cart is in cart".to_owned());
        assert_eq!(
            reasons("refs/heads/feat/cart"),
            [None, taken.clone(), None, None, taken]
        );
        assert_eq!(
            reasons("refs/remotes/deleted/new"),
            [
                None,
                None,
                Some("The project has no remote deleted".to_owned())
            ]
        );
        assert!(offers(&snapshot(), &branch("refs/heads/gone")).is_none());
    }

    /// A window with the buttons at `place`, during the drag of a thing from its top left corner.
    fn dragged(
        kind: DragKind,
        place: egui::Rect,
    ) -> Harness<'static, Tested<(), ProjectAction>> {
        let snap = snapshot();
        let payload = Dragged {
            holders: Vec::new(),
            kind,
            project: snap.path.clone(),
        };
        let mut window = show_window(
            egui::vec2(1000.0, 600.0),
            (),
            move |ui, ()| {
                let action = match commit_offers(ui.ctx(), &snap) {
                    None => show(ui.ctx(), place, &snap),
                    Some(offers) => show_line(ui, place, offers),
                };
                drag::ghost(ui.ctx());
                return action;
            },
        );
        let start = egui::pos2(10.0, 10.0);
        window.hover_at(start);
        window.drag_at(start);
        window.run();
        egui::DragAndDrop::set_payload(&window.ctx, payload);
        window.run();
        return window;
    }

    /// Drags a thing, drops it on each button in turn, and gives what each drop asks for.
    fn drops(kind: &DragKind) -> Vec<Option<ProjectAction>> {
        let place = egui::Rect::from_min_size(
            egui::pos2(300.0, 0.0),
            egui::vec2(700.0, 600.0),
        );
        let labels: Vec<&str> = match kind {
            DragKind::Branch(_) | DragKind::Origin | DragKind::Stash(_) | DragKind::Worktree(_) => {
                let shown = offers(&snapshot(), kind).unwrap().into_iter().flatten();
                shown.map(|offer| return offer.label).collect()
            }
            DragKind::Commits(_) => vec!["new branch", "new worktree", "new tag"],
        };
        return labels
            .into_iter()
            .map(|label| {
                let mut window = dragged(kind.clone(), place);
                let end = window.center(label);
                window.move_to(end);
                assert_eq!(window.state_mut().answers(), []);
                window.release(end);
                assert!(
                    !window.has_text(label),
                    "no button after the drop"
                );
                return window.state_mut().answers().pop();
            })
            .collect();
    }

    fn new_branch(from: &str) -> ProjectAction {
        let at = Oid::from_bytes(&[1; 20]).unwrap();
        return ProjectAction::Open(Topic::Setting(Field::Create(
            at,
            Some(from.to_owned()),
        )));
    }

    fn on_remote(
        remote: &str,
        branch: &str,
    ) -> ProjectAction {
        return ProjectAction::Open(Topic::DeleteOnRemote(Target {
            branch: branch_name(branch),
            remote: remote_name(remote),
        }));
    }

    #[expect(clippy::unnecessary_wraps, reason = "compared with the action of a drop")]
    const fn opens(topic: Topic) -> Option<ProjectAction> {
        return Some(ProjectAction::Open(topic));
    }

    #[test]
    fn pinned_keeps_the_buttons_in_the_list() {
        let list = egui::Rect::from_min_max(
            egui::pos2(0.0, 50.0),
            egui::pos2(300.0, 450.0),
        );
        let top = |start: f32| {
            let place = egui::Rect::from_min_size(
                egui::pos2(10.0, start),
                egui::vec2(280.0, 50.0),
            );
            let shown = pinned(place, list);
            assert_eq!(shown.size(), place.size());
            return shown.top();
        };
        assert_eq!(top(200.0), 200.0, "at their place");
        assert!(
            (top(900.0) + 50.0 - 450.0).abs() < 0.01,
            "below the list"
        );
        assert_eq!(top(-300.0), 50.0, "above the list");
    }

    fn snapshot() -> RepoSnapshot {
        let item = |key: &str, worktree: Option<usize>| {
            return Item {
                divergence: None,
                is_rewritten: false,
                key: item_key(key),
                kind: ItemKind::LocalBranch,
                name: ref_name(key).short().to_owned(),
                tip: Oid::from_bytes(&[1; 20]).unwrap(),
                worktree: worktree.map(WorktreeIndex::new),
            };
        };
        return RepoSnapshot {
            colors: Vec::new(),
            commits: Vec::new(),
            git_dir: GitFolder::new(""),
            graph: Layout::default(),
            index: HashMap::new(),
            items: vec![
                item("refs/heads/feat/cart", Some(0)),
                item("refs/heads/fix", None),
                item("refs/remotes/deleted/new", None),
                item("refs/remotes/fork/new", None),
                item("refs/remotes/origin/feat/cart", None),
                item("refs/remotes/origin/new", None),
            ],
            name: String::new(),
            path: ProjectPath::new("/wt/shop"),
            settings: Settings {
                remotes: vec![
                    remote_name("fork"),
                    remote_name("origin"),
                ],
                ..Settings::default()
            },
            stashes: Vec::new(),
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: vec![WorktreeInfo {
                branch: Some(branch_name("feat/cart")),
                changes: WorktreeStatus::default(),
                head: None,
                locked: false,
                name: WorktreeName::new("cart".to_owned()),
                path: WorktreePath::new("/wt/cart"),
                prunable: false,
                progress: None,
                versus_main: None,
            }],
        };
    }

    #[test]
    fn the_name_under_the_pointer_tells_why_a_button_is_off() {
        let place = egui::Rect::from_min_size(
            egui::pos2(300.0, 0.0),
            egui::vec2(700.0, 100.0),
        );
        let mut window = dragged(branch("refs/heads/feat/cart"), place);
        let reason = "feat/cart\nfeat/cart is in cart";
        for (label, expected) in [
            ("new worktree", reason),
            ("new branch", "feat/cart"),
        ] {
            window.move_to(window.center(label));
            assert!(window.has_text(expected), "{label}");
        }
    }
}
