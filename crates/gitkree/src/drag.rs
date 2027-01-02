//! The drag and drop of a branch, of a commit, of `origin`, of a stash or of a worktree: what moves, what a place of
//! the sidebar does with it, and the name that follows the pointer. The sidebar scrolls during each drag.

use std::sync::Arc;

use eframe::egui;
use eframe::egui::Color32;
use eframe::egui::text::LayoutJob;
use eframe::egui::text::TextFormat;
use git2::Oid;
use gitkree_core::git;
use gitkree_core::git::Item;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::git::WorktreeInfo;
use gitkree_core::names::BranchName;
use gitkree_core::names::RefName;
use gitkree_core::stash::Order;
use gitkree_core::stash::Stash;
use gitkree_exit::OrNone as _;

use crate::action::ProjectAction;
use crate::dialog::Topic;
use crate::project_order;
use crate::rebase_dialog::commits_text;
use crate::sidebar::BRANCHES_TITLE;
use crate::sidebar::folder_name;
use crate::theme;
use crate::zone::Touched;
use gitkree_core::paths::ProjectPath;
use gitkree_core::paths::WorktreePath;

const APPLY_COLOR: Color32 = theme::BLUE;
/// The most characters of the message of a stash that follows the pointer.
const GHOST_MAX: usize = 48;
/// The space between the pointer and the name that follows it.
const GHOST_OFFSET: egui::Vec2 = egui::vec2(theme::LARGE, theme::MEDIUM);
/// The space around the name that follows the pointer.
const GHOST_PADDING: egui::Vec2 = egui::vec2(theme::SMALL, theme::TINY);
const PICK_COLOR: Color32 = theme::BLUE;
const REBASE_COLOR: Color32 = Color32::from_rgb(127, 119, 221);
/// The most points that the list scrolls in a frame, when the pointer is near its top or its bottom.
const SCROLL_STEP: f32 = 8.0;
const SWITCH_COLOR: Color32 = theme::GREEN;

/// What the user drags.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum DragKind {
    /// A local or a remote branch.
    Branch(RefName),
    /// Commits of the graph, the oldest first.
    Commits(Vec<Oid>),
    /// The title of `origin`.
    Origin,
    Stash(Stash),
    /// A linked worktree: its folder.
    Worktree(WorktreePath),
}

/// Why a place does not accept the dragged thing.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum DropRefusal {
    /// The branch, and the worktree that has it.
    #[error("{} is in {}", local_name(.0), folder_name(.1))]
    InWorktree(RefName, WorktreePath),
    /// The name of a remote that the project does not have.
    #[error("The project has no remote {0}")]
    NoRemote(String),
}

/// A thing that the user drags, and its project: a drop is possible only in its project.
pub(crate) struct Dragged {
    /// The full names of the branches that have one of the commits: they do not get it again.
    pub holders: Vec<RefName>,
    pub kind: DragKind,
    pub project: ProjectPath,
}

/// What a drop does in a place: a row of the sidebar, or a button of the drag.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Offer {
    /// What the drop asks for, or why the place refuses it.
    pub action: Result<ProjectAction, DropRefusal>,
    pub color: Color32,
    pub label: &'static str,
}

impl Offer {
    /// Gives the action when the user drops the thing on the place. With the pointer on a place that refuses it, the
    /// name that follows the pointer tells why.
    pub(crate) fn accept(
        self,
        response: &egui::Response,
    ) -> Option<ProjectAction> {
        match self.action {
            Err(reason) => {
                if response.contains_pointer() {
                    explain(&response.ctx, reason);
                }
                return None;
            }
            Ok(action) => {
                response.dnd_release_payload::<Dragged>().or_none()?;
                return Some(action);
            }
        }
    }

    /// A drop that opens a dialog.
    pub(crate) const fn open(
        label: &'static str,
        color: Color32,
        topic: Topic,
    ) -> Self {
        return Self {
            action: Ok(ProjectAction::Open(topic)),
            color,
            label,
        };
    }
}

/// What a drop on the name of a branch does: a local branch is rebased onto it, and commits are applied on
/// a local branch that does not have them.
pub(crate) fn branch_offer(
    item: &Item,
    dragged: &Dragged,
) -> Option<Offer> {
    match &dragged.kind {
        DragKind::Branch(full) => {
            let branch = full.local_branch().or_none()?;
            let onto = item
                .full_name()
                .filter(|other| return *other != full)
                .cloned()
                .or_none()?;
            let topic = Topic::Rebase { branch, onto };
            return Some(Offer::open(
                "rebase onto",
                REBASE_COLOR,
                topic,
            ));
        }
        DragKind::Commits(commits) => {
            let branch = item.local_branch().or_none()?;
            return (!dragged.holders.contains(&branch.full())).then(|| {
                return Offer {
                    action: Ok(ProjectAction::Pick(
                        commits.clone(),
                        branch,
                    )),
                    color: PICK_COLOR,
                    label: "cherry-pick",
                };
            });
        }
        DragKind::Origin | DragKind::Stash(_) | DragKind::Worktree(_) => return None,
    }
}

/// The short id of a commit, or the number of the commits.
pub(crate) fn commits_name(commits: &[Oid]) -> String {
    match commits {
        [one] => return git::short_id(*one).to_string(),
        [] | [_, _, ..] => return commits_text(commits.len()),
    }
}

/// What is dragged now, when it is of this project.
pub(crate) fn current(
    ctx: &egui::Context,
    snap: &RepoSnapshot,
) -> Option<Arc<Dragged>> {
    return egui::DragAndDrop::payload::<Dragged>(ctx).filter(|dragged| return dragged.project == snap.path);
}

/// The start of a text that is longer than `most` characters.
pub(crate) fn cut(
    text: &str,
    most: usize,
) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let start: String = text.chars().take(most).collect();
    return format!("{}…", start.trim_end());
}

/// Draws the name of the dragged thing next to the pointer, and the text of [`explain`] under it.
pub(crate) fn ghost(ctx: &egui::Context) {
    let thing = egui::DragAndDrop::payload::<Dragged>(ctx).map(|dragged| return ghost_name(&dragged.kind));
    let project = egui::DragAndDrop::payload::<project_order::Dragged>(ctx).map(|dragged| return dragged.name.clone());
    let pointer = ctx.pointer_interact_pos();
    let reason = ctx
        .data_mut(|data| return data.remove_temp::<Option<DropRefusal>>(reason_id()))
        .flatten()
        .map(|refusal| return refusal.to_string());
    match (thing.or(project), pointer) {
        (None, _) | (_, None) => {}
        (Some(name), Some(pos)) => ghost_at(ctx, &name, reason.as_deref(), pos),
    }
}

/// The worktree that has the branch, or the local branch of a remote branch: git keeps a branch in one
/// worktree only.
pub(crate) fn holder<'snap>(
    snap: &'snap RepoSnapshot,
    full: &RefName,
) -> Option<&'snap WorktreeInfo> {
    let local = BranchName::new(local_name(full)).ok();
    let position = snap
        .items
        .iter()
        .find(|item| return local.is_some() && item.local_branch() == local)
        .and_then(|item| return item.worktree)
        .or_none()?;
    return snap.worktrees.get(position.get());
}

/// The short name of a local branch, or of the local branch that a remote branch gives.
pub(crate) fn local_name(full: &RefName) -> &str {
    return full
        .remote_branch()
        .and_then(|remote| return remote.split_once('/'))
        .map_or_else(
            || return full.short(),
            |(_, branch)| return branch,
        );
}

/// During a drag, scrolls the list of the sidebar when the pointer is near its top or its bottom. `side` is the place of
/// the sidebar: a drag elsewhere does not scroll it. Each drag does it, a project too.
pub(crate) fn scroll(
    list: &egui::Ui,
    side: egui::Rect,
) {
    if !egui::DragAndDrop::has_any_payload(list.ctx()) {
        return;
    }
    let y = match list
        .ctx()
        .pointer_interact_pos()
        .filter(|pos| return side.contains(*pos))
    {
        None => return,
        Some(pos) => pos.y,
    };
    let shown = list.clip_rect();
    let above = (shown.top() + theme::ROW_H - y).clamp(0.0, SCROLL_STEP);
    let below = (y - shown.bottom() + theme::ROW_H).clamp(0.0, SCROLL_STEP);
    if above > 0.0 || below > 0.0 {
        list.scroll_with_delta(egui::vec2(0.0, above - below));
        list.ctx().request_repaint();
    }
}

/// Starts the drag of a thing of a project.
pub(crate) fn start<A>(
    touched: &Touched<A>,
    snap: &RepoSnapshot,
    kind: DragKind,
) {
    touched.carry(|| {
        return Dragged {
            holders: holders(snap, &kind),
            kind,
            project: snap.path.clone(),
        };
    });
}

/// What a drop on the name of a worktree does: it switches to a branch that no worktree has, or gets the changes of a
/// stash.
pub(crate) fn worktree_offer(
    snap: &RepoSnapshot,
    folder: &WorktreePath,
    kind: &DragKind,
) -> Option<Offer> {
    match kind {
        DragKind::Branch(full) => {
            return holder(snap, full).is_none().then(|| {
                return Offer {
                    action: Ok(ProjectAction::SwitchIn(
                        folder.clone(),
                        full.clone(),
                    )),
                    color: SWITCH_COLOR,
                    label: "switch",
                };
            });
        }
        DragKind::Commits(_) | DragKind::Origin | DragKind::Worktree(_) => return None,
        DragKind::Stash(stash) => {
            return Some(Offer {
                action: Ok(ProjectAction::Stash(Order::Apply(
                    folder.clone(),
                    stash.clone(),
                ))),
                color: APPLY_COLOR,
                label: "apply",
            });
        }
    }
}

/// Tells why a place under the pointer does not accept the dragged thing. [`ghost`] shows it in the same frame.
fn explain(
    ctx: &egui::Context,
    reason: DropRefusal,
) {
    ctx.data_mut(|data| return data.insert_temp(reason_id(), Some(reason)));
}

fn ghost_at(
    ctx: &egui::Context,
    name: &str,
    reason: Option<&str>,
    pos: egui::Pos2,
) {
    let layer = egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique("drag_ghost"),
    );
    let painter = ctx.layer_painter(layer);
    let visuals = ctx.global_style().visuals.clone();
    let font = egui::FontId::proportional(13.0);
    let mut job = LayoutJob::simple_singleline(
        name.to_owned(),
        font.clone(),
        visuals.strong_text_color(),
    );
    match reason {
        None => {}
        Some(text) => {
            let format = TextFormat::simple(font, visuals.weak_text_color());
            job.break_on_newline = true;
            job.append(&format!("\n{text}"), 0.0, format);
        }
    }
    let galley = painter.layout_job(job);
    let mut text = egui::Rect::from_min_size(pos, galley.size()).translate(GHOST_OFFSET);
    // At the bottom of the window, the reason must stay visible
    let below = (text.bottom() + GHOST_PADDING.y - ctx.content_rect().bottom()).max(0.0);
    text = text.translate(egui::vec2(0.0, -below));
    painter.rect(
        text.expand2(GHOST_PADDING),
        theme::RADIUS,
        visuals.window_fill,
        visuals.window_stroke,
        egui::StrokeKind::Inside,
    );
    painter.galley(
        text.min,
        galley,
        visuals.strong_text_color(),
    );
}

/// The name of the thing that follows the pointer.
fn ghost_name(kind: &DragKind) -> String {
    match kind {
        DragKind::Branch(full) => return full.short().to_owned(),
        DragKind::Commits(commits) => return commits_name(commits),
        DragKind::Origin => return BRANCHES_TITLE.to_owned(),
        DragKind::Stash(stash) => return cut(&stash.name, GHOST_MAX),
        DragKind::Worktree(folder) => return folder_name(folder),
    }
}

/// The full names of the branches that have one of the commits.
fn holders(
    snap: &RepoSnapshot,
    kind: &DragKind,
) -> Vec<RefName> {
    match kind {
        DragKind::Branch(_) | DragKind::Origin | DragKind::Stash(_) | DragKind::Worktree(_) => {
            return Vec::new();
        }
        DragKind::Commits(commits) => {
            return commits
                .iter()
                .flat_map(|oid| return snap.items_with(*oid))
                .filter_map(Item::full_name)
                .cloned()
                .collect();
        }
    }
}

/// Where [`explain`] keeps its reason for [`ghost`].
fn reason_id() -> egui::Id {
    return egui::Id::unique("drag_reason");
}

#[cfg(test)]
mod tests {
    use gitkree_core::names::WorktreeName;
    use gitkree_core::paths::GitFolder;
    use gitkree_core::positions::WorktreeIndex;
    use std::any::Any;
    use std::collections::HashMap;

    use gitkree_core::changes::WorktreeStatus;
    use gitkree_core::git::ItemKind;
    use gitkree_core::graph::Layout;
    use gitkree_core::settings::Settings;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::item_key;
    use crate::commit_menu::tests::ref_name;
    use crate::commit_menu::tests::stash;
    use crate::screen::paint;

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
            let picked = Some(Ok(ProjectAction::Pick(
                vec![oid],
                branch_name(name),
            )));
            assert_eq!(on(item, &dragged), picked);
        }
        let mut remote = snap.items[1].clone();
        remote.key = item_key("refs/remotes/origin/fix");
        assert_eq!(
            on(&remote, &dragged),
            None,
            "a remote branch"
        );
        dragged.holders = vec![ref_name("refs/heads/fix")];
        assert_eq!(
            on(&snap.items[1], &dragged),
            None,
            "it has the commit"
        );
        let on_title = worktree_offer(
            &snap,
            &WorktreePath::new("/wt/cart"),
            &dragged.kind,
        );
        assert_eq!(on_title, None, "the name of a worktree");
    }

    #[test]
    fn a_drag_near_the_bottom_scrolls_the_sidebar() {
        let branch = || {
            return Dragged {
                holders: Vec::new(),
                kind: DragKind::Branch(ref_name("refs/heads/fix")),
                project: ProjectPath::new("/wt/shop"),
            };
        };
        let project = || {
            return project_order::Dragged {
                name: "shop".to_owned(),
                project: ProjectPath::new("/wt/shop"),
            };
        };
        assert!(scrolled(branch) > 100.0, "a branch");
        assert!(scrolled(project) > 100.0, "a project");
        assert!(
            scrolled(|| return "a folder") > 100.0,
            "a folder"
        );
    }

    #[test]
    fn a_drag_of_a_different_project_is_ignored() {
        let snap = snapshot();
        let ctx = theme::tests::context();
        let kind = DragKind::Branch(ref_name("refs/heads/fix"));
        for (project, expected) in [
            ("/wt/shop", Some(kind.clone())),
            ("/other", None),
        ] {
            egui::DragAndDrop::set_payload(
                &ctx,
                Dragged {
                    holders: Vec::new(),
                    kind: kind.clone(),
                    project: ProjectPath::new(project),
                },
            );
            let found = current(&ctx, &snap).map(|dragged| return dragged.kind.clone());
            assert_eq!(found, expected, "{project}");
        }
    }

    #[test]
    fn a_drag_out_of_the_sidebar_does_not_scroll_it() {
        let mut window = paint(
            egui::vec2(400.0, 300.0),
            0.0,
            |ui, offset| {
                egui::DragAndDrop::set_payload(ui.ctx(), ());
                let side = ui.max_rect().with_max_x(200.0);
                *offset = long_list(ui, side);
            },
        );
        window.hover_at(egui::pos2(300.0, 290.0));
        window.run_steps(40);
        assert!(window.state().data.abs() < f32::EPSILON);
    }

    #[test]
    fn a_stash_goes_into_a_worktree_and_not_on_a_branch() {
        let snap = snapshot();
        let dragged = Dragged {
            holders: Vec::new(),
            kind: DragKind::Stash(stash("form")),
            project: snap.path.clone(),
        };
        assert_eq!(
            branch_offer(&snap.items[0], &dragged),
            None
        );
        let folder = WorktreePath::new("/wt/cart");
        let on_title = worktree_offer(&snap, &folder, &dragged.kind).unwrap();
        let applied = ProjectAction::Stash(Order::Apply(folder, stash("form")));
        assert_eq!(on_title.action, Ok(applied));
        assert_eq!(ghost_name(&dragged.kind), "form");
        let long = DragKind::Stash(stash(&"é".repeat(60)));
        assert_eq!(
            ghost_name(&long),
            format!("{}…", "é".repeat(48))
        );
    }

    #[test]
    fn holder_also_knows_the_local_branch_of_a_remote_one() {
        let snap = snapshot();
        let folder = |full: &str| {
            return holder(&snap, &ref_name(full)).map(|worktree| return worktree.path.clone());
        };
        let cart = Some(WorktreePath::new("/wt/cart"));
        assert_eq!(folder("refs/heads/feat/cart"), cart);
        assert_eq!(
            folder("refs/remotes/origin/feat/cart"),
            cart
        );
        assert_eq!(folder("refs/heads/fix"), None);
        assert_eq!(folder("refs/remotes/origin/new"), None);
    }

    /// A list of 40 rows in a scroll area, which scrolls during a drag. Gives its scroll.
    fn long_list(
        ui: &mut egui::Ui,
        side: egui::Rect,
    ) -> f32 {
        let area = egui::ScrollArea::vertical().show(ui, |list| {
            for _ in 0..40_u8 {
                list.allocate_space(egui::vec2(100.0, theme::ROW_H));
            }
            scroll(list, side);
        });
        return area.state.clamped_offset().y;
    }

    /// The scroll of a long list after a drag of this thing near its bottom.
    fn scrolled<P>(payload: impl Fn() -> P + 'static) -> f32
    where
        P: Any + Send + Sync,
    {
        let mut window = paint(
            egui::vec2(200.0, 300.0),
            0.0,
            move |ui, offset| {
                egui::DragAndDrop::set_payload(ui.ctx(), payload());
                let side = ui.max_rect();
                *offset = long_list(ui, side);
            },
        );
        window.hover_at(egui::pos2(20.0, 290.0));
        // The scroll asks for frames until the end of the list
        window.run_steps(40);
        return window.state().data;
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
            ],
            name: String::new(),
            path: ProjectPath::new("/wt/shop"),
            settings: Settings::default(),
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
    fn without_a_drag_the_pointer_does_not_scroll_the_sidebar() {
        let mut window = paint(
            egui::vec2(200.0, 300.0),
            0.0,
            |ui, offset| {
                let side = ui.max_rect();
                *offset = long_list(ui, side);
            },
        );
        window.hover_at(egui::pos2(20.0, 290.0));
        window.run_steps(40);
        assert!(window.state().data.abs() < f32::EPSILON);
    }
}
