//! The items of the open project in the sidebar: the worktrees with their branch, the stashes, then the
//! other branches. The background of its title divides a section from the one before.

use gitkree_core::positions::WorktreeIndex;

use eframe::egui;
use eframe::egui::Color32;
use eframe::egui::RichText;
use eframe::egui::layers::ShapeIdx;
use git2::Oid;
use gitkree_core::git;
use gitkree_core::git::Divergence;
use gitkree_core::git::Item;
use gitkree_core::git::ItemKind;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::git::WorktreeInfo;
use gitkree_core::names::BranchName;
use gitkree_core::names::ORIGIN;
use gitkree_core::names::RemoteName;
use gitkree_core::pull_request::PageUrl;
use gitkree_core::pull_request::PullRequests;
use gitkree_core::resolve::Progress;
use gitkree_core::stash::Stash;
use gitkree_exit::OrNone as _;
use jiff::Timestamp;

use crate::action::ProjectAction;
use crate::action::PullOrder;
use crate::dialog::Topic;
use crate::drag;
use crate::drag::DragKind;
use crate::drag::Offer;
use crate::graph_view::branch_color;
use crate::icons;
use crate::rebase_dialog::commits_text;
use crate::theme;
use crate::time_marks;
use crate::zone::Touched;
use crate::zone::Zone;
use gitkree_core::paths::ProjectPath;
use gitkree_core::paths::RepoFilePath;
use gitkree_core::paths::WorktreePath;

/// The title of the branches that no worktree has, also the ones of the remotes.
pub(crate) const BRANCHES_TITLE: &str = "branches";
/// The size of the dot of a branch.
pub(crate) const DOT_R: f32 = 4.0;
/// The space before a title: its name starts over the dots, under the name of the project. The grip shows there.
pub(crate) const TITLE_LEFT: f32 = theme::MEDIUM + theme::TINY;

/// The color of the word of a badge under the pointer, such as "pull".
const ACTION_COLOR: Color32 = theme::BLUE;
/// The size of the text of a badge, and of a title.
const BADGE_FONT: f32 = 12.0;
/// The space between two badges, and between the name and the first one.
const BADGE_GAP: f32 = theme::SMALL;
/// The word on the right of the thing that the user drags.
const DRAGGED: &str = "dragged";
/// The space on the right of a row.
const END_GAP: f32 = theme::SMALL + theme::TINY;
/// The color of the word of a force push: it replaces commits.
const FORCE_COLOR: Color32 = theme::AMBER;
/// The size of the icon of a warning. It has the same center as the dots.
const ICON_FONT: f32 = 14.0;
/// The height of a row of an item.
const ITEM_ROW_H: f32 = theme::ROW_H;
/// The title of the main worktree: the name of its folder is often the one of the project, which is just above.
const MAIN_TITLE: &str = "main worktree";
/// The width of a dot, and of the space after it.
const MARK_W: f32 = theme::MEDIUM;
/// The message of a worktree without a folder.
const MISSING: &str = "folder is missing";
/// The size of the text of a name.
const NAME_FONT: f32 = 13.0;
/// The space before the icon or the dot of a row: the grip shows there.
const NAME_LEFT: f32 = theme::MEDIUM;
/// The title of the stashes.
const STASHES_TITLE: &str = "stashes";
/// The most characters of the branch of a stash: its message needs the space.
const STASH_BRANCH_MAX: usize = 20;
/// How strong the background of a drop target is under the pointer.
const TARGET_STRENGTH: f32 = 0.3;
/// The space on the right of a title.
const TITLE_GAP: f32 = theme::MEDIUM;

/// The parts of a name such as `origin/feat/x`.
pub(crate) struct RemoteParts<'name> {
    /// The name of the branch on the remote.
    pub branch: &'name str,
    pub remote: &'name str,
}

/// What is on the left of the name of a row.
enum Mark {
    /// A branch of a section of branches: its icon has the color of the branch in the graph.
    Branch(&'static str, Color32),
    /// The branch of a worktree, with its color in the graph.
    Dot(Color32),
    Empty,
    /// It has the color of the name.
    Icon(&'static str),
}

/// What a row does during a drag.
enum RowDrag {
    /// No drag, or nothing to do with it.
    Idle,
    /// The user drags this row.
    Moved,
    /// A drop is possible: its name and its color.
    Target(&'static str, Color32),
}

/// A text on the right of a row.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Badge {
    /// None when a click on it is a click on the row.
    button: Option<BadgeButton>,
    /// It has the color of a warning.
    is_warning: bool,
    text: String,
}

impl Badge {
    const fn color(
        &self,
        visuals: &egui::Visuals,
        normal: Color32,
    ) -> Color32 {
        if self.is_warning {
            return visuals.warn_fg_color;
        }
        return normal;
    }

    /// Under the pointer, the word of the button comes first.
    fn look(
        &self,
        visuals: &egui::Visuals,
        is_hovered: bool,
        color: Color32,
    ) -> BadgeLook {
        return self.button.as_ref().filter(|_| return is_hovered).map_or_else(
            || {
                return BadgeLook {
                    color: self.color(visuals, color),
                    text: self.text.clone(),
                };
            },
            |button| {
                let text = format!("{} {}", button.word, self.text);
                return BadgeLook {
                    color: theme::ink(visuals, button.color),
                    text: text.trim_start().to_owned(),
                };
            },
        );
    }

    /// A badge without a button.
    const fn text(text: String) -> Self {
        return Self {
            button: None,
            is_warning: false,
            text,
        };
    }

    const fn warning(text: String) -> Self {
        return Self {
            button: None,
            is_warning: true,
            text,
        };
    }
}

/// What a click on a badge does.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BadgeButton {
    action: ProjectAction,
    color: Color32,
    /// The tooltip.
    hint: String,
    /// It shows under the pointer, before the text of the badge. Empty when the text is enough.
    word: &'static str,
}

struct BadgeLook {
    color: Color32,
    text: String,
}

/// The items of a project, in the order of the screen.
struct Parts<'snap> {
    /// The local branches that no worktree has, and the ones of the remotes.
    branches: Vec<&'snap Item>,
    /// The worktrees, the main one first.
    slots: Vec<Slot<'snap>>,
}

/// The branch or the worktree under the pointer, in a frame of the sidebar: the graph lights its history.
#[derive(Clone)]
struct Pointed {
    /// The frame: the sidebar comes before the graph, and an older frame does not count.
    pass: u64,
    project: ProjectPath,
    /// Its last commit.
    tip: Oid,
}

/// The badges that a row shows, and the color of their texts.
struct RowBadges {
    badges: Vec<Badge>,
    color: Color32,
}

/// How a row looks.
struct RowLook {
    /// On the right, such as "↑ 2" and "↓ 5".
    badges: Vec<Badge>,
    /// A worktree without a branch: its icon and its name have the warning color.
    is_warning: bool,
    /// The pull request. It shows on the left of the badges, only under the pointer.
    link: Option<Badge>,
    mark: Mark,
    name: String,
}

/// A worktree, and the item of its HEAD: its branch, or the worktree without a branch.
struct Slot<'snap> {
    /// None when the HEAD has no commit.
    item: Option<&'snap Item>,
    position: WorktreeIndex,
    worktree: &'snap WorktreeInfo,
}

/// The place of the title of a section, from one side of the sidebar to the other.
struct Title {
    /// Under the name: the background of a drop.
    back: ShapeIdx,
    rect: egui::Rect,
}

/// The badge of the title of a slot.
struct TitleButton {
    /// What a click on it asks for.
    action: Option<ProjectAction>,
    /// The width that the title leaves for it.
    width: f32,
}

/// The width that shows each row of a project without a cut.
pub(crate) fn content_width(
    ui: &egui::Ui,
    snap: &RepoSnapshot,
) -> f32 {
    let parts = parts(snap);
    let slots = parts.slots.iter().map(|slot| return slot_width(ui, snap, slot));
    let branches = parts.branches.iter().map(|item| {
        return row_width(ui, &free_look(ui.visuals(), snap, item));
    });
    let widest = slots.chain(branches).fold(0.0, f32::max);
    return widest + rows_frame().total_margin().sum().x;
}

/// The color of the dot of a branch, from its last commit. The main branch is gray, as in the graph.
pub(crate) fn dot_color(
    visuals: &egui::Visuals,
    snap: &RepoSnapshot,
    tip: Oid,
) -> Color32 {
    return tip_color(visuals, snap, tip).unwrap_or_else(|| return visuals.weak_text_color());
}

/// Shows on the right of a title that the user drags it. Gives the width that the name leaves for it.
pub(crate) fn dragged_word(
    ui: &egui::Ui,
    title: egui::Rect,
) -> f32 {
    let shown = ui.painter().text(
        egui::pos2(
            title.right() - TITLE_GAP,
            title.center().y,
        ),
        egui::Align2::RIGHT_CENTER,
        DRAGGED,
        egui::FontId::proportional(BADGE_FONT),
        ui.visuals().weak_text_color(),
    );
    return title.right() - shown.left() + BADGE_GAP;
}

/// The name of the folder of a path, or the full path when it has none.
pub(crate) fn folder_name(folder: &WorktreePath) -> String {
    return folder.as_path().file_name().map_or_else(
        || return folder.to_string(),
        |name| return name.to_string_lossy().into_owned(),
    );
}

/// The middle of the letters of a text that is centered on `middle`. It is not `middle`: a line of text also has a
/// place for the accents and for the tails.
pub(crate) fn letters_middle(
    ui: &egui::Ui,
    font: egui::FontId,
    middle: f32,
) -> f32 {
    // Its letter goes from the line of the text to the top
    let galley = ui.painter().layout_no_wrap(
        "h".to_owned(),
        font,
        Color32::PLACEHOLDER,
    );
    // As egui, which paints a text on full pixels
    let top = ((middle - galley.size().y / 2.0) * ui.pixels_per_point()).round() / ui.pixels_per_point();
    return top + galley.mesh_bounds.center().y;
}

/// The last commit of the branch or of the worktree of the project that is under the pointer in the sidebar, in this
/// frame.
pub(crate) fn pointed_tip(
    ctx: &egui::Context,
    project: &ProjectPath,
) -> Option<Oid> {
    let pointed = ctx
        .data(|data| return data.get_temp::<Pointed>(pointed_id()))
        .or_none()?;
    let is_now = pointed.pass == ctx.cumulative_pass_nr();
    return (is_now && pointed.project == *project).then_some(pointed.tip);
}

/// Shows the worktrees, the stashes and the other branches of a project.
/// A double-click asks for a switch, except on the branch of the main worktree.
pub(crate) fn project_items(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    pulls: Option<&PullRequests>,
) -> Option<ProjectAction> {
    let parts = parts(snap);
    // The background of the titles divides the sections
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut action = None;
    for slot in &parts.slots {
        action = slot_content(ui, snap, pulls, slot).or(action);
    }
    if !snap.stashes.is_empty() {
        action = stashes_content(ui, snap).or(action);
    }
    if !parts.branches.is_empty() || has_origin(snap) {
        action = branches_content(ui, snap, pulls, &parts.branches).or(action);
    }
    return action;
}

/// Divides a name such as `origin/feat/x`. The name of a remote can have a `/`: the longest one wins. The branch of a
/// deleted remote has the text before its first `/`.
pub(crate) fn remote_parts<'snap>(
    snap: &'snap RepoSnapshot,
    full: &'snap str,
) -> RemoteParts<'snap> {
    return snap
        .settings
        .remotes
        .iter()
        .filter_map(|remote| {
            let rest = full.strip_prefix(remote.as_str()).or_none()?;
            return Some(RemoteParts {
                branch: rest.strip_prefix('/').or_none()?,
                remote: remote.as_str(),
            });
        })
        .max_by_key(|parts| return parts.remote.len())
        .unwrap_or_else(|| {
            let (remote, branch) = full.split_once('/').unwrap_or(("", full));
            return RemoteParts { branch, remote };
        });
}

/// Shows a part of the open project that has no title, with a line above it.
pub(crate) fn section<R>(
    ui: &mut egui::Ui,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let line = ui.max_rect().x_range();
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let frame = egui::Frame::new().inner_margin(theme::SECTION_MARGIN);
    let shown = frame.show(ui, |part| {
        // The height of the rows makes the space between them
        part.spacing_mut().item_spacing.y = 0.0;
        return content(part);
    });
    ui.painter().hline(line, shown.response.rect.top(), stroke);
    return shown.inner;
}

/// The color of the branch of a last commit. The main branch has none.
pub(crate) fn tip_color(
    visuals: &egui::Visuals,
    snap: &RepoSnapshot,
    tip: Oid,
) -> Option<Color32> {
    let commit = snap.commit(tip).or_none()?;
    return snap.color(commit).map(|slot| return branch_color(visuals, slot));
}

/// The button over a badge that has one. `right` is the end of the text of the badge.
fn badge_button(
    ui: &egui::Ui,
    row: &egui::Response,
    badge: &Badge,
    right: f32,
) -> Option<Touched<ProjectAction>> {
    let asked = badge.button.as_ref().or_none()?;
    let half = BADGE_GAP / 2.0;
    let left = right - text_width(ui, &badge.text, BADGE_FONT) - half;
    let rect = row.rect.with_min_x(left).with_max_x(row.rect.right().min(right + half));
    // The icon and not the word: the button stays the same after its click
    let id = row.id.with(badge.text.chars().next());
    let button = Zone::click(asked.action.clone()).interact(ui, rect, id);
    return Some(button.hint(&asked.hint));
}

/// The texts on the right of the branch of a worktree: its changes, then its distance to its upstream.
fn branch_badges(
    snap: &RepoSnapshot,
    slot: &Slot<'_>,
) -> Vec<Badge> {
    // The branch of a rebase does not move before the end: its distance is old
    match slot.worktree.progress.as_ref().and_then(Progress::place) {
        None => {}
        Some([number, total]) => {
            let text = format!("{} {number} / {total}", icons::CONFLICT);
            return vec![Badge::warning(text)];
        }
    }
    let distance = slot.item.map_or_default(|item| return divergence_badges(snap, item));
    return changes_badge(slot.worktree).into_iter().chain(distance).collect();
}

/// The branch of `origin` that a row shows, or the one that its local branch follows. None for a branch that is not
/// pushed.
fn branch_on_origin(
    snap: &RepoSnapshot,
    item: &Item,
) -> Option<BranchName> {
    let full = match (item.kind, item.local_branch()) {
        (ItemKind::RemoteBranch, _) => &item.name,
        (_, None) => return None,
        (_, Some(local)) => {
            // An upstream that the server does not have any more gives no distance
            item.divergence.or_none()?;
            snap.settings.upstreams.get(&local).or_none()?.as_str()
        }
    };
    let parts = remote_parts(snap, full);
    if parts.remote != ORIGIN {
        return None;
    }
    return BranchName::new(parts.branch).ok();
}

/// Draws the row of a branch, or of a detached HEAD, and gives what the user asks for with it. The user can
/// drag a branch, and drop a thing on it.
fn branch_row(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    item: &Item,
    look: &RowLook,
    hint: &str,
) -> Option<ProjectAction> {
    let dragged = drag::current(ui.ctx(), snap);
    let offer = dragged
        .as_ref()
        .and_then(|thing| return drag::branch_offer(item, thing));
    let kind = dragged.as_ref().map(|thing| return &thing.kind);
    let state = row_drag(item, kind, offer.as_ref());
    let zone = Zone {
        click: Some(ProjectAction::Show(item.tip)),
        // A detached HEAD has no branch to drag
        is_movable: item.full_name().is_some(),
    };
    let touched = item_row(ui, look, &state, zone).hint(hint);
    if touched.is_pointed {
        point_at(ui.ctx(), snap, item);
    }
    match item.full_name() {
        None => {}
        Some(full) => drag::start(
            &touched,
            snap,
            DragKind::Branch(full.clone()),
        ),
    }
    return offer
        .and_then(|found| return found.accept(&touched.response))
        .or_else(|| return switch(&touched.response, item))
        .or(touched.action);
}

/// The section of the branches that no worktree has. The user can drag its title, to change the URL of `origin`.
fn branches_content(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    pulls: Option<&PullRequests>,
    branches: &[&Item],
) -> Option<ProjectAction> {
    let title = title_place(ui);
    let name = section_title(ui, &title, BRANCHES_TITLE);
    if has_origin(snap) {
        let hint = "Drag it to change the URL of origin".to_owned();
        title_drag(
            ui,
            snap,
            DragKind::Origin,
            hint,
            &title,
            name.rect,
        );
    }
    return rows(ui, |list| {
        let mut action = None;
        for item in branches {
            action = free_row(list, snap, pulls, item).or_else(|| return action.take());
        }
        return action;
    });
}

/// The badge of the files of a worktree that are not committed. No file gives no badge.
fn changes_badge(worktree: &WorktreeInfo) -> Option<Badge> {
    let conflicts = worktree.changes.conflicts().len();
    if conflicts > 0 {
        return Some(Badge::warning(format!(
            "{} {conflicts}",
            icons::CONFLICT
        )));
    }
    let count = changes_count(worktree);
    return (count > 0).then(|| return Badge::text(format!("{} {count}", icons::CHANGES)));
}

/// The number of files of a worktree that are not committed. A file that is staged and changed again
/// counts one time.
fn changes_count(worktree: &WorktreeInfo) -> usize {
    let changes = &worktree.changes;
    let mut paths: Vec<&RepoFilePath> = changes
        .staged
        .iter()
        .chain(&changes.unstaged)
        .map(|file| return &file.path)
        .collect();
    paths.sort_unstable();
    paths.dedup();
    return paths.len();
}

/// The tooltip of the changes of a worktree. No change gives no text.
fn changes_hint(worktree: &WorktreeInfo) -> Option<String> {
    match changes_count(worktree) {
        0 => return None,
        1 => return Some("1 file is not committed".to_owned()),
        count => {
            return Some(format!(
                "{count} files are not committed"
            ));
        }
    }
}

fn conflicts_hint(worktree: &WorktreeInfo) -> Option<String> {
    match worktree.changes.conflicts().len() {
        0 => return None,
        1 => return Some("1 file is in conflict".to_owned()),
        count => return Some(format!("{count} files are in conflict")),
    }
}

/// The badges of the distance of a branch, such as "↑ 2" and "↓ 5". A count of zero gives no badge.
fn divergence_badges(
    snap: &RepoSnapshot,
    item: &Item,
) -> Vec<Badge> {
    let distance = item.divergence.unwrap_or_default();
    let push = push_button(snap, item);
    let pull = pull_order(snap, item).map(|order| {
        return BadgeButton {
            color: ACTION_COLOR,
            hint: pull_hint(&order),
            word: "pull",
            action: ProjectAction::Pull(order),
        };
    });
    return [
        (icons::AHEAD, distance.ahead, push),
        (icons::BEHIND, distance.behind, pull),
    ]
    .into_iter()
    .filter(|(_, count, _)| return *count > 0)
    .map(|(icon, count, button)| {
        return Badge {
            button,
            is_warning: false,
            text: format!("{icon} {count}"),
        };
    })
    .collect();
}

/// The tooltip of the distance of a branch to its upstream.
fn divergence_hint(divergence: Divergence) -> String {
    if divergence == Divergence::default() {
        return "Up to date with its upstream".to_owned();
    }
    return format!(
        "{} to push, {} to pull",
        commits_text(divergence.ahead),
        commits_text(divergence.behind)
    );
}

/// Tells if the user drags this thing of the project now.
/// How a branch that no worktree has looks: a folder for a local one, a cloud for the one of a remote.
fn free_look(
    visuals: &egui::Visuals,
    snap: &RepoSnapshot,
    item: &Item,
) -> RowLook {
    let icon = match item.kind {
        ItemKind::LocalBranch | ItemKind::Worktree => icons::LOCAL_BRANCH,
        ItemKind::RemoteBranch => icons::REMOTE_BRANCH,
    };
    return RowLook {
        badges: divergence_badges(snap, item),
        is_warning: false,
        link: None,
        mark: Mark::Branch(icon, dot_color(visuals, snap, item.tip)),
        name: free_name(snap, item).to_owned(),
    };
}

/// The name of a branch that no worktree has. The branches of `origin` do not have its name: they have the cloud.
fn free_name<'snap>(
    snap: &'snap RepoSnapshot,
    item: &'snap Item,
) -> &'snap str {
    match item.kind {
        ItemKind::LocalBranch | ItemKind::Worktree => return &item.name,
        ItemKind::RemoteBranch => {
            let parts = remote_parts(snap, &item.name);
            if parts.remote == ORIGIN {
                return parts.branch;
            }
            return &item.name;
        }
    }
}

/// Draws a branch that no worktree has.
fn free_row(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    pulls: Option<&PullRequests>,
    item: &Item,
) -> Option<ProjectAction> {
    let kind = format!(
        "{}: {}",
        icons::item_hint(item.kind),
        item.name
    );
    let hint = item.divergence.map_or_else(
        || return kind.clone(),
        |divergence| {
            return format!(
                "{kind}\n{}",
                divergence_hint(divergence)
            );
        },
    );
    let look = RowLook {
        link: pull_request_badge(snap, pulls, item),
        ..free_look(ui.visuals(), snap, item)
    };
    return branch_row(ui, snap, item, &look, &hint);
}

fn has_origin(snap: &RepoSnapshot) -> bool {
    return snap.settings.remotes.iter().any(RemoteName::is_origin);
}

fn is_dragged(
    ui: &egui::Ui,
    snap: &RepoSnapshot,
    kind: &DragKind,
) -> bool {
    return drag::current(ui.ctx(), snap).is_some_and(|thing| return thing.kind == *kind);
}

/// Draws one row: the icon, the dot of the branch, the name, and the badges on the right. The name stops before them.
/// During a drag, the name of the drop takes their place. Under the pointer, "↓ 5" becomes "pull ↓ 5".
fn item_row(
    ui: &mut egui::Ui,
    look: &RowLook,
    state: &RowDrag,
    zone: Zone<ProjectAction>,
) -> Touched<ProjectAction> {
    let size = egui::vec2(ui.available_width(), ITEM_ROW_H);
    let touched = zone.allocate(ui, size);
    let rect = touched.response.rect;
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    match row_fill(visuals, state, &touched) {
        None => {}
        Some(fill) => {
            painter.rect_filled(rect, theme::RADIUS, fill);
        }
    }
    let is_marked = touched.is_pointed || matches!(state, RowDrag::Moved);
    let text_color = row_color(visuals, look, is_marked);
    let middle = rect.center().y;
    // The icon is a little lower than the letters: the grip stays between the two
    let letters = letters_middle(
        ui,
        egui::FontId::proportional(NAME_FONT),
        middle,
    )
    .max(middle);
    touched.show_grip(
        ui,
        egui::pos2(rect.left() + NAME_LEFT, letters),
    );
    let mark = egui::pos2(rect.left() + NAME_LEFT + DOT_R, middle);
    let icon = |text: &str, color: Color32| {
        let font = egui::FontId::proportional(ICON_FONT);
        painter.text(
            mark,
            egui::Align2::CENTER_CENTER,
            text,
            font,
            color,
        );
    };
    match look.mark {
        Mark::Branch(text, color) => icon(text, color),
        Mark::Dot(color) => {
            painter.circle_filled(mark, DOT_R, color);
        }
        Mark::Empty => {}
        Mark::Icon(text) => icon(text, text_color),
    }
    let mut right = rect.right() - END_GAP;
    // The buttons keep their place when a word shows: the pointer can go from one to the other
    let mut button_end = right;
    let mut action = touched.action;
    let RowBadges {
        badges,
        color: badge_color,
    } = row_badges(
        visuals,
        look,
        state,
        touched.response.contains_pointer(),
    );
    for badge in badges.iter().rev() {
        let button = badge_button(ui, &touched.response, badge, button_end);
        button_end -= text_width(ui, &badge.text, BADGE_FONT) + BADGE_GAP;
        let is_hovered = button.as_ref().is_some_and(|found| return found.is_pointed);
        let BadgeLook { color, text } = badge.look(visuals, is_hovered, badge_color);
        let shown = painter.text(
            egui::pos2(right, middle),
            egui::Align2::RIGHT_CENTER,
            text,
            egui::FontId::proportional(BADGE_FONT),
            color,
        );
        right = shown.left() - BADGE_GAP;
        action = button.and_then(|found| return found.action).or(action);
    }
    // egui puts the text on a whole pixel: it can end a little after its width
    ui.painter_at(rect.with_max_x(right + 2.0)).text(
        egui::pos2(rect.left() + NAME_LEFT + MARK_W, middle),
        egui::Align2::LEFT_CENTER,
        &look.name,
        egui::FontId::proportional(NAME_FONT),
        text_color,
    );
    return Touched { action, ..touched };
}

/// What the tooltip of a worktree adds when its folder is missing.
const fn missing_hint(worktree: &WorktreeInfo) -> &'static str {
    match (worktree.prunable, worktree.locked) {
        (false, _) => return "",
        (true, false) => return "\nIts folder is missing",
        (true, true) => return "\nIts folder is missing. It is locked: git keeps it",
    }
}

/// Tells that the folder of a worktree is missing, above its branch.
fn missing_row(ui: &mut egui::Ui) {
    let size = egui::vec2(ui.available_width(), ITEM_ROW_H);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter_at(rect).text(
        egui::pos2(
            rect.left() + NAME_LEFT + MARK_W,
            rect.center().y,
        ),
        egui::Align2::LEFT_CENTER,
        MISSING,
        egui::FontId::proportional(NAME_FONT),
        ui.visuals().error_fg_color,
    );
}

/// Puts the items of a project in their parts.
fn parts(snap: &RepoSnapshot) -> Parts<'_> {
    let slots = snap
        .worktrees
        .iter()
        .enumerate()
        .map(|(place, worktree)| {
            let position = WorktreeIndex::new(place);
            return Slot {
                item: snap.items.iter().find(|item| return item.worktree == Some(position)),
                position,
                worktree,
            };
        })
        .collect();
    let mut branches: Vec<&Item> = snap
        .items
        .iter()
        .filter(|item| return item.worktree.is_none())
        .filter(|item| return item.full_name().is_some())
        .collect();
    // A local branch is just above the one of the remote
    branches.sort_by_key(|item| {
        let is_remote = item.kind == ItemKind::RemoteBranch;
        return (
            free_name(snap, item).to_lowercase(),
            is_remote,
        );
    });
    return Parts { branches, slots };
}

/// Keeps the item under the pointer for the graph of this frame.
fn point_at(
    ctx: &egui::Context,
    snap: &RepoSnapshot,
    item: &Item,
) {
    let pointed = Pointed {
        pass: ctx.cumulative_pass_nr(),
        project: snap.path.clone(),
        tip: item.tip,
    };
    ctx.data_mut(|data| return data.insert_temp(pointed_id(), pointed));
}

fn pointed_id() -> egui::Id {
    return egui::Id::unique("pointed_item");
}

fn progress_hint(progress: &Progress) -> String {
    let name = progress.operation.title();
    return progress.place().map_or_else(
        || return format!("{name} in progress"),
        |[number, total]| return format!("{name} in progress: commit {number} of {total}"),
    );
}

/// The badge that forgets a worktree whose folder is missing. git keeps a locked one.
fn prune_badge(worktree: &WorktreeInfo) -> Option<Badge> {
    return (worktree.prunable && !worktree.locked).then(|| {
        return Badge {
            button: Some(BadgeButton {
                action: ProjectAction::Prune(worktree.path.clone()),
                color: ACTION_COLOR,
                hint: "Forget this worktree. Its branch stays".to_owned(),
                word: "",
            }),
            is_warning: false,
            text: "prune".to_owned(),
        };
    });
}

/// The tooltip of the button of a pull.
fn pull_hint(order: &PullOrder) -> String {
    return order.rebase_onto.as_ref().map_or_else(
        || return "Fetch, then move the branch forward to its upstream".to_owned(),
        |onto| {
            return format!(
                "Fetch, then rebase the branch onto {}, after a confirmation",
                onto.short()
            );
        },
    );
}

/// The pull of a local branch, when its upstream has commits that it does not have.
fn pull_order(
    snap: &RepoSnapshot,
    item: &Item,
) -> Option<PullOrder> {
    let branch = item.local_branch().or_none()?;
    let divergence = item
        .divergence
        .filter(|distance| return distance.behind > 0)
        .or_none()?;
    if divergence.ahead == 0 {
        return Some(PullOrder {
            branch,
            rebase_onto: None,
        });
    }
    let upstream = snap.settings.upstreams.get(&branch).or_none()?;
    let onto = snap
        .items
        .iter()
        .find_map(|other| {
            return other.full_name().filter(|_| return other.name == upstream.as_str());
        })
        .or_none()?;
    return Some(PullOrder {
        branch,
        rebase_onto: Some(onto.clone()),
    });
}

/// The link to the pull request of a branch, or to the page that creates it. None for a main branch, for a branch
/// that is not on GitHub, and before the first read of the numbers.
fn pull_request_badge(
    snap: &RepoSnapshot,
    pulls: Option<&PullRequests>,
    item: &Item,
) -> Option<Badge> {
    let repository = snap.settings.github.as_ref().or_none()?;
    let known = pulls
        .filter(|found| return found.repository() == repository)
        .or_none()?;
    let branch = branch_on_origin(snap, item)
        .filter(|name| return !snap.settings.main_branches.contains(name))
        .or_none()?;
    let badge = |text: String, word: &'static str, hint: &str, page: PageUrl| {
        return Badge {
            button: Some(BadgeButton {
                action: ProjectAction::Browse(page),
                color: ACTION_COLOR,
                hint: hint.to_owned(),
                word,
            }),
            is_warning: false,
            text,
        };
    };
    return Some(known.number(&branch).map_or_else(
        || {
            let page = repository.creation_page(&branch);
            let hint = "Create the pull request on GitHub";
            return badge("PR".to_owned(), "create", hint, page);
        },
        |number| {
            let page = repository.page(number);
            return badge(
                format!("#{number}"),
                "open",
                "Open the pull request on GitHub",
                page,
            );
        },
    ));
}

/// The button of the commits to push. With commits to pull too, it pulls first, or replaces the commits
/// that a rebase wrote again.
fn push_button(
    snap: &RepoSnapshot,
    item: &Item,
) -> Option<BadgeButton> {
    let branch = item.local_branch().or_none()?;
    let distance = item.divergence.filter(|found| return found.ahead > 0).or_none()?;
    if item.is_rewritten {
        return Some(BadgeButton {
            action: ProjectAction::Open(Topic::ForcePush(branch)),
            color: FORCE_COLOR,
            hint: "The pushed commits were written again: replace them, after a confirmation".to_owned(),
            word: "force push…",
        });
    }
    if distance.behind == 0 {
        return Some(BadgeButton {
            action: ProjectAction::Push(branch),
            color: ACTION_COLOR,
            hint: "Push the commits to the upstream of the branch".to_owned(),
            word: "push",
        });
    }
    let order = pull_order(snap, item).or_none()?;
    return Some(BadgeButton {
        color: ACTION_COLOR,
        hint: format!(
            "The upstream has new commits. {}",
            pull_hint(&order)
        ),
        word: "pull first",
        action: ProjectAction::Pull(order),
    });
}

fn row_badges(
    visuals: &egui::Visuals,
    look: &RowLook,
    state: &RowDrag,
    is_under_pointer: bool,
) -> RowBadges {
    match state {
        RowDrag::Idle => {
            return RowBadges {
                badges: look
                    .link
                    .iter()
                    .filter(|_| return is_under_pointer)
                    .chain(&look.badges)
                    .cloned()
                    .collect(),
                color: visuals.weak_text_color(),
            };
        }
        RowDrag::Moved => {
            return RowBadges {
                badges: vec![Badge::text(DRAGGED.to_owned())],
                color: visuals.weak_text_color(),
            };
        }
        RowDrag::Target(label, color) => {
            return RowBadges {
                badges: vec![Badge::text((*label).to_owned())],
                color: theme::ink(visuals, *color),
            };
        }
    }
}

/// The color of the name of a row. The one under the pointer stands out.
fn row_color(
    visuals: &egui::Visuals,
    look: &RowLook,
    is_marked: bool,
) -> Color32 {
    if look.is_warning {
        return visuals.warn_fg_color;
    }
    if is_marked {
        return visuals.strong_text_color();
    }
    return visuals.text_color();
}

/// What the row of an item does during the drag of a thing.
fn row_drag(
    item: &Item,
    dragged: Option<&DragKind>,
    offer: Option<&Offer>,
) -> RowDrag {
    let is_moved = matches!(dragged, Some(DragKind::Branch(full)) if item.full_name() == Some(full));
    if is_moved {
        return RowDrag::Moved;
    }
    return offer.map_or(RowDrag::Idle, |found| {
        return RowDrag::Target(found.label, found.color);
    });
}

/// The background of a row: under the pointer, or during its drag.
fn row_fill(
    visuals: &egui::Visuals,
    state: &RowDrag,
    touched: &Touched<ProjectAction>,
) -> Option<Color32> {
    let hovered = visuals.widgets.hovered.weak_bg_fill;
    match state {
        RowDrag::Idle => return touched.is_pointed.then_some(hovered),
        RowDrag::Moved => return Some(hovered),
        RowDrag::Target(_, color) => {
            return touched
                .response
                .contains_pointer()
                .then(|| return color.gamma_multiply(TARGET_STRENGTH));
        }
    }
}

/// The width that a row needs for its name and its badges.
fn row_width(
    ui: &egui::Ui,
    look: &RowLook,
) -> f32 {
    let badges: f32 = look
        .badges
        .iter()
        .map(|badge| return text_width(ui, &badge.text, BADGE_FONT) + BADGE_GAP)
        .sum();
    return NAME_LEFT + MARK_W + text_width(ui, &look.name, NAME_FONT) + badges + END_GAP;
}

/// Shows the rows of a section, with a space on each side.
fn rows<R>(
    ui: &mut egui::Ui,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    return rows_frame().show(ui, content).inner;
}

fn rows_frame() -> egui::Frame {
    return egui::Frame::new().inner_margin(theme::ROWS_MARGIN);
}

/// The title of a section of branches or of stashes.
fn section_title(
    ui: &mut egui::Ui,
    title: &Title,
    name: &str,
) -> egui::Response {
    let color = ui.visuals().weak_text_color();
    return title_name(ui, title, name, color, TITLE_GAP);
}

/// The color of the title of a worktree.
fn slot_color(
    visuals: &egui::Visuals,
    worktree: &WorktreeInfo,
) -> Color32 {
    if worktree.prunable {
        return visuals.error_fg_color;
    }
    return visuals.weak_text_color();
}

/// The section of a worktree: its title with its badge, then its branch. A drop on the title switches the worktree, and
/// the drag of the title of a linked worktree removes it. Without its folder, it has a message in place of the two.
fn slot_content(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    pulls: Option<&PullRequests>,
    slot: &Slot<'_>,
) -> Option<ProjectAction> {
    let worktree = slot.worktree;
    let offer = drag::current(ui.ctx(), snap)
        .filter(|_| return !worktree.prunable)
        .and_then(|dragged| {
            return drag::worktree_offer(snap, &worktree.path, &dragged.kind);
        });
    let folder = worktree.path.to_string();
    // Nothing removes the main worktree, and "prune" forgets one without a folder
    let kind = (slot.position != WorktreeIndex::MAIN && !worktree.prunable)
        .then(|| return DragKind::Worktree(worktree.path.clone()));
    let is_moved = kind.as_ref().is_some_and(|kind| return is_dragged(ui, snap, kind));
    let title = title_place(ui);
    let button = title_button(
        ui,
        &folder,
        prune_badge(worktree),
        title.rect,
    );
    let label = offer.as_ref().map(|found| return found.label);
    let end = title_end(
        ui,
        label.or_else(|| return is_moved.then_some(DRAGGED)),
        button.width,
    );
    let hint = format!(
        "Worktree: {folder}{}",
        missing_hint(worktree)
    );
    let color = slot_color(ui.visuals(), worktree);
    let name = title_name(
        ui,
        &title,
        &slot_title(slot),
        color,
        end,
    )
    .on_hover_text(&hint);
    match kind {
        None => {}
        Some(kind) => {
            let drag_hint = format!("{hint}\nDrag it to remove the worktree");
            title_drag(
                ui,
                snap,
                kind,
                drag_hint,
                &title,
                name.rect,
            );
        }
    }
    let dropped = title_drop(ui, &worktree.path, offer, &title);
    let row = rows(ui, |list| {
        if worktree.prunable {
            missing_row(list);
        }
        return slot_item(list, snap, pulls, slot);
    });
    return row.or(button.action).or(dropped);
}

/// The tooltip of the item of a slot: the folder, the rebase, the conflicts, the changes, the distance to the upstream,
/// then the distance to the main worktree.
fn slot_hint(slot: &Slot<'_>) -> String {
    let upstream = slot.item.and_then(|item| return item.divergence).map(divergence_hint);
    let lines: Vec<String> = [
        Some(format!(
            "Worktree: {}{}",
            slot.worktree.path,
            missing_hint(slot.worktree)
        )),
        slot.worktree.progress.as_ref().map(progress_hint),
        conflicts_hint(slot.worktree),
        changes_hint(slot.worktree),
        upstream,
        slot.worktree.versus_main.map(versus_main_hint),
    ]
    .into_iter()
    .flatten()
    .collect();
    return lines.join("\n");
}

/// Draws the item of a slot, and gives what the user asks for with it.
fn slot_item(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    pulls: Option<&PullRequests>,
    slot: &Slot<'_>,
) -> Option<ProjectAction> {
    let link = slot.item.and_then(|item| return pull_request_badge(snap, pulls, item));
    let look = RowLook {
        link,
        ..slot_look(ui.visuals(), snap, slot)
    };
    let hint = slot_hint(slot);
    match slot.item {
        // Its message is enough
        None if slot.worktree.prunable => return None,
        None => {
            let zone = Zone {
                click: None,
                is_movable: false,
            };
            item_row(ui, &look, &RowDrag::Idle, zone).hint(hint);
            return None;
        }
        Some(item) => return branch_row(ui, snap, item, &look, &hint),
    }
}

/// How the item of a slot looks: its branch, "detached at <id>" in the warning color, or "no commit".
fn slot_look(
    visuals: &egui::Visuals,
    snap: &RepoSnapshot,
    slot: &Slot<'_>,
) -> RowLook {
    let badges = branch_badges(snap, slot);
    match slot.item {
        None => {
            return RowLook {
                badges,
                is_warning: false,
                link: None,
                mark: Mark::Empty,
                name: "no commit".to_owned(),
            };
        }
        Some(item) if item.local_branch().is_some() => {
            return RowLook {
                badges,
                is_warning: false,
                link: None,
                mark: Mark::Dot(dot_color(visuals, snap, item.tip)),
                name: item.name.clone(),
            };
        }
        Some(item) => {
            return RowLook {
                badges,
                is_warning: true,
                link: None,
                mark: Mark::Icon(icons::DETACHED),
                name: format!(
                    "detached at {}",
                    git::short_id(item.tip)
                ),
            };
        }
    }
}

/// The title of a slot: a linked worktree has the name of its folder.
fn slot_title(slot: &Slot<'_>) -> String {
    if slot.position == WorktreeIndex::MAIN {
        return MAIN_TITLE.to_owned();
    }
    return folder_name(&slot.worktree.path);
}

/// The width that the section of a worktree needs for its title and for its branch.
fn slot_width(
    ui: &egui::Ui,
    snap: &RepoSnapshot,
    slot: &Slot<'_>,
) -> f32 {
    let button = prune_badge(slot.worktree).map_or(0.0, |badge| {
        return text_width(ui, &badge.text, BADGE_FONT) + BADGE_GAP;
    });
    let title = title_width(ui, &slot_title(slot)) + button;
    let branch = row_width(ui, &slot_look(ui.visuals(), snap, slot));
    let missing = slot.worktree.prunable.then(|| {
        return NAME_LEFT + MARK_W + text_width(ui, MISSING, NAME_FONT) + END_GAP;
    });
    return title.max(branch).max(missing.unwrap_or_default());
}

/// The tooltip of a stash: its full message, its branch, and what a drag does.
fn stash_hint(stash: &Stash) -> String {
    let branch = stash.branch.as_ref().map_or_else(
        || return String::new(),
        |name| return format!("\nFrom {name}"),
    );
    return format!(
        "Stash: {}{branch}\nDrag it on the title of a worktree to apply it",
        stash.name
    );
}

/// How a stash looks: its message, its branch and its age.
fn stash_look(
    stash: &Stash,
    now: i64,
) -> RowLook {
    let branch = stash
        .branch
        .as_ref()
        .map(|name| return drag::cut(name.as_str(), STASH_BRANCH_MAX));
    return RowLook {
        badges: branch
            .into_iter()
            .chain([time_marks::short_age(stash.time, now)])
            .map(Badge::text)
            .collect(),
        is_warning: false,
        link: None,
        mark: Mark::Icon(icons::STASH),
        name: stash.name.clone(),
    };
}

/// Draws a stash. A click shows its files, and the user can drag it.
fn stash_row(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    stash: &Stash,
) -> Option<ProjectAction> {
    let kind = DragKind::Stash(stash.clone());
    let state = drag::current(ui.ctx(), snap)
        .filter(|thing| return thing.kind == kind)
        .map_or(RowDrag::Idle, |_| return RowDrag::Moved);
    let look = stash_look(stash, Timestamp::now().as_second());
    let zone = Zone {
        click: Some(ProjectAction::Show(stash.oid)),
        is_movable: true,
    };
    let touched = item_row(ui, &look, &state, zone).hint(stash_hint(stash));
    drag::start(&touched, snap, kind);
    return touched.action;
}

/// The section of the stashes, the last one first.
fn stashes_content(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
) -> Option<ProjectAction> {
    let title = title_place(ui);
    section_title(ui, &title, STASHES_TITLE);
    return rows(ui, |list| {
        let mut action = None;
        for stash in &snap.stashes {
            action = stash_row(list, snap, stash).or_else(|| return action.take());
        }
        return action;
    });
}

/// The switch of the main worktree to the branch of a row, after a double-click.
fn switch(
    response: &egui::Response,
    item: &Item,
) -> Option<ProjectAction> {
    return item
        .full_name()
        .filter(|_| return response.double_clicked())
        .filter(|_| return item.worktree != Some(WorktreeIndex::MAIN))
        .cloned()
        .map(ProjectAction::Switch);
}

/// The width of a text on one line.
fn text_width(
    ui: &egui::Ui,
    text: &str,
    size: f32,
) -> f32 {
    let font = egui::FontId::proportional(size);
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        font,
        Color32::PLACEHOLDER,
    );
    return galley.size().x;
}

/// Draws a badge at the end of a title.
fn title_button(
    ui: &egui::Ui,
    key: &str,
    badge: Option<Badge>,
    rect: egui::Rect,
) -> TitleButton {
    let badge = match badge {
        // The name of a drop takes its place
        Some(badge) if !egui::DragAndDrop::has_any_payload(ui.ctx()) => badge,
        None | Some(_) => {
            return TitleButton {
                action: None,
                width: TITLE_GAP,
            };
        }
    };
    let id = ui.scope_id().with(("title_button", key));
    let line = ui.interact(rect, id, egui::Sense::hover());
    let right = rect.right() - TITLE_GAP;
    let button = badge_button(ui, &line, &badge, right);
    let is_hovered = button.as_ref().is_some_and(|found| return found.is_pointed);
    let BadgeLook { color, text } = badge.look(
        ui.visuals(),
        is_hovered,
        ui.visuals().weak_text_color(),
    );
    let shown = ui.painter().text(
        egui::pos2(right, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        text,
        egui::FontId::proportional(BADGE_FONT),
        color,
    );
    return TitleButton {
        action: button.and_then(|found| return found.action),
        width: rect.right() - shown.left() + BADGE_GAP,
    };
}

/// Lets the user drag the title of a section. Only the pointer and the grip show it: a background is for a thing that a
/// click or a double-click selects. `name` is the place of its text.
fn title_drag(
    ui: &egui::Ui,
    snap: &RepoSnapshot,
    kind: DragKind,
    hint: String,
    title: &Title,
    name: egui::Rect,
) {
    let rect = title.rect;
    let id = ui.scope_id().with(("title_drag", &kind));
    let is_moved = is_dragged(ui, snap, &kind);
    let zone: Zone<ProjectAction> = Zone {
        click: None,
        is_movable: true,
    };
    let touched = zone.interact(ui, rect, id).hint(hint);
    let letters = letters_middle(
        ui,
        egui::FontId::proportional(BADGE_FONT),
        name.center().y,
    );
    touched.show_grip(
        ui,
        egui::pos2(rect.left() + TITLE_LEFT, letters),
    );
    drag::start(&touched, snap, kind);
    if is_moved {
        dragged_word(ui, rect);
    }
}

/// Shows what a drop on the title of a slot does, and gives its action after the drop.
fn title_drop(
    ui: &egui::Ui,
    folder: &WorktreePath,
    offer: Option<Offer>,
    title: &Title,
) -> Option<ProjectAction> {
    let offer = offer.or_none()?;
    let rect = title.rect;
    let response = ui.interact(
        rect,
        ui.scope_id().with(("title", folder)),
        egui::Sense::hover(),
    );
    if response.contains_pointer() {
        let fill = offer.color.gamma_multiply(TARGET_STRENGTH);
        let shape = egui::Shape::rect_filled(rect, 0, fill);
        ui.painter().set(title.back, shape);
    }
    ui.painter().text(
        egui::pos2(
            rect.right() - TITLE_GAP,
            rect.center().y,
        ),
        egui::Align2::RIGHT_CENTER,
        offer.label,
        egui::FontId::proportional(BADGE_FONT),
        theme::ink(ui.visuals(), offer.color),
    );
    return offer.accept(&response);
}

/// The width that the title of a slot leaves at its end: for the text of a drag, or for its badge.
fn title_end(
    ui: &egui::Ui,
    label: Option<&str>,
    button_w: f32,
) -> f32 {
    return label.map_or(button_w, |shown| {
        return text_width(ui, shown, BADGE_FONT) + TITLE_GAP + BADGE_GAP;
    });
}

/// Draws the name of a title, which stops before `end`.
fn title_name(
    ui: &mut egui::Ui,
    title: &Title,
    name: &str,
    color: Color32,
    end: f32,
) -> egui::Response {
    let rect = title.rect;
    let place = rect.with_min_x(rect.left() + TITLE_LEFT).with_max_x(rect.right() - end);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let mut line = ui.new_child(egui::UiBuilder::new().max_rect(place).layout(layout));
    let text = RichText::new(name).size(BADGE_FONT).color(color);
    return line.add(egui::Label::new(text).selectable(false).truncate());
}

/// Keeps the place of a title. It has no background: only the titles of the projects have one.
fn title_place(ui: &mut egui::Ui) -> Title {
    let size = egui::vec2(ui.available_width(), theme::ROW_H);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    return Title {
        back: ui.painter().add(egui::Shape::Noop),
        rect,
    };
}

/// The width that the title of a section needs, without the margins of the rows.
fn title_width(
    ui: &egui::Ui,
    name: &str,
) -> f32 {
    let margins = rows_frame().total_margin().sum().x;
    return text_width(ui, name, BADGE_FONT) + TITLE_LEFT + TITLE_GAP - margins;
}

/// The tooltip of the distance of a worktree to the main worktree.
fn versus_main_hint(divergence: Divergence) -> String {
    if divergence == Divergence::default() {
        return "On the commit of the main worktree".to_owned();
    }
    return format!(
        "{} that the main worktree does not have, {} of the main worktree that it does not have",
        commits_text(divergence.ahead),
        commits_text(divergence.behind)
    );
}

#[cfg(test)]
mod tests {
    use gitkree_core::names::Upstream;
    use gitkree_core::names::WorktreeName;
    use gitkree_core::paths::GitFolder;
    use gitkree_core::positions::WorktreeIndex;
    use std::collections::HashMap;

    use std::slice::from_ref;

    use eframe::egui::CursorIcon;
    use egui_kittest::Harness;
    use gitkree_core::changes::ChangeKind;
    use gitkree_core::changes::ChangedFile;
    use gitkree_core::changes::WorktreeStatus;
    use gitkree_core::graph;
    use gitkree_core::pull_request::GitHubRepository;
    use gitkree_core::pull_request::RequestNumber;
    use gitkree_core::settings::Settings;
    use gitkree_core::stash::Order;

    use gitkree_core::resolve::Operation;

    use super::*;
    use crate::commit_menu;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::item_key;
    use crate::commit_menu::tests::ref_name;
    use crate::commit_menu::tests::remote_name;
    use crate::commit_menu::tests::stash;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::paint;
    use crate::screen::show;

    /// The URL of the project of the tests.
    const SHOP_URL: &str = "git@github.com:ann/shop.git";

    #[test]
    fn a_branch_dropped_on_a_worktree_or_on_a_branch() {
        let mut window = window(snapshot());
        let (fix, spike) = (
            window.center("fix"),
            window.center("spike"),
        );
        let folder = window.center(MAIN_TITLE);
        // From the top, "main" is the branch of the worktree, then the one of origin
        let mains = window.rects("main");
        let [main, remote] = [0, 1].map(|place| return mains[place].center());
        let mut drag_to = |start: egui::Pos2, end: egui::Pos2| {
            window.drag(start, end);
            let labels = ["switch", "rebase onto", "dragged"].map(|label| return window.rects(label).len());
            assert_eq!(
                window.state_mut().answers(),
                [],
                "before the drop"
            );
            window.release(end);
            return (
                window.state_mut().answers().pop(),
                labels,
            );
        };
        let rebase = |branch: &str, onto: &str| {
            return Some(ProjectAction::Open(Topic::Rebase {
                branch: branch_name(branch),
                onto: ref_name(onto),
            }));
        };
        let switch = |to: &str| {
            let full = "refs/heads/fix".to_owned();
            return Some(ProjectAction::SwitchIn(
                WorktreePath::new(to),
                ref_name(&full),
            ));
        };
        let of_fix = [2, 2, 1];
        assert_eq!(
            drag_to(fix, spike),
            (switch("/wt/spike"), of_fix)
        );
        assert_eq!(
            drag_to(fix, folder),
            (switch("/wt/main"), of_fix)
        );
        assert_eq!(
            drag_to(fix, main),
            (rebase("fix", "refs/heads/main"), of_fix)
        );
        assert_eq!(
            drag_to(fix, remote),
            (
                rebase("fix", "refs/remotes/origin/main"),
                of_fix
            )
        );
        // A worktree has main: no switch, and a branch of origin cannot be rebased
        assert_eq!(
            drag_to(main, fix),
            (
                rebase("main", "refs/heads/fix"),
                [0, 2, 1]
            )
        );
        assert_eq!(drag_to(main, spike), (None, [0, 2, 1]));
        assert_eq!(drag_to(remote, fix), (None, [0, 0, 1]));
        assert_eq!(drag_to(fix, fix).0, None, "on itself");
    }

    #[test]
    fn a_missing_worktree_keeps_its_branch_under_a_message_with_a_prune() {
        let mut snap = snapshot();
        snap.items.push(item(
            "refs/heads/login",
            ItemKind::Worktree,
            Some(2),
        ));
        let missing = snap.worktrees[2].path.clone();
        let mut shown = window(snap);
        let tops = ["gone", MISSING, "login", BRANCHES_TITLE].map(|text| return shown.center(text).y);
        assert!(tops.is_sorted(), "{tops:?}");
        assert_eq!(shown.rects("prune").len(), 1);
        let (start, title) = (
            shown.center("fix"),
            shown.center("gone"),
        );
        shown.drag(start, title);
        assert_eq!(
            shown.rects("switch").len(),
            2,
            "not without a folder"
        );
        shown.release(title);
        assert_eq!(shown.state_mut().answers(), []);
        shown.click_text("prune");
        let pruned = ProjectAction::Prune(missing);
        assert_eq!(shown.state_mut().answers(), [pruned]);
        let mut locked = snapshot();
        locked.worktrees[2].locked = true;
        let window = window(locked);
        assert!(window.has_text(MISSING) && !window.has_text("prune"));
    }

    #[test]
    fn branches_have_a_title_to_drag_for_an_origin_without_a_branch() {
        for (remotes, is_shown) in [
            (Vec::new(), false),
            (vec![remote_name(ORIGIN)], true),
        ] {
            let mut snap = snapshot();
            snap.items.clear();
            snap.settings.remotes = remotes;
            assert_eq!(
                window(snap).has_text(BRANCHES_TITLE),
                is_shown
            );
        }
    }

    #[test]
    fn branches_have_the_order_of_their_names_with_the_local_one_first() {
        let mut snap = snapshot();
        snap.settings.remotes = ["fork", "origin"].map(remote_name).to_vec();
        let remote = [
            "fork/feat/cart",
            "origin/feat/cart",
            "origin/Zoom",
        ]
        .map(|name| {
            return item(
                &format!("refs/remotes/{name}"),
                ItemKind::RemoteBranch,
                None,
            );
        });
        let local = ["feat/cart", "shop"].map(|name| {
            return item(
                &format!("refs/heads/{name}"),
                ItemKind::LocalBranch,
                None,
            );
        });
        snap.items = remote.into_iter().chain(local).collect();
        let shown: Vec<_> = parts(&snap)
            .branches
            .iter()
            .map(|branch| return free_look(&egui::Visuals::dark(), &snap, branch))
            .map(|look| match look.mark {
                Mark::Branch(icon, _) => return (icon, look.name),
                Mark::Dot(_) | Mark::Empty | Mark::Icon(_) => panic!("no icon of a branch"),
            })
            .collect();
        let wanted = [
            (icons::LOCAL_BRANCH, "feat/cart"),
            (icons::REMOTE_BRANCH, "feat/cart"),
            (icons::REMOTE_BRANCH, "fork/feat/cart"),
            (icons::LOCAL_BRANCH, "shop"),
            (icons::REMOTE_BRANCH, "Zoom"),
        ]
        .map(|(icon, name)| return (icon, name.to_owned()));
        assert_eq!(shown, wanted);
    }

    #[test]
    fn changes_count_each_file_one_time() {
        let file = |path: &str| {
            return ChangedFile {
                kind: ChangeKind::Modified,
                old_path: None,
                path: RepoFilePath::new(path),
            };
        };
        let mut found = worktree("main", false);
        assert_eq!(changes_badge(&found), None, "no change");
        found.changes.staged = vec![file("a")];
        assert_eq!(
            changes_badge(&found).map(|badge| return badge.text),
            Some(format!("{} 1", icons::CHANGES))
        );
        assert_eq!(
            changes_hint(&found),
            Some("1 file is not committed".to_owned())
        );
        found.changes.unstaged = vec![file("a"), file("b")];
        assert_eq!(
            changes_badge(&found).map(|badge| return badge.text),
            Some(format!("{} 2", icons::CHANGES)),
            "a is staged and changed again"
        );
    }

    #[test]
    fn content_width_follows_the_longest_name() {
        let width = |snap: RepoSnapshot| {
            let window = paint(WINDOW, 0.0, move |ui, found| {
                *found = content_width(ui, &snap);
            });
            return window.state().data;
        };
        let mut snap = snapshot();
        snap.items[2].name = "origin/a-branch-with-a-name-that-is-very-long".to_owned();
        assert!(
            width(snap) > width(snapshot()),
            "a remote branch counts"
        );
    }

    #[test]
    fn content_width_shows_the_longest_name_without_a_cut() {
        let long = "a-branch-with-a-name-that-is-very-long-for-a-sidebar";
        // The branch at 0 has counts, and the one at 2 has none
        for position in [0, 2] {
            let mut snap = snapshot();
            snap.items[0].divergence = Some(Divergence { ahead: 12, behind: 3 });
            snap.items[position].name = long.to_owned();
            let window = narrow(snap);
            let texts = window.painted();
            let row = texts.iter().find(|found| return found.text == long).unwrap();
            let (right, end) = (row.rect.right(), row.clip.right());
            assert!(right <= end, "{right} {end}");
        }
    }

    #[test]
    fn distance_hints_give_the_two_counts() {
        let of = |ahead: usize, behind: usize| return Divergence { ahead, behind };
        assert_eq!(
            divergence_hint(of(1, 5)),
            "1 commit to push, 5 commits to pull"
        );
        assert_eq!(
            divergence_hint(of(0, 0)),
            "Up to date with its upstream"
        );
        assert_eq!(
            versus_main_hint(of(1, 2)),
            "1 commit that the main worktree does not have, 2 commits of the main worktree that it \
             does not have"
        );
    }

    #[test]
    fn divergence_badges_have_a_button_for_each_case() {
        let mut snap = snapshot();
        snap.settings.upstreams.insert(
            branch_name("fix"),
            Upstream::new("origin/main"),
        );
        let mut badges = |ahead: usize, behind: usize, is_rewritten: bool| {
            snap.items[0].divergence = Some(Divergence { ahead, behind });
            snap.items[0].is_rewritten = is_rewritten;
            return divergence_badges(&snap, &snap.items[0])
                .into_iter()
                .map(|badge| {
                    let button = badge.button.unwrap();
                    return (
                        format!("{} {}", button.word, badge.text),
                        button.action,
                    );
                })
                .collect::<Vec<_>>();
        };
        let (up, down) = (icons::AHEAD, icons::BEHIND);
        let pull = |rebase_onto: Option<&str>| {
            return ProjectAction::Pull(PullOrder {
                branch: branch_name("fix"),
                rebase_onto: rebase_onto.map(ref_name),
            });
        };
        let rebase = pull(Some("refs/remotes/origin/main"));
        assert_eq!(badges(0, 0, false), [], "up to date");
        let push = ProjectAction::Push(branch_name("fix"));
        assert_eq!(
            badges(2, 0, false),
            [(format!("push {up} 2"), push)]
        );
        assert_eq!(
            badges(0, 5, false),
            [(format!("pull {down} 5"), pull(None))]
        );
        assert_eq!(
            badges(2, 5, false),
            [
                (
                    format!("pull first {up} 2"),
                    rebase.clone()
                ),
                (format!("pull {down} 5"), rebase.clone()),
            ]
        );
        let force = ProjectAction::Open(Topic::ForcePush(branch_name("fix")));
        assert_eq!(
            badges(2, 5, true),
            [
                (format!("force push… {up} 2"), force),
                (format!("pull {down} 5"), rebase),
            ]
        );
    }

    fn item(
        key: &str,
        kind: ItemKind,
        worktree: Option<usize>,
    ) -> Item {
        return Item {
            divergence: None,
            is_rewritten: false,
            key: item_key(key),
            kind,
            name: item_name(key).to_owned(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
            worktree: worktree.map(WorktreeIndex::new),
        };
    }

    fn item_name(key: &str) -> &str {
        return key
            .strip_prefix("refs/heads/")
            .or_else(|| return key.strip_prefix("refs/remotes/"))
            .unwrap_or(key);
    }

    /// The sidebar in the width that it asks for.
    fn narrow(snap: RepoSnapshot) -> Harness<'static, Tested<RepoSnapshot, ()>> {
        return paint(WINDOW, snap, |ui, shown| {
            let width = content_width(ui, shown);
            ui.allocate_ui(egui::vec2(width, 600.0), |list| {
                project_items(list, shown, None);
            });
        });
    }

    /// A project of GitHub, whose branch `fix` has 2 commits to push.
    fn on_github() -> RepoSnapshot {
        let mut snap = snapshot();
        snap.items[0].divergence = Some(Divergence { ahead: 2, behind: 0 });
        snap.settings = Settings {
            github: GitHubRepository::parse(SHOP_URL),
            main_branches: vec![branch_name("main")],
            remotes: vec![
                remote_name("origin"),
                remote_name("fork"),
            ],
            upstreams: HashMap::from([(
                branch_name("fix"),
                Upstream::new("origin/fix"),
            )]),
            ..Settings::default()
        };
        return snap;
    }

    #[test]
    fn only_a_row_with_a_click_has_a_finger() {
        let mut snap = snapshot();
        snap.worktrees.push(worktree("empty", false));
        let mut window = window(snap);
        for (text, cursor) in [
            ("no commit", CursorIcon::Default),
            ("fix", CursorIcon::PointingHand),
            (MAIN_TITLE, CursorIcon::Default),
            ("empty", CursorIcon::Grab),
        ] {
            window.move_to(window.center(text));
            assert_eq!(window.cursor(), cursor, "{text}");
        }
    }

    #[test]
    fn parts_give_a_slot_to_each_worktree_and_a_section_to_the_other_branches() {
        let snap = snapshot();
        let found = parts(&snap);
        let keys = |items: &[&Item]| {
            return items
                .iter()
                .map(|found_item| return found_item.key.clone())
                .collect::<Vec<_>>();
        };
        let slots: Vec<_> = found
            .slots
            .iter()
            .map(|slot| {
                return (
                    slot.position,
                    slot.item.map(|held| return held.key.clone()),
                );
            })
            .collect();
        assert_eq!(
            slots,
            [
                (
                    WorktreeIndex::MAIN,
                    Some(item_key("refs/heads/main"))
                ),
                (
                    WorktreeIndex::new(1),
                    Some(item_key("/wt/spike"))
                ),
                (WorktreeIndex::new(2), None),
            ],
            "a missing worktree keeps its slot"
        );
        assert_eq!(
            keys(&found.branches),
            [
                item_key("refs/heads/fix"),
                item_key("refs/remotes/origin/main")
            ],
            "a branch of a worktree is only in its slot"
        );
    }

    #[test]
    fn project_items_show_the_changes_and_the_distance_to_the_upstream() {
        let mut snap = snapshot();
        snap.items[1].divergence = Some(Divergence { ahead: 3, behind: 4 });
        snap.worktrees[1].versus_main = Some(Divergence { ahead: 1, behind: 2 });
        snap.worktrees[1].branch = None;
        snap.worktrees[1].changes.unstaged = vec![ChangedFile {
            kind: ChangeKind::Modified,
            old_path: None,
            path: RepoFilePath::new("a"),
        }];
        snap.worktrees.push(worktree("empty", false));
        let window = window(snap);
        let id = git::short_id(Oid::from_bytes(&[1; 20]).unwrap());
        for (wanted, times) in [
            (format!("{} 3", icons::AHEAD), 1),
            (format!("{} 4", icons::BEHIND), 1),
            (format!("{} 1", icons::AHEAD), 0),
            (format!("{} 1", icons::CHANGES), 1),
            (format!("detached at {id}"), 1),
            ("no commit".to_owned(), 1),
            (MAIN_TITLE.to_owned(), 1),
            ("spike".to_owned(), 1),
            (BRANCHES_TITLE.to_owned(), 1),
            ("origin/main".to_owned(), 0),
        ] {
            assert_eq!(
                window.rects(&wanted).len(),
                times,
                "{wanted}"
            );
        }
    }

    #[test]
    fn pull_order_asks_for_a_rebase_only_with_commits_of_its_own() {
        let mut snap = snapshot();
        let main = Some(Upstream::new("origin/main"));
        snap.settings.upstreams = main
            .map(|upstream| return (branch_name("fix"), upstream))
            .into_iter()
            .collect();
        let mut order = |ahead: usize, behind: usize| {
            snap.items[0].divergence = Some(Divergence { ahead, behind });
            return pull_order(&snap, &snap.items[0]).map(|found| return found.rebase_onto);
        };
        assert_eq!(order(2, 0), None, "nothing to pull");
        assert_eq!(order(0, 5), Some(None));
        let upstream = ref_name("refs/remotes/origin/main");
        assert_eq!(order(2, 5), Some(Some(upstream)));
        assert_eq!(
            pull_order(&snap, &snap.items[2]),
            None,
            "a remote branch"
        );
    }

    #[test]
    fn pull_request_badge_needs_a_branch_of_github() {
        let mut snap = on_github();
        let word = |shown: &RepoSnapshot, place: usize| {
            let pulls = shown.settings.github.as_ref().map(pull_requests);
            return pull_request_badge(
                shown,
                pulls.as_ref(),
                &shown.items[place],
            )
            .map(|badge| {
                return format!(
                    "{} {}",
                    badge.button.unwrap().word,
                    badge.text
                );
            });
        };
        let open = Some("open #42".to_owned());
        assert_eq!(word(&snap, 0), open);
        assert_eq!(word(&snap, 2), None, "the main branch");
        snap.items[2].name = "origin/fix".to_owned();
        assert_eq!(
            word(&snap, 2),
            open,
            "a branch of the remote"
        );
        snap.items[2].name = "origin/feat/cart".to_owned();
        assert_eq!(
            word(&snap, 2),
            Some("create PR".to_owned())
        );
        snap.items[2].name = "fork/fix".to_owned();
        assert_eq!(
            word(&snap, 2),
            None,
            "a different remote"
        );
        snap.settings.upstreams.insert(
            branch_name("fix"),
            Upstream::new("origin/main"),
        );
        assert_eq!(
            word(&snap, 0),
            None,
            "it follows the main branch"
        );
        let mut gone = on_github();
        gone.items[0].divergence = None;
        assert_eq!(
            word(&gone, 0),
            None,
            "not on the server"
        );
        let item = &on_github().items[0];
        assert_eq!(
            pull_request_badge(&on_github(), None, item),
            None,
            "not read"
        );
        let other = pull_requests(&GitHubRepository::parse("github.com:bob/shop").unwrap());
        assert_eq!(
            pull_request_badge(&on_github(), Some(&other), item),
            None,
            "the numbers of a different repository"
        );
    }

    #[test]
    fn pull_request_shows_under_the_pointer_and_opens_its_page() {
        let mut window = window(on_github());
        let arrow = format!("{} 2", icons::AHEAD);
        let (name, before) = (
            window.center("fix"),
            window.rect(&arrow),
        );
        assert!(
            !window.has_text("#42"),
            "only under the pointer"
        );
        window.move_to(name);
        assert_eq!(
            window.rect(&arrow),
            before,
            "the arrow keeps its place"
        );
        let link = window.rect("#42");
        assert!(link.right() < before.left());
        window.move_to(link.center());
        assert!(window.has_text("open #42") && !window.has_text("#42"));
        window.click_at(link.center());
        let shop = GitHubRepository::parse(SHOP_URL).unwrap();
        let page = shop.page(RequestNumber::parse("42").unwrap());
        assert_eq!(
            window.state_mut().answers(),
            [ProjectAction::Browse(page)]
        );
        window.move_to(before.center());
        assert!(window.has_text(&format!("push {arrow}")) && window.has_text("#42"));
        window.move_to(window.center(MAIN_TITLE));
        assert!(!window.has_text("#42"));
    }

    /// The pull request of the branch `fix`.
    fn pull_requests(repository: &GitHubRepository) -> PullRequests {
        let text = "1\trefs/heads/fix\n1\trefs/pull/42/head";
        return PullRequests::parse(repository.clone(), text);
    }

    #[test]
    fn pull_shows_under_the_pointer_and_takes_the_clicks() {
        let mut snap = snapshot();
        snap.items[0].divergence = Some(Divergence { ahead: 0, behind: 5 });
        let mut window = window(snap);
        let badge = format!("{} 5", icons::BEHIND);
        let word = format!("pull {badge}");
        let (arrow, name) = (
            window.center(&badge),
            window.center("fix"),
        );
        assert!(
            !window.has_text(&word),
            "only under the pointer"
        );
        window.move_to(arrow);
        assert!(window.has_text(&word));
        assert!(!window.has_text(&badge), "one time");
        let pull = ProjectAction::Pull(PullOrder {
            branch: branch_name("fix"),
            rebase_onto: None,
        });
        // The second click must not switch the main worktree
        for click in ["first", "second"] {
            window.click_at(arrow);
            let actions = window.state_mut().answers();
            assert_eq!(actions, from_ref(&pull), "{click}");
        }
        window.move_to(name);
        assert!(!window.has_text(&word));
        window.click_at(name);
        let actions = window.state_mut().answers();
        assert!(
            matches!(
                actions.as_slice(),
                [ProjectAction::Show(_)]
            ),
            "{actions:?}"
        );
        window.press_button(arrow, egui::PointerButton::Secondary);
        assert!(!window.has_text("Rename…"), "no menu");
    }

    #[test]
    fn slot_hint_gives_the_changes_and_the_two_distances() {
        let mut spike = worktree("spike", false);
        spike.changes.staged = vec![ChangedFile {
            kind: ChangeKind::Modified,
            old_path: None,
            path: RepoFilePath::new("a"),
        }];
        spike.versus_main = Some(Divergence::default());
        let mut branch = item(
            "refs/heads/spike",
            ItemKind::Worktree,
            Some(1),
        );
        branch.divergence = Some(Divergence::default());
        let slot = Slot {
            item: Some(&branch),
            position: WorktreeIndex::new(1),
            worktree: &spike,
        };
        assert_eq!(
            slot_hint(&slot),
            "Worktree: /wt/spike\n1 file is not committed\nUp to date with its upstream\nOn the \
             commit of the main worktree"
        );
    }

    #[test]
    fn slot_shows_the_conflicts_in_place_of_the_other_badges() {
        let mut snap = commit_menu::tests::snapshot();
        let file = |kind: ChangeKind, name: &str| {
            return ChangedFile {
                kind,
                old_path: None,
                path: RepoFilePath::new(name),
            };
        };
        snap.worktrees[1].changes.unstaged = vec![
            file(
                ChangeKind::Conflicted { has_marks: false },
                "a",
            ),
            file(ChangeKind::Modified, "b"),
        ];
        let text = |shown: &RepoSnapshot| {
            let badges = branch_badges(shown, &parts(shown).slots[1]);
            assert!(badges.iter().all(|badge| return badge.is_warning));
            return badges.into_iter().map(|badge| return badge.text).collect::<Vec<_>>();
        };
        assert_eq!(
            text(&snap),
            [format!("{} 1", icons::CONFLICT)]
        );
        snap.worktrees[1].progress = Some(Progress {
            branch: None,
            commit: None,
            number: 2,
            onto: Some("shop".to_owned()),
            operation: Operation::Rebase,
            total: 3,
        });
        assert_eq!(
            text(&snap),
            [format!("{} 2 / 3", icons::CONFLICT)]
        );
        let hint = slot_hint(&parts(&snap).slots[1]);
        let lines = [
            "Rebase in progress: commit 2 of 3",
            "1 file is in conflict",
            "2 files are not committed",
        ];
        assert!(
            hint.contains(&lines.join("\n")),
            "{hint}"
        );
    }

    #[test]
    fn slot_title_of_a_linked_worktree_moves_and_the_main_one_stays() {
        let snap = snapshot();
        let mut window = window(snapshot());
        let mut drag_from = |title: &str| {
            let start = window.center(title);
            let end = start + egui::vec2(40.0, 4.0);
            window.drag(start, end);
            let is_marked = window.has_text(DRAGGED);
            let kind = drag::current(&window.ctx, &snap).map(|thing| return thing.kind.clone());
            window.release(end);
            return (kind, is_marked);
        };
        let spike = DragKind::Worktree(WorktreePath::new("/wt/spike"));
        assert_eq!(drag_from("spike"), (Some(spike), true));
        assert_eq!(drag_from(MAIN_TITLE), (None, false));
    }

    fn snapshot() -> RepoSnapshot {
        return RepoSnapshot {
            colors: Vec::new(),
            commits: Vec::new(),
            git_dir: GitFolder::new("/wt/main/.git"),
            graph: graph::Layout::default(),
            index: HashMap::new(),
            items: vec![
                item(
                    "refs/heads/fix",
                    ItemKind::LocalBranch,
                    None,
                ),
                item(
                    "refs/heads/main",
                    ItemKind::Worktree,
                    Some(0),
                ),
                item(
                    "refs/remotes/origin/main",
                    ItemKind::RemoteBranch,
                    None,
                ),
                item("/wt/spike", ItemKind::Worktree, Some(1)),
            ],
            name: "main".to_owned(),
            path: ProjectPath::new("/wt/main"),
            settings: Settings::default(),
            stashes: Vec::new(),
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: vec![
                worktree("main", false),
                worktree("spike", false),
                worktree("gone", true),
            ],
        };
    }

    #[test]
    fn stashes_show_their_files_with_a_click_and_go_into_a_worktree_with_a_drag() {
        let mut snap = snapshot();
        assert!(
            !window(snapshot()).has_text(STASHES_TITLE),
            "no stash"
        );
        snap.stashes = vec![stash("form")];
        let mut window = window(snap);
        assert!(window.has_text(STASHES_TITLE) && window.has_text("shop"));
        window.click_text("form");
        let shown = ProjectAction::Show(stash("form").oid);
        assert_eq!(window.state_mut().answers(), [shown]);
        let (start, end) = (
            window.center("form"),
            window.center("spike"),
        );
        window.drag(start, end);
        assert_eq!(
            window.rects("apply").len(),
            2,
            "each worktree"
        );
        assert!(window.has_text(DRAGGED));
        window.release(end);
        let folder = WorktreePath::new("/wt/spike");
        let applied = ProjectAction::Stash(Order::Apply(folder, stash("form")));
        assert_eq!(window.state_mut().answers(), [applied]);
    }

    #[test]
    fn the_grip_is_at_the_middle_of_the_letters() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for name in ["fix", "spike"] {
                let mut window = window(snapshot());
                window.set_pixels_per_point(scale);
                window.move_to(window.center(name));
                let (grip, letters) = (
                    window.grip().unwrap(),
                    window.rect(name),
                );
                let above = (grip.top() - letters.top()) * scale;
                let below = (letters.bottom() - grip.bottom()) * scale;
                assert!(
                    (-1.1..2.6).contains(&above) && below > -0.6,
                    "{name} {scale}: {above} {below}"
                );
            }
        }
    }

    #[test]
    fn the_titles_start_over_the_dots_and_the_names_have_one_column() {
        let mut snap = snapshot();
        snap.items[3] = item(
            "refs/heads/topic",
            ItemKind::Worktree,
            Some(1),
        );
        snap.items[3].name = "topic".to_owned();
        let window = window(snap);
        let lefts = |texts: &[&str]| {
            return window
                .painted()
                .iter()
                .filter(|found| return texts.contains(&found.text.as_str()))
                .map(|found| return found.rect.left())
                .collect::<Vec<_>>();
        };
        let mut starts = lefts(&[MAIN_TITLE, "spike", BRANCHES_TITLE]);
        assert_eq!(starts.len(), 3);
        for clipped in &window.output().shapes {
            #[expect(clippy::wildcard_enum_match_arm, reason = "only a dot is a circle")]
            match &clipped.shape {
                egui::Shape::Circle(dot) => starts.push(dot.center.x - dot.radius),
                _ => {}
            }
        }
        let names = lefts(&["fix", "main", "topic"]);
        assert!(
            starts.len() == 5 && names.len() == 4,
            "{starts:?} {names:?}"
        );
        for (column, wanted) in [
            (starts, TITLE_LEFT),
            (names, TITLE_LEFT + MARK_W),
        ] {
            // A letter does not start at the very left of its place
            assert!(
                column.iter().all(|x| return (x - wanted).abs() < 1.5),
                "{column:?}"
            );
        }
    }

    #[test]
    fn title_name_stops_before_the_name_of_the_drop() {
        let long = "a-worktree-with-a-name-that-is-very-long-for-a-sidebar";
        let mut snap = snapshot();
        snap.worktrees[1].path = WorktreePath::new(format!("/wt/{long}"));
        let payload = drag::Dragged {
            holders: Vec::new(),
            kind: DragKind::Branch(ref_name("refs/heads/fix")),
            project: snap.path.clone(),
        };
        let mut window = narrow(snap);
        egui::DragAndDrop::set_payload(&window.ctx, payload);
        window.run();
        let rects = |start: &str| {
            return window
                .painted()
                .iter()
                .filter(|found| return found.text.starts_with(start))
                .map(|found| return found.rect)
                .collect::<Vec<_>>();
        };
        let (name, label) = (rects("a-work")[0], rects("switch")[1]);
        assert!(
            name.right() < label.left(),
            "{} {}",
            name.right(),
            label.left()
        );
    }

    #[test]
    fn title_of_the_branches_moves_to_change_the_url_of_origin() {
        let mut snap = snapshot();
        snap.settings.remotes = vec![remote_name(ORIGIN)];
        let mut drawn = snapshot();
        drawn.settings.remotes.clone_from(&snap.settings.remotes);
        let mut window = window(drawn);
        let origin = window.center(BRANCHES_TITLE);
        window.move_to(origin);
        assert!(!window.has_text("edit url"), "no word");
        let fills = |shown: &Harness<'_, Tested<RepoSnapshot, ProjectAction>>| {
            return shown
                .output()
                .shapes
                .iter()
                .filter(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Rect(back) if back.fill.a() > 0)
                        && clipped.shape.visual_bounding_rect().contains(origin);
                })
                .count();
        };
        assert_eq!(
            fills(&window),
            0,
            "a click does nothing"
        );
        window.drag_at(origin);
        window.run();
        let pressed = drag::current(&window.ctx, &snap);
        assert!(pressed.is_none(), "a press is no drag");
        window.move_to(origin + egui::vec2(40.0, 40.0));
        let kind = drag::current(&window.ctx, &snap).map(|thing| return thing.kind.clone());
        assert_eq!(kind, Some(DragKind::Origin));
        assert!(window.has_text(DRAGGED));
        assert_eq!(
            fills(&window),
            0,
            "only the pointer shows the drag"
        );
    }

    fn window(snap: RepoSnapshot) -> Harness<'static, Tested<RepoSnapshot, ProjectAction>> {
        return show(WINDOW, snap, |ui, shown| {
            let pulls = shown.settings.github.as_ref().map(pull_requests);
            return project_items(ui, shown, pulls.as_ref());
        });
    }

    fn worktree(
        name: &str,
        prunable: bool,
    ) -> WorktreeInfo {
        return WorktreeInfo {
            branch: None,
            changes: WorktreeStatus::default(),
            head: None,
            locked: false,
            name: WorktreeName::new(name.to_owned()),
            path: WorktreePath::new(format!("/wt/{name}")),
            prunable,
            progress: None,
            versus_main: None,
        };
    }
}
