//! The three buttons under the items of the sidebar during the drag of a branch: a new branch from it, a new
//! worktree for it, and its deletion.

use eframe::egui::{
    self,
    Color32,
    RichText,
};
use gitkree_core::delete_remote_branch::Target;
use gitkree_core::git::{
    LOCAL_PREFIX,
    RepoSnapshot,
};
use gitkree_exit::OrNone as _;

use crate::dialog::Topic;
use crate::drag::{
    self,
    Dragged,
};
use crate::icons;
use crate::rebase_dialog::short_name;
use crate::settings_dialog::Field;
use crate::sidebar::{
    folder_name,
    remote_parts,
};
use crate::theme;

/// The height of the buttons, and of the line below them that tells why one is off.
pub(crate) const HEIGHT: f32 = ZONE_H + REASON_H;

/// The space between two buttons.
const GAP: f32 = 8.0;
const LABEL_FONT: f32 = 12.0;
const REASON_H: f32 = 22.0;
const ZONE_H: f32 = 44.0;

/// A button that accepts a branch, or tells why it does not.
struct Zone {
    color: Color32,
    icon: &'static str,
    label: &'static str,
    /// What a drop opens, or why the button is off.
    state: Result<Topic, String>,
}

/// The place of the buttons on the screen: `place`, or the bottom of the list when `place` is below it.
pub(crate) fn pinned(place: egui::Rect, list: egui::Rect) -> egui::Rect {
    let top = place
        .top()
        .min(list.bottom() - place.height())
        .max(list.top());
    return place.translate(egui::vec2(0.0, top - place.top()));
}

/// Shows the buttons in `place` during the drag of a branch, and gives the dialog that a drop opens.
pub(crate) fn show(ctx: &egui::Context, place: egui::Rect, snap: &RepoSnapshot) -> Option<Topic> {
    let full = drag::current_branch(ctx, snap).or_none()?;
    let zones = zones(snap, &full).or_none()?;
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
                    return zone_line(card, zones);
                })
                .inner;
        })
        .inner;
}

/// What deletes the branch, or why nothing can. `taken` tells which worktree has a local branch: a branch of a
/// remote can go away also then.
fn deletion(snap: &RepoSnapshot, full: &str, taken: Option<String>) -> Result<Topic, String> {
    match full.strip_prefix(LOCAL_PREFIX) {
        None => {}
        Some(branch) => {
            return taken.map_or_else(|| return Ok(Topic::DeleteBranch(branch.to_owned())), Err);
        }
    }
    let (remote, branch) = remote_parts(snap, short_name(full));
    if snap
        .settings
        .remotes
        .iter()
        .any(|name| return name == remote)
    {
        return Ok(Topic::DeleteOnRemote(Target {
            branch: branch.to_owned(),
            remote: remote.to_owned(),
        }));
    }
    return Err(format!("The project has no remote {remote}"));
}

/// Draws one button, and gives its dialog when the user drops the branch on it, or why it is off when the
/// pointer is on it.
fn zone(ui: &mut egui::Ui, shown: Zone, size: egui::Vec2) -> Option<Result<Topic, String>> {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let is_pointed = response.contains_pointer();
    let (fill, text) = zone_colors(ui.visuals(), &shown, is_pointed);
    let painter = ui.painter();
    painter.rect_filled(rect, egui::CornerRadius::same(10), fill);
    for (part, font_size, height) in [(shown.icon, 16.0, 0.32), (shown.label, LABEL_FONT, 0.72)] {
        painter.text(
            egui::pos2(rect.center().x, egui::lerp(rect.y_range(), height)),
            egui::Align2::CENTER_CENTER,
            part,
            egui::FontId::proportional(font_size),
            text,
        );
    }
    match shown.state {
        Err(reason) => return is_pointed.then_some(Err(reason)),
        Ok(topic) => {
            response.dnd_release_payload::<Dragged>().or_none()?;
            return Some(Ok(topic));
        }
    }
}

/// The background of a button, and the color of its icon and of its text.
fn zone_colors(visuals: &egui::Visuals, shown: &Zone, is_pointed: bool) -> (Color32, Color32) {
    if shown.state.is_err() {
        let text = visuals.weak_text_color().gamma_multiply(0.6);
        return (visuals.widgets.inactive.weak_bg_fill, text);
    }
    let fill = theme::tint(visuals, shown.color);
    if is_pointed {
        let stronger = fill.lerp_to_gamma(shown.color, 0.35);
        return (stronger, visuals.strong_text_color());
    }
    return (fill, theme::ink(visuals, shown.color));
}

/// Draws the three buttons on one line, and the reason of the one under the pointer below them.
fn zone_line(ui: &mut egui::Ui, zones: [Zone; 3]) -> Option<Topic> {
    ui.spacing_mut().item_spacing = egui::vec2(GAP, 4.0);
    let size = egui::vec2((ui.available_width() - 2.0 * GAP) / 3.0, ZONE_H);
    let mut found = None;
    ui.horizontal(|line| {
        for shown in zones {
            found = zone(line, shown, size).or_else(|| return found.take());
        }
    });
    match found.or_none()? {
        Err(reason) => {
            let text = RichText::new(reason).size(LABEL_FONT).weak();
            ui.add(egui::Label::new(text).truncate());
            return None;
        }
        Ok(topic) => return Some(topic),
    }
}

/// The buttons for a branch: its full name. None when the snapshot does not have it any more.
fn zones(snap: &RepoSnapshot, full: &str) -> Option<[Zone; 3]> {
    let item = snap
        .items
        .iter()
        .find(|item| return item.key == full)
        .or_none()?;
    let taken = drag::holder(snap, full).map(|worktree| {
        return format!(
            "{} is in {}",
            drag::local_name(full),
            folder_name(&worktree.path)
        );
    });
    return Some([
        Zone {
            color: theme::BLUE,
            icon: icons::ADD,
            label: "New branch",
            state: Ok(Topic::Setting(Field::Create(
                item.tip,
                Some(short_name(full).to_owned()),
            ))),
        },
        Zone {
            color: theme::GREEN,
            icon: icons::LINKED_WORKTREE,
            label: "New worktree",
            state: taken
                .clone()
                .map_or_else(|| return Ok(Topic::NewWorktree(full.to_owned())), Err),
        },
        Zone {
            color: theme::RED,
            icon: icons::TRASH,
            label: "Delete branch",
            state: deletion(snap, full, taken),
        },
    ]);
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
    use crate::drag::DragKind;

    /// Drags a branch, drops it on each zone in turn, and gives what each drop opens.
    fn drops(full: &str) -> [Option<Topic>; 3] {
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
            let mut output = ctx.run_ui(input, |ui| topic = show(ui.ctx(), place, &snap));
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
        let labels = zones(&snap, full).unwrap().map(|zone| return zone.label);
        return labels.map(|label| {
            let start = egui::pos2(10.0, 10.0);
            frame(vec![egui::Event::PointerMoved(start), button(start, true)]);
            egui::DragAndDrop::set_payload(
                &ctx,
                Dragged {
                    kind: DragKind::Branch(full.to_owned()),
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
        });
    }

    fn new_branch(from: &str) -> Topic {
        return Topic::Setting(Field::Create(
            Oid::from_bytes(&[1; 20]).unwrap(),
            Some(from.to_owned()),
        ));
    }

    fn on_remote(remote: &str, branch: &str) -> Topic {
        return Topic::DeleteOnRemote(Target {
            branch: branch.to_owned(),
            remote: remote.to_owned(),
        });
    }

    #[test]
    fn pinned_keeps_the_buttons_in_the_list() {
        let list = egui::Rect::from_min_max(egui::pos2(0.0, 50.0), egui::pos2(300.0, 450.0));
        let top = |start: f32| {
            let place =
                egui::Rect::from_min_size(egui::pos2(10.0, start), egui::vec2(280.0, HEIGHT));
            let shown = pinned(place, list);
            assert_eq!(shown.size(), place.size());
            return shown.top();
        };
        assert_eq!(top(200.0), 200.0, "at their place");
        assert!((top(900.0) + HEIGHT - 450.0).abs() < 0.01, "below the list");
        assert_eq!(top(-300.0), 50.0, "above the list");
    }

    fn snapshot() -> RepoSnapshot {
        let item = |key: &str, worktree: Option<usize>| {
            return Item {
                divergence: None,
                is_rewritten: false,
                key: key.to_owned(),
                kind: ItemKind::LocalBranch,
                name: short_name(key).to_owned(),
                tip: Oid::from_bytes(&[1; 20]).unwrap(),
                worktree,
            };
        };
        return RepoSnapshot {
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
                remotes: vec!["fork".to_owned(), "origin".to_owned()],
                ..Settings::default()
            },
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: vec![WorktreeInfo {
                branch: Some("feat/cart".to_owned()),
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
    fn zones_accept_what_git_can_do_with_the_branch() {
        let free = "refs/heads/fix";
        assert_eq!(
            drops(free),
            [
                Some(new_branch("fix")),
                Some(Topic::NewWorktree(free.to_owned())),
                Some(Topic::DeleteBranch("fix".to_owned())),
            ]
        );
        assert_eq!(
            drops("refs/heads/feat/cart"),
            [Some(new_branch("feat/cart")), None, None],
            "a worktree has it"
        );
        let remote = "refs/remotes/origin/new";
        assert_eq!(
            drops(remote),
            [
                Some(new_branch("origin/new")),
                Some(Topic::NewWorktree(remote.to_owned())),
                Some(on_remote("origin", "new")),
            ]
        );
        let [_, _, on_fork] = drops("refs/remotes/fork/new");
        assert_eq!(on_fork, Some(on_remote("fork", "new")));
        assert_eq!(
            drops("refs/remotes/origin/feat/cart"),
            [
                Some(new_branch("origin/feat/cart")),
                None,
                Some(on_remote("origin", "feat/cart")),
            ],
            "a worktree has its local branch, which stays"
        );
    }

    #[test]
    fn zones_tell_why_they_are_off() {
        let reasons = |full: &str| {
            let found = zones(&snapshot(), full).unwrap();
            return found.map(|zone| return zone.state.err());
        };
        let taken = Some("feat/cart is in cart".to_owned());
        assert_eq!(
            reasons("refs/heads/feat/cart"),
            [None, taken.clone(), taken]
        );
        assert_eq!(
            reasons("refs/remotes/deleted/new"),
            [
                None,
                None,
                Some("The project has no remote deleted".to_owned())
            ]
        );
        assert!(zones(&snapshot(), "refs/heads/gone").is_none());
    }
}
