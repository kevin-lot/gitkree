//! The drag and drop of a branch, of a commit, of `origin` or of a worktree: what moves, what a place of the sidebar does with it, and
//! the name that follows the pointer.

use std::path::{
    Path,
    PathBuf,
};
use std::sync::Arc;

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
use gitkree_core::names::BranchName;
use gitkree_exit::OrNone as _;

use crate::dialog::Topic;
use crate::project_order;
use crate::rebase_dialog::{
    commits_text,
    short_name,
};
use crate::sidebar::{
    ItemAction,
    ORIGIN,
    folder_name,
};
use crate::theme;

/// The space between the pointer and the name that follows it.
const GHOST_OFFSET: egui::Vec2 = egui::vec2(theme::LARGE, theme::MEDIUM);
/// The space around the name that follows the pointer.
const GHOST_PADDING: egui::Vec2 = egui::vec2(theme::SMALL, theme::TINY);
const PICK_COLOR: Color32 = theme::BLUE;
const REBASE_COLOR: Color32 = Color32::from_rgb(127, 119, 221);
const REMOTE_PREFIX: &str = "refs/remotes/";
const SWITCH_COLOR: Color32 = theme::GREEN;

/// What the user drags.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum DragKind {
    /// A local or a remote branch: its full name.
    Branch(String),
    /// Commits of the graph, the oldest first.
    Commits(Vec<Oid>),
    /// The title of `origin`.
    Origin,
    /// A linked worktree: its folder.
    Worktree(PathBuf),
}

/// A thing that the user drags, and its project: a drop is possible only in its project.
pub(crate) struct Dragged {
    /// The full names of the branches that have one of the commits: they do not get it again.
    pub holders: Vec<String>,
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

/// What a drop on the name of a branch does: a local branch is rebased onto it, and commits are applied on
/// a local branch that does not have them.
pub(crate) fn branch_offer(item: &Item, dragged: &Dragged) -> Option<Offer> {
    match &dragged.kind {
        DragKind::Branch(full) => {
            let branch = BranchName::new(full.strip_prefix(LOCAL_PREFIX).or_none()?)
                .ok()
                .or_none()?;
            let is_other = item.key.starts_with("refs/") && item.key != *full;
            return is_other.then(|| {
                return Offer {
                    action: ItemAction::Open(Topic::Rebase {
                        branch,
                        onto: item.key.clone(),
                    }),
                    color: REBASE_COLOR,
                    label: "rebase onto",
                };
            });
        }
        DragKind::Commits(commits) => {
            let branch = item.local_branch().or_none()?;
            return (!dragged.holders.contains(&item.key)).then(|| {
                return Offer {
                    action: ItemAction::Pick(commits.clone(), branch),
                    color: PICK_COLOR,
                    label: "cherry-pick",
                };
            });
        }
        DragKind::Origin | DragKind::Worktree(_) => return None,
    }
}

/// The short id of a commit, or the number of the commits.
pub(crate) fn commits_name(commits: &[Oid]) -> String {
    match commits {
        [one] => return git::short_id(*one),
        [] | [_, _, ..] => return commits_text(commits.len()),
    }
}

/// What is dragged now, when it is of this project.
pub(crate) fn current(ctx: &egui::Context, snap: &RepoSnapshot) -> Option<Arc<Dragged>> {
    return egui::DragAndDrop::payload::<Dragged>(ctx)
        .filter(|dragged| return dragged.project == snap.path);
}

/// Draws the name of the dragged thing next to the pointer.
pub(crate) fn ghost(ctx: &egui::Context) {
    let thing =
        egui::DragAndDrop::payload::<Dragged>(ctx).map(|dragged| return ghost_name(&dragged.kind));
    let project = egui::DragAndDrop::payload::<project_order::Dragged>(ctx)
        .map(|dragged| return dragged.name.clone());
    let pointer = ctx.pointer_interact_pos();
    match (thing.or(project), pointer) {
        (None, _) | (_, None) => {}
        (Some(name), Some(pos)) => ghost_at(ctx, name, pos),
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
pub(crate) fn start(response: &egui::Response, snap: &RepoSnapshot, kind: DragKind) {
    if response.drag_started() {
        response.dnd_set_drag_payload(Dragged {
            holders: holders(snap, &kind),
            kind,
            project: snap.path.clone(),
        });
    }
    if response.dragged() {
        response.ctx.set_cursor_icon(CursorIcon::Grabbing);
    }
}

/// What a drop on the name of a worktree does: it switches to a branch that no worktree has.
pub(crate) fn worktree_offer(snap: &RepoSnapshot, folder: &Path, kind: &DragKind) -> Option<Offer> {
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
        DragKind::Commits(_) | DragKind::Origin | DragKind::Worktree(_) => return None,
    }
}

fn ghost_at(ctx: &egui::Context, name: String, pos: egui::Pos2) {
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
        theme::RADIUS,
        visuals.window_fill,
        visuals.window_stroke,
        egui::StrokeKind::Inside,
    );
    painter.galley(text.min, galley, visuals.strong_text_color());
}

/// The name of the thing that follows the pointer.
fn ghost_name(kind: &DragKind) -> String {
    match kind {
        DragKind::Branch(full) => return short_name(full).to_owned(),
        DragKind::Commits(commits) => return commits_name(commits),
        DragKind::Origin => return ORIGIN.to_owned(),
        DragKind::Worktree(folder) => return folder_name(folder),
    }
}

/// The full names of the branches that have one of the commits.
fn holders(snap: &RepoSnapshot, kind: &DragKind) -> Vec<String> {
    match kind {
        DragKind::Branch(_) | DragKind::Origin | DragKind::Worktree(_) => return Vec::new(),
        DragKind::Commits(commits) => {
            return commits
                .iter()
                .flat_map(|oid| return snap.items_with(*oid))
                .map(|item| return item.key.clone())
                .collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use gitkree_core::changes::WorktreeStatus;
    use gitkree_core::git::ItemKind;
    use gitkree_core::graph::Layout;
    use gitkree_core::settings::Settings;

    use super::*;
    use crate::commit_menu::tests::branch_name;

    #[test]
    fn a_commit_goes_on_a_local_branch_that_does_not_have_it() {
        let snap = snapshot();
        let oid = Oid::from_bytes(&[2; 20]).unwrap();
        let mut dragged = Dragged {
            holders: Vec::new(),
            kind: DragKind::Commits(vec![oid]),
            project: snap.path.clone(),
        };
        let on = |item: &Item, thing: &Dragged| {
            return branch_offer(item, thing).map(|found| return found.action);
        };
        for (item, name) in snap.items.iter().zip(["feat/cart", "fix"]) {
            let picked = Some(ItemAction::Pick(vec![oid], branch_name(name)));
            assert_eq!(on(item, &dragged), picked);
        }
        let mut remote = snap.items[1].clone();
        remote.key = "refs/remotes/origin/fix".to_owned();
        assert_eq!(on(&remote, &dragged), None, "a remote branch");
        dragged.holders = vec!["refs/heads/fix".to_owned()];
        assert_eq!(on(&snap.items[1], &dragged), None, "it has the commit");
        let on_title = worktree_offer(&snap, Path::new("/wt/cart"), &dragged.kind);
        assert_eq!(on_title, None, "the name of a worktree");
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
                    holders: Vec::new(),
                    kind: kind.clone(),
                    project: PathBuf::from(project),
                },
            );
            let found = current(&ctx, &snap).map(|dragged| return dragged.kind.clone());
            assert_eq!(found, expected, "{project}");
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
            colors: Vec::new(),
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
}
