//! The three zones over the graph during the drag of a branch: a new branch from it, a new worktree for it,
//! and its deletion.

use eframe::egui::{
    self,
    Color32,
    RichText,
};
use gitkree_core::git::{
    LOCAL_PREFIX,
    RepoSnapshot,
};
use gitkree_exit::OrNone as _;

use crate::dialog::Topic;
use crate::drag::{
    self,
    DragKind,
    Dragged,
};
use crate::icons;
use crate::rebase_dialog::short_name;
use crate::settings_dialog::Field;
use crate::sidebar::folder_name;

/// The space between two zones.
const GAP: f32 = 10.0;
const NEW_BRANCH_COLOR: Color32 = Color32::from_rgb(55, 138, 221);
const ORIGIN_PREFIX: &str = "refs/remotes/origin/";
/// The size of the text that tells why a zone is off.
const REASON_FONT: f32 = 12.0;
/// The space between the zones and the border of the graph.
const SIDE: f32 = 24.0;
const ZONE_H: f32 = 104.0;
/// The highest width of a zone.
const ZONE_MAX_W: f32 = 190.0;

/// A place that accepts a branch, or tells why it does not.
struct Zone {
    color: Color32,
    icon: &'static str,
    label: &'static str,
    /// What a drop opens, or why the zone is off.
    state: Result<Topic, String>,
}

/// Shows the zones in the middle of `place` during the drag of a branch, and gives the dialog that a drop
/// opens.
pub(crate) fn show(ctx: &egui::Context, place: egui::Rect, snap: &RepoSnapshot) -> Option<Topic> {
    let full = match drag::current(ctx, snap) {
        None | Some(DragKind::Commit(_)) => return None,
        Some(DragKind::Branch(full)) => full,
    };
    let zones = zones(&ctx.global_style().visuals, snap, &full).or_none()?;
    let width = ((place.width() - 2.0 * (SIDE + GAP)) / 3.0).clamp(1.0, ZONE_MAX_W);
    let size = egui::vec2(width, ZONE_H);
    return egui::Area::new(egui::Id::unique("drop_zones"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(place.center())
        .show(ctx, |area| {
            let frame = egui::Frame::popup(area.style()).inner_margin(GAP);
            return frame
                .show(area, |card| return zone_line(card, zones, size))
                .inner;
        })
        .inner;
}

/// The zone that deletes the branch. `taken` tells which worktree has a local branch: a branch of `origin` can
/// go away also then.
fn deletion_zone(color: Color32, full: &str, taken: Option<String>) -> Zone {
    let on_origin = full.strip_prefix(ORIGIN_PREFIX).map(|branch| {
        return Zone {
            color,
            icon: icons::TRASH,
            label: "Delete on origin",
            state: Ok(Topic::DeleteOnOrigin(branch.to_owned())),
        };
    });
    return on_origin.unwrap_or_else(|| {
        let topic = full
            .strip_prefix(LOCAL_PREFIX)
            .ok_or_else(|| return "Not a branch of origin".to_owned())
            .map(|branch| return Topic::DeleteBranch(branch.to_owned()));
        return Zone {
            color,
            icon: icons::TRASH,
            label: "Delete branch",
            state: topic.and_then(|found| return taken.map_or(Ok(found), Err)),
        };
    });
}

/// Draws one zone, and gives its dialog when the user drops the branch on it.
fn zone(ui: &mut egui::Ui, shown: Zone, size: egui::Vec2) -> Option<Topic> {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let is_on = shown.state.is_ok();
    let color = zone_color(ui.visuals(), &shown);
    let strength = zone_strength(is_on, response.contains_pointer());
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius::same(8),
        color.gamma_multiply(strength),
    );
    let mut content = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(8.0))
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    content.add_space(8.0);
    content.label(RichText::new(shown.icon).size(22.0).color(color));
    content.label(RichText::new(shown.label).color(color));
    match shown.state {
        Err(reason) => {
            content
                .add(egui::Label::new(RichText::new(reason).size(REASON_FONT).weak()).truncate());
            return None;
        }
        Ok(topic) => {
            response.dnd_release_payload::<Dragged>().or_none()?;
            return Some(topic);
        }
    }
}

fn zone_color(visuals: &egui::Visuals, shown: &Zone) -> Color32 {
    if shown.state.is_err() {
        return visuals.weak_text_color();
    }
    return shown.color;
}

fn zone_line(ui: &mut egui::Ui, zones: [Zone; 3], size: egui::Vec2) -> Option<Topic> {
    ui.spacing_mut().item_spacing.x = GAP;
    let mut dropped = None;
    ui.horizontal(|line| {
        for shown in zones {
            dropped = zone(line, shown, size).or_else(|| return dropped.take());
        }
    });
    return dropped;
}

/// How strong the background of a zone is.
const fn zone_strength(is_on: bool, is_pointed: bool) -> f32 {
    if !is_on {
        return 0.06;
    }
    if is_pointed {
        return 0.4;
    }
    return 0.14;
}

/// The zones for a branch: its full name. None when the snapshot does not have it any more.
fn zones(visuals: &egui::Visuals, snap: &RepoSnapshot, full: &str) -> Option<[Zone; 3]> {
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
            color: NEW_BRANCH_COLOR,
            icon: icons::ADD,
            label: "New branch",
            state: Ok(Topic::Setting(Field::Create(
                item.tip,
                Some(short_name(full).to_owned()),
            ))),
        },
        Zone {
            color: visuals.text_color(),
            icon: icons::LINKED_WORKTREE,
            label: "New worktree",
            state: taken
                .clone()
                .map_or_else(|| return Ok(Topic::NewWorktree(full.to_owned())), Err),
        },
        deletion_zone(visuals.error_fg_color, full, taken),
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

    /// Drags a branch, drops it on each zone in turn, and gives what each drop opens.
    fn drops(full: &str) -> [Option<Topic>; 3] {
        let snap = snapshot();
        let ctx = egui::Context::default();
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
        let labels = zones(&egui::Visuals::dark(), &snap, full)
            .unwrap()
            .map(|zone| return zone.label);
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
                item("refs/remotes/fork/new", None),
                item("refs/remotes/origin/feat/cart", None),
                item("refs/remotes/origin/new", None),
            ],
            name: String::new(),
            path: PathBuf::from("/wt/shop"),
            settings: Settings::default(),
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
                Some(Topic::DeleteOnOrigin("new".to_owned())),
            ]
        );
        assert_eq!(
            drops("refs/remotes/origin/feat/cart"),
            [
                Some(new_branch("origin/feat/cart")),
                None,
                Some(Topic::DeleteOnOrigin("feat/cart".to_owned())),
            ],
            "a worktree has its local branch, which stays"
        );
    }

    #[test]
    fn zones_tell_why_they_are_off() {
        let reasons = |full: &str| {
            let found = zones(&egui::Visuals::dark(), &snapshot(), full).unwrap();
            return found.map(|zone| return zone.state.err());
        };
        let taken = Some("feat/cart is in cart".to_owned());
        assert_eq!(
            reasons("refs/heads/feat/cart"),
            [None, taken.clone(), taken]
        );
        assert_eq!(
            reasons("refs/remotes/fork/new"),
            [None, None, Some("Not a branch of origin".to_owned())]
        );
        assert!(zones(&egui::Visuals::dark(), &snapshot(), "refs/heads/gone").is_none());
    }
}
