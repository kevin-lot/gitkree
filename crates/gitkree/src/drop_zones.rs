//! The buttons of a drag: what the user can do with the branch, the commit or the worktree.
//! The ones of a commit replace the titles of the graph. The others are under the sidebar items.

use eframe::egui::{
    self,
    Color32,
};
use gitkree_core::delete_remote_branch::Target;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::names::{
    BranchName,
    RefName,
};
use gitkree_exit::OrNone as _;

use crate::button;
use crate::dialog::Topic;
use crate::drag::{
    self,
    DragKind,
    Dragged,
};
use crate::settings_dialog::Field;
use crate::sidebar::{
    RemoteParts,
    folder_name,
    remote_parts,
};
use crate::theme;
use crate::worktree_dialog::Place;

/// The space between two buttons.
const GAP: f32 = theme::SMALL;
/// The color of a button that creates and deletes nothing.
const NEUTRAL: Color32 = Color32::from_rgb(136, 136, 144);

/// A button that accepts the dragged thing, or tells why it does not.
pub(crate) struct Zone {
    color: Color32,
    label: &'static str,
    /// What a drop opens, or why the button is off.
    state: Result<Topic, String>,
}

/// The buttons for a dragged commit. More than one commit has none: only a branch gets them.
pub(crate) fn commit_zones(ctx: &egui::Context, snap: &RepoSnapshot) -> Option<[Zone; 3]> {
    let dragged = drag::current(ctx, snap).or_none()?;
    match &dragged.kind {
        DragKind::Commits(commits) if commits.len() == 1 => {
            let at = commits.first().copied().or_none()?;
            let [branch, worktree] = new_zones(Field::Create(at, None), Ok(Place::Commit(at)));
            let tag = Zone {
                color: NEUTRAL,
                label: "new tag",
                state: Ok(Topic::Tag(at)),
            };
            return Some([branch, worktree, tag]);
        }
        DragKind::Branch(_) | DragKind::Commits(_) | DragKind::Origin | DragKind::Worktree(_) => {
            return None;
        }
    }
}

/// The height of the buttons for the dragged thing. None without a button.
pub(crate) fn height(ctx: &egui::Context, snap: &RepoSnapshot) -> Option<f32> {
    let dragged = drag::current(ctx, snap).or_none()?;
    let lines = zones(snap, &dragged.kind).or_none()?;
    let buttons: f32 = lines.iter().map(|_| return button::HEIGHT + GAP).sum();
    // The margin of the section is after the last line
    return Some(buttons - GAP);
}

/// The place of the buttons on the screen: `place`, or the bottom of the list when `place` is below it.
pub(crate) fn pinned(place: egui::Rect, list: egui::Rect) -> egui::Rect {
    let top = place
        .top()
        .min(list.bottom() - place.height())
        .max(list.top());
    return place.translate(egui::vec2(0.0, top - place.top()));
}

/// Shows the buttons in `place` during a drag, and gives the dialog that a drop opens.
pub(crate) fn show(ctx: &egui::Context, place: egui::Rect, snap: &RepoSnapshot) -> Option<Topic> {
    let dragged = drag::current(ctx, snap).or_none()?;
    let lines = zones(snap, &dragged.kind).or_none()?;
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
                    return zone_lines(card, lines);
                })
                .inner;
        })
        .inner;
}

/// Shows the buttons of a commit from the left of `place`, each one as wide as its text. A button without space goes on
/// the next line, over the rows. It gives the dialog that a drop opens.
pub(crate) fn show_line(ui: &mut egui::Ui, place: egui::Rect, zones: [Zone; 3]) -> Option<Topic> {
    let mut found = None;
    let mut start = place.min;
    for shown in zones {
        let size = egui::vec2(button::width(ui, shown.label), button::HEIGHT);
        if start.x > place.left() && start.x + size.x > place.right() {
            start = egui::pos2(place.left(), start.y + button::HEIGHT + GAP);
        }
        let rect = egui::Rect::from_min_size(start, size);
        start.x = rect.right() + GAP;
        let response = ui.allocate_rect(rect, egui::Sense::hover());
        found = zone(ui, shown, &response).or_else(|| return found.take());
    }
    return found;
}

/// The buttons for a branch: its full name. None when the snapshot does not have it any more.
fn branch_zones(snap: &RepoSnapshot, full: &RefName) -> Option<Vec<Vec<Zone>>> {
    let item = snap
        .items
        .iter()
        .find(|item| return item.full_name() == Some(full))
        .or_none()?;
    let taken = drag::holder(snap, full).map(|worktree| {
        return format!(
            "{} is in {}",
            drag::local_name(full),
            folder_name(&worktree.path)
        );
    });
    let new = new_zones(
        Field::Create(item.tip, Some(full.short().to_owned())),
        taken
            .clone()
            .map_or_else(|| return Ok(Place::Branch(full.clone())), Err),
    );
    let delete = Zone {
        color: theme::RED,
        label: "delete branch",
        state: deletion(snap, full, taken),
    };
    match item.local_branch() {
        None => return Some(vec![new.into_iter().chain([delete]).collect()]),
        Some(branch) => {
            let [rename, upstream] = [
                ("rename", Field::Rename(branch.clone())),
                ("set upstream", Field::Upstream(branch)),
            ]
            .map(|(label, field)| {
                return Zone {
                    color: NEUTRAL,
                    label,
                    state: Ok(Topic::Setting(field)),
                };
            });
            return Some(vec![new.into(), vec![rename, upstream, delete]]);
        }
    }
}

/// What deletes the branch, or why nothing can. `taken` tells which worktree has a local branch: a branch of a
/// remote can go away also then.
fn deletion(snap: &RepoSnapshot, full: &RefName, taken: Option<String>) -> Result<Topic, String> {
    match full.local_branch() {
        None => {}
        Some(branch) => {
            return taken.map_or(Ok(Topic::DeleteBranch(branch)), Err);
        }
    }
    let RemoteParts { branch, remote } = remote_parts(snap, full.short());
    let known = snap
        .settings
        .remotes
        .iter()
        .find(|name| return name.as_str() == remote);
    match (BranchName::new(branch), known) {
        (Ok(found), Some(name)) => {
            return Ok(Topic::DeleteOnRemote(Target {
                branch: found,
                remote: name.clone(),
            }));
        }
        (Err(_), _) | (_, None) => return Err(format!("The project has no remote {remote}")),
    }
}

/// The buttons that create a branch or a worktree. `start` is where the worktree starts, or why it cannot.
fn new_zones(branch: Field, start: Result<Place, String>) -> [Zone; 2] {
    return [
        Zone {
            color: theme::BLUE,
            label: "new branch",
            state: Ok(Topic::Setting(branch)),
        },
        Zone {
            color: theme::GREEN,
            label: "new worktree",
            state: start.map(Topic::NewWorktree),
        },
    ];
}

/// Draws one button, and gives its dialog when the user drops the thing on it. With the pointer on a button that is off,
/// the name that follows the pointer tells why.
fn zone(ui: &egui::Ui, shown: Zone, response: &egui::Response) -> Option<Topic> {
    let color = shown.state.is_ok().then_some(shown.color);
    button::drop(ui, response, shown.label, color);
    match shown.state {
        Err(reason) => {
            if response.contains_pointer() {
                drag::explain(ui.ctx(), reason);
            }
            return None;
        }
        Ok(topic) => {
            response.dnd_release_payload::<Dragged>().or_none()?;
            return Some(topic);
        }
    }
}

/// Draws a line of buttons that share the width. A button alone is as wide as its text, in the middle.
fn zone_line(ui: &mut egui::Ui, zones: Vec<Zone>) -> Option<Topic> {
    let count: f32 = zones.iter().map(|_| return 1.0).sum();
    let shared = (ui.available_width() - (count - 1.0) * GAP) / count;
    let width = match zones.as_slice() {
        [alone] => button::width(ui, alone.label),
        [] | [_, _, ..] => shared,
    };
    let size = egui::vec2(width, button::HEIGHT);
    let mut found = None;
    ui.horizontal(|line| {
        let used = count * width + (count - 1.0) * GAP;
        line.add_space((line.available_width() - used) / 2.0);
        for shown in zones {
            let (_, response) = line.allocate_exact_size(size, egui::Sense::hover());
            found = zone(line, shown, &response).or_else(|| return found.take());
        }
    });
    return found;
}

/// Draws the lines of buttons.
fn zone_lines(ui: &mut egui::Ui, lines: Vec<Vec<Zone>>) -> Option<Topic> {
    ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
    let mut found = None;
    for zones in lines {
        found = zone_line(ui, zones).or_else(|| return found.take());
    }
    return found;
}

/// The lines of buttons of the sidebar for the dragged thing. A commit has none.
fn zones(snap: &RepoSnapshot, kind: &DragKind) -> Option<Vec<Vec<Zone>>> {
    match kind {
        DragKind::Branch(full) => return branch_zones(snap, full),
        DragKind::Commits(_) => return None,
        DragKind::Origin => {
            return Some(vec![vec![Zone {
                color: NEUTRAL,
                label: "edit url",
                state: Ok(Topic::Setting(Field::Origin)),
            }]]);
        }
        DragKind::Worktree(folder) => {
            return Some(vec![vec![Zone {
                color: theme::RED,
                label: "remove worktree",
                state: Ok(Topic::RemoveWorktree(folder.clone())),
            }]]);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use git2::Oid;
    use gitkree_core::changes::WorktreeStatus;
    use gitkree_core::git::{
        Item,
        ItemKind,
        WorktreeInfo,
    };
    use gitkree_core::graph::Layout;
    use gitkree_core::settings::Settings;

    use super::*;
    use crate::commit_menu::tests::{
        branch_name,
        item_key,
        ref_name,
        remote_name,
    };

    #[test]
    fn a_button_alone_is_in_the_middle() {
        let snap = snapshot();
        let ctx = theme::tests::context();
        let place = egui::Rect::from_min_size(egui::pos2(300.0, 0.0), egui::vec2(400.0, 100.0));
        egui::DragAndDrop::set_payload(
            &ctx,
            Dragged {
                holders: Vec::new(),
                kind: DragKind::Origin,
                project: snap.path.clone(),
            },
        );
        let frame = || {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                show(ui.ctx(), place, &snap);
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return output.shapes.clone();
        };
        // The first frame of an area only measures it
        frame();
        let shapes = frame();
        let label = shapes
            .iter()
            .find(|clipped| return matches!(&clipped.shape, egui::Shape::Text(_)))
            .map(|clipped| return clipped.shape.visual_bounding_rect().center().x)
            .unwrap();
        assert!((label - place.center().x).abs() < 2.0, "{label}");
    }

    fn branch(full: &str) -> DragKind {
        return DragKind::Branch(ref_name(full));
    }

    /// Drags a thing, drops it on each zone in turn, and gives what each drop opens.
    fn drops(kind: &DragKind) -> Vec<Option<Topic>> {
        let snap = snapshot();
        let ctx = theme::tests::context();
        let place = egui::Rect::from_min_size(egui::pos2(300.0, 0.0), egui::vec2(700.0, 600.0));
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 600.0),
                )),
                ..Default::default()
            };
            let mut topic = None;
            let mut output = ctx.run_ui(input, |ui| {
                topic = match commit_zones(ui.ctx(), &snap) {
                    None => show(ui.ctx(), place, &snap),
                    Some(zones) => show_line(ui, place, zones),
                };
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return (topic, output.shapes.clone());
        };
        let button = |pos: egui::Pos2, pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        let labels: Vec<&str> = match kind {
            DragKind::Branch(_) | DragKind::Origin | DragKind::Worktree(_) => {
                let shown = zones(&snap, kind).unwrap().into_iter().flatten();
                shown.map(|zone| return zone.label).collect()
            }
            DragKind::Commits(_) => vec!["new branch", "new worktree", "new tag"],
        };
        return labels.into_iter().map(|label| {
            let start = egui::pos2(10.0, 10.0);
            frame(vec![egui::Event::PointerMoved(start), button(start, true)]);
            egui::DragAndDrop::set_payload(
                &ctx,
                Dragged {
                    holders: Vec::new(),
                    kind: kind.clone(),
                    project: snap.path.clone(),
                },
            );
            frame(Vec::new());
            let (_, shapes) = frame(Vec::new());
            let end = shapes
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == label);
                })
                .map(|clipped| return clipped.shape.visual_bounding_rect().center())
                .unwrap();
            frame(vec![egui::Event::PointerMoved(end)]);
            let (topic, _) = frame(vec![button(end, false)]);
            let (_, after) = frame(Vec::new());
            assert!(after.is_empty(), "no zone after the drop");
            return topic;
        })
        .collect();
    }

    fn new_branch(from: &str) -> Topic {
        return Topic::Setting(Field::Create(
            Oid::from_bytes(&[1; 20]).unwrap(),
            Some(from.to_owned()),
        ));
    }

    fn on_remote(remote: &str, branch: &str) -> Topic {
        return Topic::DeleteOnRemote(Target {
            branch: branch_name(branch),
            remote: remote_name(remote),
        });
    }

    #[test]
    fn pinned_keeps_the_buttons_in_the_list() {
        let list = egui::Rect::from_min_max(egui::pos2(0.0, 50.0), egui::pos2(300.0, 450.0));
        let top = |start: f32| {
            let place = egui::Rect::from_min_size(egui::pos2(10.0, start), egui::vec2(280.0, 50.0));
            let shown = pinned(place, list);
            assert_eq!(shown.size(), place.size());
            return shown.top();
        };
        assert_eq!(top(200.0), 200.0, "at their place");
        assert!((top(900.0) + 50.0 - 450.0).abs() < 0.01, "below the list");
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
                worktree,
            };
        };
        return RepoSnapshot {
            colors: Vec::new(),
            commits: Vec::new(),
            git_dir: PathBuf::new(),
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
            path: PathBuf::from("/wt/shop"),
            settings: Settings {
                remotes: vec![remote_name("fork"), remote_name("origin")],
                ..Settings::default()
            },
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: vec![WorktreeInfo {
                branch: Some(branch_name("feat/cart")),
                changes: WorktreeStatus::default(),
                head: None,
                locked: false,
                name: "cart".to_owned(),
                path: PathBuf::from("/wt/cart"),
                prunable: false,
                versus_main: None,
            }],
        };
    }

    #[test]
    fn the_name_under_the_pointer_tells_why_a_button_is_off() {
        let snap = snapshot();
        let ctx = theme::tests::context();
        let place = egui::Rect::from_min_size(egui::pos2(300.0, 0.0), egui::vec2(700.0, 100.0));
        egui::DragAndDrop::set_payload(
            &ctx,
            Dragged {
                holders: Vec::new(),
                kind: branch("refs/heads/feat/cart"),
                project: snap.path.clone(),
            },
        );
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                show(ui.ctx(), place, &snap);
                drag::ghost(ui.ctx());
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return output
                .shapes
                .iter()
                .filter_map(|clipped| {
                    #[expect(clippy::wildcard_enum_match_arm, reason = "only a text has a text")]
                    match &clipped.shape {
                        egui::Shape::Text(text) => {
                            let center = clipped.shape.visual_bounding_rect().center();
                            return Some((text.galley.text().to_owned(), center));
                        }
                        _ => return None,
                    }
                })
                .collect::<HashMap<_, _>>();
        };
        frame(Vec::new());
        let places = frame(Vec::new());
        let reason = "feat/cart\nfeat/cart is in cart";
        for (label, expected) in [("new worktree", reason), ("new branch", "feat/cart")] {
            frame(vec![egui::Event::PointerMoved(places[label])]);
            assert!(frame(Vec::new()).contains_key(expected), "{label}");
        }
    }

    #[test]
    fn zone_of_a_worktree_asks_for_its_removal() {
        let folder = PathBuf::from("/wt/cart");
        assert_eq!(
            drops(&DragKind::Worktree(folder.clone())),
            [Some(Topic::RemoveWorktree(folder))]
        );
    }

    #[test]
    fn zone_of_origin_opens_its_url() {
        assert_eq!(
            drops(&DragKind::Origin),
            [Some(Topic::Setting(Field::Origin))]
        );
    }

    #[test]
    fn zones_accept_what_git_can_do_with_the_branch() {
        let free = "refs/heads/fix";
        assert_eq!(
            drops(&branch(free)),
            [
                Some(new_branch("fix")),
                Some(Topic::NewWorktree(Place::Branch(ref_name(free)))),
                Some(Topic::Setting(Field::Rename(branch_name("fix")))),
                Some(Topic::Setting(Field::Upstream(branch_name("fix")))),
                Some(Topic::DeleteBranch(branch_name("fix"))),
            ]
        );
        assert_eq!(
            drops(&branch("refs/heads/feat/cart")),
            [
                Some(new_branch("feat/cart")),
                None,
                Some(Topic::Setting(Field::Rename(branch_name("feat/cart")))),
                Some(Topic::Setting(Field::Upstream(branch_name("feat/cart")))),
                None,
            ],
            "a worktree has it"
        );
        let remote = "refs/remotes/origin/new";
        assert_eq!(
            drops(&branch(remote)),
            [
                Some(new_branch("origin/new")),
                Some(Topic::NewWorktree(Place::Branch(ref_name(remote)))),
                Some(on_remote("origin", "new")),
            ]
        );
        let on_fork = drops(&branch("refs/remotes/fork/new")).pop();
        assert_eq!(on_fork, Some(Some(on_remote("fork", "new"))));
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
    fn zones_of_a_commit_create_and_the_ones_of_a_selection_are_missing() {
        let at = Oid::from_bytes(&[2; 20]).unwrap();
        assert_eq!(
            drops(&DragKind::Commits(vec![at])),
            [
                Some(Topic::Setting(Field::Create(at, None))),
                Some(Topic::NewWorktree(Place::Commit(at))),
                Some(Topic::Tag(at)),
            ]
        );
        assert!(zones(&snapshot(), &DragKind::Commits(vec![at])).is_none());
        let ctx = theme::tests::context();
        egui::DragAndDrop::set_payload(
            &ctx,
            Dragged {
                holders: Vec::new(),
                kind: DragKind::Commits(vec![at, at]),
                project: snapshot().path,
            },
        );
        assert!(commit_zones(&ctx, &snapshot()).is_none());
    }

    #[test]
    fn zones_tell_why_they_are_off() {
        let reasons = |full: &str| {
            let found = zones(&snapshot(), &branch(full)).unwrap().into_iter();
            return found
                .flatten()
                .map(|zone| return zone.state.err())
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
        assert!(zones(&snapshot(), &branch("refs/heads/gone")).is_none());
    }
}
