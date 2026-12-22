//! The drag and drop of a branch or of a commit: what moves, what a place of the sidebar does with it, and
//! the name that follows the pointer.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    Color32,
    CursorIcon,
};
use git2::Oid;
use gitkree_core::git::{
    self,
    Item,
    LOCAL_PREFIX,
    RepoSnapshot,
    WorktreeInfo,
};
use gitkree_exit::OrNone as _;

use crate::dialog::Topic;
use crate::rebase_dialog::short_name;
use crate::sidebar::ItemAction;
use crate::theme;

/// The space between the pointer and the name that follows it.
const GHOST_OFFSET: egui::Vec2 = egui::vec2(24.0, 16.0);
/// The space around the name that follows the pointer.
const GHOST_PADDING: egui::Vec2 = egui::vec2(8.0, 4.0);
const PICK_COLOR: Color32 = theme::BLUE;
const REBASE_COLOR: Color32 = Color32::from_rgb(127, 119, 221);
const REMOTE_PREFIX: &str = "refs/remotes/";
const SWITCH_COLOR: Color32 = theme::GREEN;

/// What the user drags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DragKind {
    /// A local or a remote branch: its full name.
    Branch(String),
    /// A commit of the graph.
    Commit(Oid),
}

/// A thing that the user drags, and its project: a drop is possible only in its project.
pub(crate) struct Dragged {
    pub kind: DragKind,
    pub project: PathBuf,
}

/// What a drop does in a place: the place shows its name in its color.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Offer {
    pub action: ItemAction,
    pub color: Color32,
    pub label: &'static str,
}

/// Gives the action of the offer when the user drops the thing on the place.
pub(crate) fn accept(response: &egui::Response, offer: Option<Offer>) -> Option<ItemAction> {
    let accepted = offer.or_none()?;
    response.dnd_release_payload::<Dragged>().or_none()?;
    return Some(accepted.action);
}

/// What a drop on the name of a branch does: a local branch is rebased onto it, and a commit is applied on
/// it when a worktree has it.
pub(crate) fn branch_offer(item: &Item, kind: &DragKind) -> Option<Offer> {
    match kind {
        DragKind::Branch(full) => {
            let branch = full.strip_prefix(LOCAL_PREFIX).or_none()?;
            let is_other = item.key.starts_with("refs/") && item.key != *full;
            return is_other.then(|| {
                return Offer {
                    action: ItemAction::Open(Topic::Rebase {
                        branch: branch.to_owned(),
                        onto: item.key.clone(),
                    }),
                    color: REBASE_COLOR,
                    label: "rebase onto",
                };
            });
        }
        DragKind::Commit(oid) => {
            item.worktree.or_none()?;
            let branch = item.key.strip_prefix(LOCAL_PREFIX).or_none()?;
            return Some(pick_offer(*oid, branch));
        }
    }
}

/// What is dragged now, when it is of this project.
pub(crate) fn current(ctx: &egui::Context, snap: &RepoSnapshot) -> Option<DragKind> {
    let dragged = egui::DragAndDrop::payload::<Dragged>(ctx).or_none()?;
    return (dragged.project == snap.path).then(|| return dragged.kind.clone());
}

/// The full name of the branch that the user drags, when it is of this project.
pub(crate) fn current_branch(ctx: &egui::Context, snap: &RepoSnapshot) -> Option<String> {
    match current(ctx, snap) {
        None | Some(DragKind::Commit(_)) => return None,
        Some(DragKind::Branch(full)) => return Some(full),
    }
}

/// Draws the name of the dragged thing next to the pointer.
pub(crate) fn ghost(ctx: &egui::Context) {
    let dragged = egui::DragAndDrop::payload::<Dragged>(ctx);
    let pointer = ctx.pointer_interact_pos();
    match (dragged, pointer) {
        (None, _) | (_, None) => {}
        (Some(thing), Some(pos)) => ghost_at(ctx, &thing.kind, pos),
    }
}

/// The worktree that has the branch, or the local branch of a remote branch: git keeps a branch in one
/// worktree only.
pub(crate) fn holder<'snap>(snap: &'snap RepoSnapshot, full: &str) -> Option<&'snap WorktreeInfo> {
    let key = format!("{LOCAL_PREFIX}{}", local_name(full));
    let position = snap
        .items
        .iter()
        .find(|item| return item.key == key)
        .and_then(|item| return item.worktree)
        .or_none()?;
    return snap.worktrees.get(position);
}

/// The short name of a local branch, or of the local branch that a remote branch gives.
pub(crate) fn local_name(full: &str) -> &str {
    return full
        .strip_prefix(REMOTE_PREFIX)
        .and_then(|remote| return remote.split_once('/'))
        .map_or_else(|| return short_name(full), |(_, branch)| return branch);
}

/// Starts the drag of a thing of a project.
pub(crate) fn start(response: &egui::Response, kind: DragKind, project: &Path) {
    if response.drag_started() {
        response.dnd_set_drag_payload(Dragged {
            kind,
            project: project.to_path_buf(),
        });
    }
    if response.dragged() {
        response.ctx.set_cursor_icon(CursorIcon::Grabbing);
    }
}

/// What a drop on the name of a worktree does: it switches to a branch that no worktree has, and a commit
/// is applied on its branch. `branch` is the short name of its branch.
pub(crate) fn worktree_offer(
    snap: &RepoSnapshot,
    folder: &Path,
    branch: Option<&str>,
    kind: &DragKind,
) -> Option<Offer> {
    match kind {
        DragKind::Branch(full) => {
            return holder(snap, full).is_none().then(|| {
                return Offer {
                    action: ItemAction::SwitchIn(folder.to_path_buf(), full.clone()),
                    color: SWITCH_COLOR,
                    label: "switch",
                };
            });
        }
        DragKind::Commit(oid) => return branch.map(|name| return pick_offer(*oid, name)),
    }
}

fn ghost_at(ctx: &egui::Context, kind: &DragKind, pos: egui::Pos2) {
    let name = match kind {
        DragKind::Branch(full) => short_name(full).to_owned(),
        DragKind::Commit(oid) => git::short_id(*oid),
    };
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("drag_ghost"));
    let painter = ctx.layer_painter(layer);
    let visuals = ctx.global_style().visuals.clone();
    let galley = painter.layout_no_wrap(
        name,
        egui::FontId::proportional(13.0),
        visuals.strong_text_color(),
    );
    let text = egui::Rect::from_min_size(pos, galley.size()).translate(GHOST_OFFSET);
    painter.rect(
        text.expand2(GHOST_PADDING),
        egui::CornerRadius::same(6),
        visuals.window_fill,
        visuals.window_stroke,
        egui::StrokeKind::Inside,
    );
    painter.galley(text.min, galley, visuals.strong_text_color());
}

fn pick_offer(oid: Oid, branch: &str) -> Offer {
    return Offer {
        action: ItemAction::Pick(oid, branch.to_owned()),
        color: PICK_COLOR,
        label: "cherry-pick",
    };
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use gitkree_core::changes::WorktreeStatus;
    use gitkree_core::git::ItemKind;
    use gitkree_core::graph::Layout;
    use gitkree_core::settings::Settings;

    use super::*;

    #[test]
    fn a_commit_goes_on_the_branch_of_a_worktree_only() {
        let snap = snapshot();
        let oid = Oid::from_bytes(&[2; 20]).unwrap();
        let commit = DragKind::Commit(oid);
        let label = |offer: Option<Offer>| return offer.map(|found| return found.action);
        let picked = Some(ItemAction::Pick(oid, "feat/cart".to_owned()));
        assert_eq!(label(branch_offer(&snap.items[0], &commit)), picked);
        assert_eq!(label(branch_offer(&snap.items[1], &commit)), None, "free");
        let folder = Path::new("/wt/cart");
        let on_title =
            |branch: Option<&str>| return label(worktree_offer(&snap, folder, branch, &commit));
        assert_eq!(on_title(Some("feat/cart")), picked);
        assert_eq!(on_title(None), None, "a detached HEAD");
    }

    #[test]
    fn a_drag_of_a_different_project_is_ignored() {
        let snap = snapshot();
        let ctx = theme::tests::context();
        let kind = DragKind::Branch("refs/heads/fix".to_owned());
        for (project, expected) in [("/wt/shop", Some(kind.clone())), ("/other", None)] {
            egui::DragAndDrop::set_payload(
                &ctx,
                Dragged {
                    kind: kind.clone(),
                    project: PathBuf::from(project),
                },
            );
            assert_eq!(current(&ctx, &snap), expected, "{project}");
        }
    }

    #[test]
    fn holder_also_knows_the_local_branch_of_a_remote_one() {
        let snap = snapshot();
        let folder = |full: &str| {
            return holder(&snap, full).map(|worktree| return worktree.path.clone());
        };
        let cart = Some(PathBuf::from("/wt/cart"));
        assert_eq!(folder("refs/heads/feat/cart"), cart);
        assert_eq!(folder("refs/remotes/origin/feat/cart"), cart);
        assert_eq!(folder("refs/heads/fix"), None);
        assert_eq!(folder("refs/remotes/origin/new"), None);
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
}
