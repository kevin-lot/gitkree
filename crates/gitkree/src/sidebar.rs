//! The items of the open project in the sidebar: a section for each worktree with its branch, then one for the
//! local branches that no worktree has, then one for each remote. A line separates them.

use std::collections::BTreeMap;
use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::layers::ShapeIdx;
use eframe::egui::{
    self,
    Color32,
    CursorIcon,
    RichText,
};
use git2::Oid;
use gitkree_core::git::{
    self,
    Divergence,
    Item,
    ItemKind,
    LOCAL_PREFIX,
    RepoSnapshot,
    WorktreeInfo,
};
use gitkree_exit::OrNone as _;

use crate::dialog::Topic;
use crate::drag::{
    self,
    DragKind,
    Offer,
};
use crate::graph_view::branch_color;
use crate::icons;
use crate::rebase_dialog::{
    commits_text,
    short_name,
};
use crate::theme;

/// The remote whose section comes first.
pub(crate) const ORIGIN: &str = "origin";

/// The color of the word of a badge under the pointer, such as "pull".
const ACTION_COLOR: Color32 = theme::BLUE;
/// The size of the text of a badge.
const BADGE_FONT: f32 = 12.0;
/// The space between two badges, and between the name and the first one.
const BADGE_GAP: f32 = theme::SMALL;
/// The width of the place of a dot, and of the space after it.
const DOT_PLACE_W: f32 = theme::MEDIUM;
const DOT_R: f32 = 4.0;
/// The word on the right of the thing that the user drags.
const DRAGGED: &str = "dragged";
/// The space on the right of a row.
const END_GAP: f32 = theme::SMALL;
/// The color of the word of a force push: it replaces commits.
const FORCE_COLOR: Color32 = theme::AMBER;
/// The width of the place of an icon, and of the space after it.
const ICON_PLACE_W: f32 = theme::LARGE;
/// The height of a row of an item.
const ITEM_ROW_H: f32 = theme::ROW_H;
/// The size of the text of a name.
const NAME_FONT: f32 = 13.0;
/// The space before the icon or the dot of a row.
const NAME_LEFT: f32 = theme::SMALL;
/// The title of the local branches that no worktree has. The other ones are in their worktree.
const SHELF_TITLE: &str = "local branches";
/// How strong the background of a drop target is under the pointer.
const TARGET_STRENGTH: f32 = 0.3;

/// What the user asks for with a branch or a worktree of the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ItemAction {
    /// Open a dialog for the branch or the worktree.
    Open(Topic),
    /// Apply commits on a local branch, the oldest first: its short name.
    Pick(Vec<Oid>, String),
    /// Forget the worktrees whose folder is missing.
    Prune,
    /// Bring the new commits of the upstream of a branch.
    Pull(PullOrder),
    /// Send the new commits of a branch to its upstream: its short name.
    Push(String),
    /// Show its last commit.
    Show(Oid),
    /// Switch the main worktree to the branch: its full name.
    Switch(String),
    /// Switch a worktree to a branch: the folder of the worktree, and the full name of the branch.
    SwitchIn(PathBuf, String),
}

/// The pull of a local branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PullOrder {
    /// The short name of the branch.
    pub branch: String,
    /// The full name of its upstream, when the branch has commits of its own: a rebase onto it.
    pub rebase_onto: Option<String>,
}

/// The parts of a name such as `origin/feat/x`.
pub(crate) struct RemoteParts<'name> {
    /// The name of the branch on the remote.
    pub branch: &'name str,
    pub remote: &'name str,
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
    text: String,
}

impl Badge {
    /// Under the pointer, the word of the button comes first.
    fn look(&self, visuals: &egui::Visuals, is_hovered: bool, color: Color32) -> BadgeLook {
        return self
            .button
            .as_ref()
            .filter(|_| return is_hovered)
            .map_or_else(
                || {
                    return BadgeLook {
                        color,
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
        return Self { button: None, text };
    }
}

/// What a click on a badge does.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BadgeButton {
    action: ItemAction,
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
    /// The remotes that have a branch, `origin` first.
    remotes: Vec<Remote<'snap>>,
    /// The local branches that no worktree has.
    shelf: Vec<&'snap Item>,
    /// The worktrees whose folder exists, the main one first.
    slots: Vec<Slot<'snap>>,
}

/// A remote and its branches.
struct Remote<'snap> {
    branches: Vec<&'snap Item>,
    /// Such as `origin`.
    name: &'snap str,
}

/// The badges that a row shows, and the color of their texts.
struct RowBadges {
    badges: Vec<Badge>,
    color: Color32,
}

struct RowColors {
    icon: Color32,
    name: Color32,
}

/// How a row looks.
struct RowLook {
    /// On the right, such as "↑ 2" and "↓ 5".
    badges: Vec<Badge>,
    /// The color of the branch in the graph. None for a row without a branch.
    dot: Option<Color32>,
    /// The space between the start of the place of the dot and the name.
    dot_w: f32,
    /// None for a branch: the title of the section has the icon.
    icon: Option<&'static str>,
    /// A worktree without a branch: its icon and its name have the warning color.
    is_warning: bool,
    name: String,
}

/// A row on the screen, and what a click on one of its badges asks for.
struct RowResponse {
    action: Option<ItemAction>,
    row: egui::Response,
}

/// A worktree, and the item of its HEAD: its branch, or the worktree without a branch.
struct Slot<'snap> {
    /// None when the HEAD has no commit.
    item: Option<&'snap Item>,
    /// The position of the worktree in the snapshot: 0 is the main worktree.
    position: usize,
    worktree: &'snap WorktreeInfo,
}

/// The badge of the title of a slot.
struct TitleButton {
    /// What a click on it asks for.
    action: Option<ItemAction>,
    /// The width that the title leaves for it.
    width: f32,
}

/// The width that shows each row of a project without a cut.
pub(crate) fn content_width(ui: &egui::Ui, snap: &RepoSnapshot) -> f32 {
    let parts = parts(snap);
    let slots = parts
        .slots
        .iter()
        .map(|slot| return slot_width(ui, snap, slot));
    let shelf = parts.shelf.iter().map(|item| {
        let row = row_width(ui, &shelf_look(ui.visuals(), snap, item));
        return row.max(title_width(ui, Some(icons::LOCAL_BRANCH), SHELF_TITLE));
    });
    let remotes = parts.remotes.iter().map(|remote| {
        return remote
            .branches
            .iter()
            .map(|item| return row_width(ui, &remote_look(ui.visuals(), snap, item)))
            .fold(
                title_width(ui, Some(icons::REMOTE_BRANCH), remote.name),
                f32::max,
            );
    });
    let widest = slots.chain(shelf).chain(remotes).fold(0.0, f32::max);
    let border = project_frame(ui.visuals()).total_margin().sum().x;
    return widest + border + section_frame().total_margin().sum().x;
}

/// The name of the folder of a path, or the full path when it has none.
pub(crate) fn folder_name(path: &Path) -> String {
    return path.file_name().map_or_else(
        || return path.display().to_string(),
        |name| return name.to_string_lossy().into_owned(),
    );
}

/// The color of an item: the color of the branch of its last commit. An item on the main branch
/// has none.
pub(crate) fn item_color(
    visuals: &egui::Visuals,
    snap: &RepoSnapshot,
    item: &Item,
) -> Option<Color32> {
    let commit = snap.commit(item.tip).or_none()?;
    return snap
        .color(commit)
        .map(|slot| return branch_color(visuals, slot));
}

/// The frame of the open project: from its name to its last remote.
pub(crate) fn project_frame(visuals: &egui::Visuals) -> egui::Frame {
    return egui::Frame::new()
        .fill(visuals.window_fill)
        .stroke(visuals.widgets.noninteractive.bg_stroke);
}

/// Shows the worktrees, the local branches and the remote branches of a project, each item in the color
/// of its branch in the graph. A click asks to show the last commit of the item. A double-click on a
/// branch asks for a switch, except on the branch of the main worktree.
pub(crate) fn project_items(ui: &mut egui::Ui, snap: &RepoSnapshot) -> Option<ItemAction> {
    let parts = parts(snap);
    let mut action = None;
    for slot in &parts.slots {
        let found = section(ui, |part| return slot_content(part, snap, slot));
        action = found.or(action);
    }
    if !parts.shelf.is_empty() {
        let found = section(ui, |part| return shelf_content(part, snap, &parts.shelf));
        action = found.or(action);
    }
    for remote in &parts.remotes {
        let found = section(ui, |part| return remote_content(part, snap, remote));
        action = found.or(action);
    }
    return action;
}

/// Divides a name such as `origin/feat/x`. The name of a remote can have a `/`: the longest one wins. The branch of a deleted remote has the text before its first `/`.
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
                remote,
            });
        })
        .max_by_key(|parts| return parts.remote.len())
        .unwrap_or_else(|| {
            let (remote, branch) = full.split_once('/').unwrap_or(("", full));
            return RemoteParts { branch, remote };
        });
}

/// Shows a part of the open project, with a line above it.
pub(crate) fn section<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let line = ui.max_rect().x_range();
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let shown = section_frame().show(ui, |part| {
        // The height of the rows makes the space between them
        part.spacing_mut().item_spacing.y = 0.0;
        return content(part);
    });
    ui.painter().hline(line, shown.response.rect.top(), stroke);
    return shown.inner;
}

/// The button over a badge that has one. `right` is the end of the text of the badge.
fn badge_button(
    ui: &egui::Ui,
    row: &egui::Response,
    badge: &Badge,
    right: f32,
) -> Option<egui::Response> {
    let asked = badge.button.as_ref().or_none()?;
    let half = BADGE_GAP / 2.0;
    let left = right - text_width(ui, &badge.text, BADGE_FONT) - half;
    let rect = row
        .rect
        .with_min_x(left)
        .with_max_x(row.rect.right().min(right + half));
    // The icon and not the word: the button stays the same after its click
    let id = row.id.with(badge.text.chars().next());
    let button = ui.interact(rect, id, egui::Sense::click());
    return Some(
        button
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(&asked.hint),
    );
}

/// The texts on the right of the branch of a worktree: its changes, then its distance to its upstream.
fn branch_badges(snap: &RepoSnapshot, slot: &Slot<'_>) -> Vec<Badge> {
    let distance = slot
        .item
        .map_or_default(|item| return divergence_badges(snap, item));
    return changes_badge(slot.worktree)
        .into_iter()
        .chain(distance)
        .collect();
}

/// Draws the row of a branch, or of a detached HEAD, and gives what the user asks for with it. The user can
/// drag a branch, and drop a thing on it.
fn branch_row(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    item: &Item,
    look: &RowLook,
    hint: &str,
) -> Option<ItemAction> {
    let dragged = drag::current(ui.ctx(), snap);
    let offer = dragged
        .as_ref()
        .and_then(|thing| return drag::branch_offer(item, thing));
    let kind = dragged.as_ref().map(|thing| return &thing.kind);
    let state = row_drag(item, kind, offer.as_ref());
    let shown = item_row(ui, look, &state);
    let response = shown.row.on_hover_text(hint);
    // A detached HEAD has no branch to drag
    if item.key.starts_with("refs/") {
        drag::start(&response, snap, DragKind::Branch(item.key.clone()));
    }
    return drag::accept(&response, offer)
        .or(shown.action)
        .or_else(|| return item_action(&response, item));
}

/// The badge of the files of a worktree that are not committed. No file gives no badge.
fn changes_badge(worktree: &WorktreeInfo) -> Option<Badge> {
    let count = changes_count(worktree);
    return (count > 0).then(|| return Badge::text(format!("{} {count}", icons::CHANGES)));
}

/// The number of files of a worktree that are not committed. A file that is staged and changed again
/// counts one time.
fn changes_count(worktree: &WorktreeInfo) -> usize {
    let changes = &worktree.changes;
    let mut paths: Vec<&Path> = changes
        .staged
        .iter()
        .chain(&changes.unstaged)
        .map(|file| return file.path.as_path())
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
        count => return Some(format!("{count} files are not committed")),
    }
}

/// The badges of the distance of a branch, such as "↑ 2" and "↓ 5". A count of zero gives no badge.
fn divergence_badges(snap: &RepoSnapshot, item: &Item) -> Vec<Badge> {
    let distance = item.divergence.unwrap_or_default();
    let push = push_button(snap, item);
    let pull = pull_order(snap, item).map(|order| {
        return BadgeButton {
            color: ACTION_COLOR,
            hint: pull_hint(&order),
            word: "pull",
            action: ItemAction::Pull(order),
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

/// The color of the dot of an item. An item on the main branch is gray, as in the graph.
fn dot_color(visuals: &egui::Visuals, snap: &RepoSnapshot, item: &Item) -> Color32 {
    return item_color(visuals, snap, item).unwrap_or_else(|| return visuals.weak_text_color());
}

/// Tells if the user drags this thing of the project now.
fn is_dragged(ui: &egui::Ui, snap: &RepoSnapshot, kind: &DragKind) -> bool {
    return drag::current(ui.ctx(), snap).is_some_and(|thing| return thing.kind == *kind);
}

/// What a click or a double-click on a row asks for. The double-click wins.
fn item_action(response: &egui::Response, item: &Item) -> Option<ItemAction> {
    let is_switch =
        response.double_clicked() && item.worktree != Some(0) && item.key.starts_with("refs/");
    let switch = is_switch.then(|| return ItemAction::Switch(item.key.clone()));
    let show = response
        .clicked()
        .then(|| return ItemAction::Show(item.tip));
    return switch.or(show);
}

/// Draws one row: the icon, the dot of the branch, the name, and the badges on the right. The name stops before the badges. During
/// a drag, the name of the drop takes the place of the badges. Under the pointer, "↓ 5" becomes "pull ↓ 5".
fn item_row(ui: &mut egui::Ui, look: &RowLook, state: &RowDrag) -> RowResponse {
    let size = egui::vec2(ui.available_width(), ITEM_ROW_H);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    match row_fill(visuals, state, &response) {
        None => {}
        Some(fill) => {
            painter.rect_filled(rect, theme::RADIUS, fill);
        }
    }
    let is_marked = response.hovered() || matches!(state, RowDrag::Moved);
    let RowColors {
        icon: icon_color,
        name: text_color,
    } = row_colors(visuals, look, is_marked);
    let middle = rect.center().y;
    painter.text(
        egui::pos2(rect.left() + NAME_LEFT, middle),
        egui::Align2::LEFT_CENTER,
        look.icon.unwrap_or_default(),
        egui::FontId::proportional(16.0),
        icon_color,
    );
    match look.dot {
        None => {}
        Some(color) => {
            let start = name_left(look) - look.dot_w;
            // At the start of its place, or under the middle of the icon of the line above it
            let center = start + DOT_R + (look.dot_w - DOT_PLACE_W) / 2.0;
            painter.circle_filled(egui::pos2(rect.left() + center, middle), DOT_R, color);
        }
    }
    let mut right = rect.right() - END_GAP;
    // The buttons keep their place when a word shows: the pointer can go from one to the other
    let mut button_end = right;
    let mut action = None;
    let RowBadges {
        badges,
        color: badge_color,
    } = row_badges(visuals, look, state);
    for badge in badges.iter().rev() {
        let button = badge_button(ui, &response, badge, button_end);
        button_end -= text_width(ui, &badge.text, BADGE_FONT) + BADGE_GAP;
        let is_hovered = button.as_ref().is_some_and(|found| return found.hovered());
        let BadgeLook { color, text } = badge.look(visuals, is_hovered, badge_color);
        let shown = painter.text(
            egui::pos2(right, middle),
            egui::Align2::RIGHT_CENTER,
            text,
            egui::FontId::proportional(BADGE_FONT),
            color,
        );
        right = shown.left() - BADGE_GAP;
        match button {
            Some(found) if found.clicked() => {
                action = badge
                    .button
                    .as_ref()
                    .map(|asked| return asked.action.clone());
            }
            None | Some(_) => {}
        }
    }
    // egui puts the text on a whole pixel: it can end a little after its width
    ui.painter_at(rect.with_max_x(right + 2.0)).text(
        egui::pos2(rect.left() + name_left(look), middle),
        egui::Align2::LEFT_CENTER,
        &look.name,
        egui::FontId::proportional(NAME_FONT),
        text_color,
    );
    return RowResponse {
        action,
        row: response.on_hover_cursor(CursorIcon::PointingHand),
    };
}

/// The number of the linked worktrees whose folder is missing: they have no slot.
fn missing_count(snap: &RepoSnapshot) -> usize {
    return snap
        .worktrees
        .iter()
        .filter(|worktree| return worktree.prunable)
        .count();
}

/// The space before the name of a row.
const fn name_left(look: &RowLook) -> f32 {
    if look.icon.is_some() {
        return NAME_LEFT + ICON_PLACE_W + look.dot_w;
    }
    return NAME_LEFT + look.dot_w;
}

/// Draws the title of `origin`. The user can drag it, to change its URL.
fn origin_title(ui: &mut egui::Ui, snap: &RepoSnapshot) {
    let back = ui.painter().add(egui::Shape::Noop);
    let title = section_title(ui, icons::REMOTE_BRANCH, ORIGIN);
    let hint = "Drag it to change its URL".to_owned();
    title_drag(ui, snap, DragKind::Origin, hint, title, back);
}

/// Puts the items of a project in their parts. A worktree whose folder is missing has no slot.
fn parts(snap: &RepoSnapshot) -> Parts<'_> {
    let slots = snap
        .worktrees
        .iter()
        .enumerate()
        .filter(|(_, worktree)| return !worktree.prunable)
        .map(|(position, worktree)| {
            return Slot {
                item: snap
                    .items
                    .iter()
                    .find(|item| return item.worktree == Some(position)),
                position,
                worktree,
            };
        })
        .collect();
    let is_free =
        |item: &&Item| return item.worktree.is_none() && item.key.starts_with(LOCAL_PREFIX);
    return Parts {
        remotes: remotes(snap),
        shelf: snap.items.iter().filter(is_free).collect(),
        slots,
    };
}

/// The badge that forgets the worktrees whose folder is missing.
fn prune_badge(missing: usize) -> Option<Badge> {
    return (missing > 0).then(|| {
        return Badge {
            button: Some(BadgeButton {
                action: ItemAction::Prune,
                color: ACTION_COLOR,
                hint: format!("Forget the worktrees whose folder is missing: {missing}"),
                word: "",
            }),
            text: format!("prune {missing}"),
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
                short_name(onto)
            );
        },
    );
}

/// The pull of a local branch, when its upstream has commits that it does not have.
fn pull_order(snap: &RepoSnapshot, item: &Item) -> Option<PullOrder> {
    let branch = item.key.strip_prefix(LOCAL_PREFIX).or_none()?;
    let divergence = item
        .divergence
        .filter(|distance| return distance.behind > 0)
        .or_none()?;
    if divergence.ahead == 0 {
        return Some(PullOrder {
            branch: branch.to_owned(),
            rebase_onto: None,
        });
    }
    let upstream = snap.settings.upstreams.get(branch).or_none()?;
    let onto = snap
        .items
        .iter()
        .find(|other| return other.key.starts_with("refs/") && other.name == *upstream)
        .or_none()?;
    return Some(PullOrder {
        branch: branch.to_owned(),
        rebase_onto: Some(onto.key.clone()),
    });
}

/// The button of the commits to push. With commits to pull too, it pulls first, or replaces the commits
/// that a rebase wrote again.
fn push_button(snap: &RepoSnapshot, item: &Item) -> Option<BadgeButton> {
    let branch = item.key.strip_prefix(LOCAL_PREFIX).or_none()?;
    let distance = item
        .divergence
        .filter(|found| return found.ahead > 0)
        .or_none()?;
    if item.is_rewritten {
        return Some(BadgeButton {
            action: ItemAction::Open(Topic::ForcePush(branch.to_owned())),
            color: FORCE_COLOR,
            hint: "The pushed commits were written again: replace them, after a confirmation"
                .to_owned(),
            word: "force push…",
        });
    }
    if distance.behind == 0 {
        return Some(BadgeButton {
            action: ItemAction::Push(branch.to_owned()),
            color: ACTION_COLOR,
            hint: "Push the commits to the upstream of the branch".to_owned(),
            word: "push",
        });
    }
    let order = pull_order(snap, item).or_none()?;
    return Some(BadgeButton {
        color: ACTION_COLOR,
        hint: format!("The upstream has new commits. {}", pull_hint(&order)),
        word: "pull first",
        action: ItemAction::Pull(order),
    });
}

/// The inside of the section of a remote: its name, then its branches.
fn remote_content(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    remote: &Remote<'_>,
) -> Option<ItemAction> {
    match remote.name {
        ORIGIN => origin_title(ui, snap),
        name => {
            section_title(ui, icons::REMOTE_BRANCH, name);
        }
    }
    let mut action = None;
    for branch in &remote.branches {
        action = remote_row(ui, snap, branch).or_else(|| return action.take());
    }
    return action;
}

/// How a remote branch looks. Its name does not have the remote: the title of the section gives it.
fn remote_look(visuals: &egui::Visuals, snap: &RepoSnapshot, item: &Item) -> RowLook {
    let name = remote_parts(snap, &item.name).branch;
    return RowLook {
        badges: Vec::new(),
        dot: Some(dot_color(visuals, snap, item)),
        dot_w: ICON_PLACE_W,
        icon: None,
        is_warning: false,
        name: name.to_owned(),
    };
}

/// Draws a remote branch.
fn remote_row(ui: &mut egui::Ui, snap: &RepoSnapshot, item: &Item) -> Option<ItemAction> {
    let hint = format!("{}: {}", icons::item_hint(item.kind), item.name);
    return branch_row(
        ui,
        snap,
        item,
        &remote_look(ui.visuals(), snap, item),
        &hint,
    );
}

/// The remotes that have a branch: `origin`, then the others by name. `origin` is there also without a branch:
/// the drag of its title changes its URL.
fn remotes(snap: &RepoSnapshot) -> Vec<Remote<'_>> {
    let mut found: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
    if snap
        .settings
        .remotes
        .iter()
        .any(|remote| return remote == ORIGIN)
    {
        found.insert(ORIGIN, Vec::new());
    }
    for item in &snap.items {
        if item.kind == ItemKind::RemoteBranch {
            let name = remote_parts(snap, &item.name).remote;
            found.entry(name).or_default().push(item);
        }
    }
    let origin = found.remove_entry(ORIGIN);
    return origin
        .into_iter()
        .chain(found)
        .map(|(name, branches)| return Remote { branches, name })
        .collect();
}

fn row_badges(visuals: &egui::Visuals, look: &RowLook, state: &RowDrag) -> RowBadges {
    match state {
        RowDrag::Idle => {
            return RowBadges {
                badges: look.badges.clone(),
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

/// The row under the pointer stands out.
fn row_colors(visuals: &egui::Visuals, look: &RowLook, is_marked: bool) -> RowColors {
    if look.is_warning {
        return RowColors {
            icon: visuals.warn_fg_color,
            name: visuals.warn_fg_color,
        };
    }
    let weak = visuals.weak_text_color();
    if is_marked {
        return RowColors {
            icon: weak,
            name: visuals.text_color(),
        };
    }
    return RowColors {
        icon: weak,
        name: weak,
    };
}

/// What the row of an item does during the drag of a thing.
fn row_drag(item: &Item, dragged: Option<&DragKind>, offer: Option<&Offer>) -> RowDrag {
    let is_moved = matches!(dragged, Some(DragKind::Branch(full)) if *full == item.key);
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
    response: &egui::Response,
) -> Option<Color32> {
    let hovered = visuals.widgets.hovered.weak_bg_fill;
    match state {
        RowDrag::Idle => return response.hovered().then_some(hovered),
        RowDrag::Moved => return Some(hovered),
        RowDrag::Target(_, color) => {
            return response
                .contains_pointer()
                .then(|| return color.gamma_multiply(TARGET_STRENGTH));
        }
    }
}

/// The width that a row needs for its name and its badges.
fn row_width(ui: &egui::Ui, look: &RowLook) -> f32 {
    let badges: f32 = look
        .badges
        .iter()
        .map(|badge| return text_width(ui, &badge.text, BADGE_FONT) + BADGE_GAP)
        .sum();
    return name_left(look) + text_width(ui, &look.name, NAME_FONT) + badges + END_GAP;
}

fn section_frame() -> egui::Frame {
    return egui::Frame::new().inner_margin(theme::SECTION_MARGIN);
}

/// The first line of a section of branches: its icon, then its name. Gives its place.
fn section_title(ui: &mut egui::Ui, icon: &str, name: &str) -> egui::Rect {
    let title = ui.horizontal(|line| {
        line.set_max_width(line.available_width() - END_GAP);
        title_name(line, Some(icon), name);
    });
    return title.response.rect;
}

/// The inside of the section of the local branches that no worktree has.
fn shelf_content(ui: &mut egui::Ui, snap: &RepoSnapshot, items: &[&Item]) -> Option<ItemAction> {
    section_title(ui, icons::LOCAL_BRANCH, SHELF_TITLE);
    let mut action = None;
    for item in items {
        action = shelf_row(ui, snap, item).or_else(|| return action.take());
    }
    return action;
}

/// How a local branch that no worktree has looks.
fn shelf_look(visuals: &egui::Visuals, snap: &RepoSnapshot, item: &Item) -> RowLook {
    return RowLook {
        badges: divergence_badges(snap, item),
        dot: Some(dot_color(visuals, snap, item)),
        dot_w: ICON_PLACE_W,
        icon: None,
        is_warning: false,
        name: item.name.clone(),
    };
}

/// Draws a local branch that no worktree has.
fn shelf_row(ui: &mut egui::Ui, snap: &RepoSnapshot, item: &Item) -> Option<ItemAction> {
    let kind = icons::item_hint(ItemKind::LocalBranch);
    let hint = item.divergence.map_or_else(
        || return kind.to_owned(),
        |divergence| return format!("{kind}\n{}", divergence_hint(divergence)),
    );
    return branch_row(ui, snap, item, &shelf_look(ui.visuals(), snap, item), &hint);
}

/// The badge at the end of the title of a slot: the main worktree tells that worktrees are missing.
fn slot_badge(snap: &RepoSnapshot, slot: &Slot<'_>) -> Option<Badge> {
    return (slot.position == 0)
        .then(|| return prune_badge(missing_count(snap)))
        .flatten();
}

/// The inside of the section of a worktree: its folder with its badge, then its branch. A drop on the folder switches the
/// worktree, and the drag of the folder of a linked worktree removes it.
fn slot_content(ui: &mut egui::Ui, snap: &RepoSnapshot, slot: &Slot<'_>) -> Option<ItemAction> {
    let worktree = slot.worktree;
    // Under the name: the background of a drop
    let back = ui.painter().add(egui::Shape::Noop);
    let offer = drag::current(ui.ctx(), snap).and_then(|dragged| {
        return drag::worktree_offer(snap, &worktree.path, &dragged.kind);
    });
    let folder = worktree.path.display().to_string();
    // Only the main worktree has no drag: nothing removes it
    let kind = (slot.position != 0).then(|| return DragKind::Worktree(worktree.path.clone()));
    let is_moved = kind
        .as_ref()
        .is_some_and(|kind| return is_dragged(ui, snap, kind));
    let button = title_button(ui, &folder, slot_badge(snap, slot));
    let label = offer.as_ref().map(|found| return found.label);
    let end = title_end(
        ui,
        label.or_else(|| return is_moved.then_some(DRAGGED)),
        button.width,
    );
    let title = ui.horizontal(|line| {
        // The width comes first: it puts the next widget at the start of the line
        line.set_max_width(line.available_width() - end);
        title_name(line, slot_icon(slot), &folder_name(&worktree.path)).on_hover_text(&folder);
    });
    match kind {
        None => {}
        Some(kind) => {
            let hint = format!("{folder}\nDrag it to remove the worktree");
            title_drag(ui, snap, kind, hint, title.response.rect, back);
        }
    }
    let dropped = title_drop(ui, &worktree.path, offer, title.response.rect, back);
    return slot_item(ui, snap, slot).or(button.action).or(dropped);
}

/// The tooltip of the item of a slot: the folder, the changes, the distance to the upstream, then the
/// distance to the main worktree.
fn slot_hint(slot: &Slot<'_>) -> String {
    let upstream = slot
        .item
        .and_then(|item| return item.divergence)
        .map(divergence_hint);
    let lines: Vec<String> = [
        Some(format!("Worktree: {}", slot.worktree.path.display())),
        changes_hint(slot.worktree),
        upstream,
        slot.worktree.versus_main.map(versus_main_hint),
    ]
    .into_iter()
    .flatten()
    .collect();
    return lines.join("\n");
}

/// The icon of the title of a slot: the main worktree has none.
fn slot_icon(slot: &Slot<'_>) -> Option<&'static str> {
    return (slot.position != 0).then_some(icons::LINKED_WORKTREE);
}

/// Draws the item of a slot, and gives what the user asks for with it.
fn slot_item(ui: &mut egui::Ui, snap: &RepoSnapshot, slot: &Slot<'_>) -> Option<ItemAction> {
    let look = slot_look(ui.visuals(), snap, slot);
    let hint = slot_hint(slot);
    match slot.item {
        None => {
            item_row(ui, &look, &RowDrag::Idle).row.on_hover_text(hint);
            return None;
        }
        Some(item) => return branch_row(ui, snap, item, &look, &hint),
    }
}

/// How the item of a slot looks: its branch, "detached at <id>" in the warning color, or "no commit".
fn slot_look(visuals: &egui::Visuals, snap: &RepoSnapshot, slot: &Slot<'_>) -> RowLook {
    let badges = branch_badges(snap, slot);
    // Under the icon of a linked worktree: the branch is under the name of its folder
    let dot_w = slot_icon(slot).map_or(DOT_PLACE_W, |_| return ICON_PLACE_W);
    match slot.item {
        None => {
            return RowLook {
                badges,
                dot: None,
                dot_w,
                icon: None,
                is_warning: false,
                name: "no commit".to_owned(),
            };
        }
        Some(item) if item.key.starts_with(LOCAL_PREFIX) => {
            return RowLook {
                badges,
                dot: Some(dot_color(visuals, snap, item)),
                dot_w,
                icon: None,
                is_warning: false,
                name: item.name.clone(),
            };
        }
        Some(item) => {
            return RowLook {
                badges,
                dot: None,
                dot_w: 0.0,
                icon: Some(icons::DETACHED),
                is_warning: true,
                name: format!("detached at {}", git::short_id(item.tip)),
            };
        }
    }
}

/// The width that the section of a worktree needs for its title and for its branch.
fn slot_width(ui: &egui::Ui, snap: &RepoSnapshot, slot: &Slot<'_>) -> f32 {
    let name = folder_name(&slot.worktree.path);
    let button = slot_badge(snap, slot).map_or(0.0, |badge| {
        return text_width(ui, &badge.text, BADGE_FONT) + BADGE_GAP;
    });
    let title = title_width(ui, slot_icon(slot), &name) + button;
    let branch = row_width(ui, &slot_look(ui.visuals(), snap, slot));
    return title.max(branch);
}

/// The width of a text on one line.
fn text_width(ui: &egui::Ui, text: &str, size: f32) -> f32 {
    let font = egui::FontId::proportional(size);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    return galley.size().x;
}

/// Draws a badge at the end of the next line.
fn title_button(ui: &egui::Ui, key: &str, badge: Option<Badge>) -> TitleButton {
    let badge = match badge {
        // The name of a drop takes its place
        Some(badge) if !egui::DragAndDrop::has_any_payload(ui.ctx()) => badge,
        None | Some(_) => {
            return TitleButton {
                action: None,
                width: END_GAP,
            };
        }
    };
    let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    let rect = egui::Rect::from_min_size(ui.cursor().min, size);
    let id = ui.scope_id().with(("title_button", key));
    let line = ui.interact(rect, id, egui::Sense::hover());
    let right = rect.right() - END_GAP;
    let button = badge_button(ui, &line, &badge, right);
    let is_hovered = button.as_ref().is_some_and(|found| return found.hovered());
    let BadgeLook { color, text } =
        badge.look(ui.visuals(), is_hovered, ui.visuals().weak_text_color());
    let shown = ui.painter().text(
        egui::pos2(right, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        text,
        egui::FontId::proportional(BADGE_FONT),
        color,
    );
    let action = button
        .filter(egui::Response::clicked)
        .and(badge.button)
        .map(|asked| return asked.action);
    return TitleButton {
        action,
        width: rect.right() - shown.left() + BADGE_GAP,
    };
}

/// Lets the user drag the title of a section. It has a background under the pointer and during its drag. `back` is the
/// shape of this background, under the name.
fn title_drag(
    ui: &egui::Ui,
    snap: &RepoSnapshot,
    kind: DragKind,
    hint: String,
    title: egui::Rect,
    back: ShapeIdx,
) {
    // The full width of the section, as the rows
    let rect = title.with_max_x(ui.max_rect().right());
    let id = ui.scope_id().with(("title_drag", &kind));
    let is_moved = is_dragged(ui, snap, &kind);
    // With the click, a drag waits for a move: a press alone does not show the button
    let response = ui
        .interact(rect, id, egui::Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::Grab)
        .on_hover_text(hint);
    drag::start(&response, snap, kind);
    if !is_moved && !response.hovered() {
        return;
    }
    let fill = ui.visuals().widgets.hovered.weak_bg_fill;
    let shape = egui::Shape::rect_filled(rect, theme::RADIUS, fill);
    ui.painter().set(back, shape);
    if is_moved {
        ui.painter().text(
            egui::pos2(rect.right() - END_GAP, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            DRAGGED,
            egui::FontId::proportional(BADGE_FONT),
            ui.visuals().weak_text_color(),
        );
    }
}

/// Shows what a drop on the title of a slot does, and gives its action after the drop. `back` is the shape
/// of its background.
fn title_drop(
    ui: &egui::Ui,
    folder: &Path,
    offer: Option<Offer>,
    title: egui::Rect,
    back: ShapeIdx,
) -> Option<ItemAction> {
    let offer = offer.or_none()?;
    // The full width of the section, as the rows
    let rect = title.with_max_x(ui.max_rect().right());
    let response = ui.interact(
        rect,
        ui.scope_id().with(("title", folder)),
        egui::Sense::hover(),
    );
    if response.contains_pointer() {
        let fill = offer.color.gamma_multiply(TARGET_STRENGTH);
        let shape = egui::Shape::rect_filled(rect, theme::RADIUS, fill);
        ui.painter().set(back, shape);
    }
    ui.painter().text(
        egui::pos2(rect.right() - END_GAP, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        offer.label,
        egui::FontId::proportional(BADGE_FONT),
        theme::ink(ui.visuals(), offer.color),
    );
    return drag::accept(&response, Some(offer));
}

/// The width that the title of a slot leaves at its end: for the text of a drag, or for its badge.
fn title_end(ui: &egui::Ui, label: Option<&str>, button_w: f32) -> f32 {
    return label.map_or(button_w, |shown| {
        return text_width(ui, shown, BADGE_FONT) + END_GAP + BADGE_GAP;
    });
}

/// Draws the title of a section: its icon, then its name.
fn title_name(line: &mut egui::Ui, icon: Option<&str>, name: &str) -> egui::Response {
    line.add_space(NAME_LEFT);
    match icon {
        None => {}
        Some(icon) => {
            let shown = line.label(RichText::new(icon).weak());
            // The name is over the ones of the branches: the space between two widgets is already there
            let used = shown.rect.width() + line.spacing().item_spacing.x;
            line.add_space(ICON_PLACE_W - used);
        }
    }
    let label = egui::Label::new(theme::strong(name))
        .sense(egui::Sense::click())
        .truncate();
    return line.add(label);
}

/// The width that the title of a section needs.
fn title_width(ui: &egui::Ui, icon: Option<&str>, name: &str) -> f32 {
    let body = egui::TextStyle::Body.resolve(ui.style()).size;
    let icon_w = icon.map_or(0.0, |_| return ICON_PLACE_W);
    return NAME_LEFT + icon_w + text_width(ui, name, body) + END_GAP;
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
    use std::collections::HashMap;

    use eframe::epaint::ClippedShape;
    use gitkree_core::changes::{
        ChangeKind,
        ChangedFile,
        WorktreeStatus,
    };
    use gitkree_core::graph;
    use gitkree_core::settings::Settings;

    use super::*;

    #[test]
    fn a_branch_dropped_on_a_worktree_or_on_a_branch() {
        let snap = snapshot();
        let ctx = theme::tests::context();
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut action = None;
            let mut output = ctx.run_ui(input, |ui| action = project_items(ui, &snap));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            let shapes = output.shapes.clone();
            return (action, shapes);
        };
        // From the top, "main" is a worktree, its branch, then the branch of origin
        let places = |shapes: &[ClippedShape], wanted: &str| {
            return shapes
                .iter()
                .filter(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == wanted);
                })
                .map(|clipped| return clipped.shape.visual_bounding_rect().center())
                .collect::<Vec<_>>();
        };
        let button = |pos: egui::Pos2, pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        let (_, rest) = frame(Vec::new());
        let (fix, spike) = (places(&rest, "fix")[0], places(&rest, "spike")[0]);
        let mains = places(&rest, "main");
        let (folder, main, remote) = (mains[0], mains[1], mains[2]);
        let drag_to = |start: egui::Pos2, end: egui::Pos2| {
            frame(vec![egui::Event::PointerMoved(start), button(start, true)]);
            let moved = start + egui::vec2(0.0, 20.0);
            frame(vec![egui::Event::PointerMoved(moved)]);
            frame(vec![egui::Event::PointerMoved(end)]);
            let (_, shown) = frame(Vec::new());
            let labels = ["switch", "rebase onto", "dragged"]
                .map(|label| return places(&shown, label).len());
            let (action, _) = frame(vec![button(end, false)]);
            return (action, labels);
        };
        let rebase = |branch: &str, onto: &str| {
            return Some(ItemAction::Open(Topic::Rebase {
                branch: branch.to_owned(),
                onto: onto.to_owned(),
            }));
        };
        let switch = |to: &str| {
            let full = "refs/heads/fix".to_owned();
            return Some(ItemAction::SwitchIn(PathBuf::from(to), full));
        };
        let of_fix = [2, 2, 1];
        assert_eq!(drag_to(fix, spike), (switch("/wt/spike"), of_fix));
        assert_eq!(drag_to(fix, folder), (switch("/wt/main"), of_fix));
        assert_eq!(
            drag_to(fix, main),
            (rebase("fix", "refs/heads/main"), of_fix)
        );
        assert_eq!(
            drag_to(fix, remote),
            (rebase("fix", "refs/remotes/origin/main"), of_fix)
        );
        // A worktree has main: no switch, and a branch of origin cannot be rebased
        assert_eq!(
            drag_to(main, fix),
            (rebase("main", "refs/heads/fix"), [0, 2, 1])
        );
        assert_eq!(drag_to(main, spike), (None, [0, 2, 1]));
        assert_eq!(drag_to(remote, fix), (None, [0, 0, 1]));
        assert_eq!(drag_to(fix, fix).0, None, "on itself");
    }

    #[test]
    fn changes_count_each_file_one_time() {
        let file = |path: &str| {
            return ChangedFile {
                kind: ChangeKind::Modified,
                old_path: None,
                path: PathBuf::from(path),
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
        let mut snap = snapshot();
        let ctx = theme::tests::context();
        let width = |shown: &RepoSnapshot| {
            let mut found = 0.0;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                found = content_width(ui, shown);
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return found;
        };
        let short = width(&snap);
        snap.items[2].name = "origin/a-branch-with-a-name-that-is-very-long".to_owned();
        assert!(width(&snap) > short, "a remote branch counts");
    }

    #[test]
    fn content_width_shows_the_longest_name_without_a_cut() {
        let long = "a-branch-with-a-name-that-is-very-long-for-a-sidebar";
        // The branch at 0 has counts, and the one at 2 has none
        for position in [0, 2] {
            let mut snap = snapshot();
            snap.items[0].divergence = Some(Divergence {
                ahead: 12,
                behind: 3,
            });
            snap.items[position].name = long.to_owned();
            let ctx = theme::tests::context();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let width = content_width(ui, &snap);
                ui.allocate_ui(egui::vec2(width, 600.0), |list| {
                    project_items(list, &snap);
                });
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            let row = output
                .shapes
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == long);
                })
                .unwrap();
            let right = row.shape.visual_bounding_rect().right();
            assert!(
                right <= row.clip_rect.right(),
                "{right} {}",
                row.clip_rect.right()
            );
        }
    }

    #[test]
    fn distance_hints_give_the_two_counts() {
        let of = |ahead: usize, behind: usize| return Divergence { ahead, behind };
        assert_eq!(
            divergence_hint(of(1, 5)),
            "1 commit to push, 5 commits to pull"
        );
        assert_eq!(divergence_hint(of(0, 0)), "Up to date with its upstream");
        assert_eq!(
            versus_main_hint(of(1, 2)),
            "1 commit that the main worktree does not have, 2 commits of the main worktree that it \
             does not have"
        );
    }

    #[test]
    fn divergence_badges_have_a_button_for_each_case() {
        let mut snap = snapshot();
        snap.settings
            .upstreams
            .insert("fix".to_owned(), "origin/main".to_owned());
        let mut badges = |ahead: usize, behind: usize, is_rewritten: bool| {
            snap.items[0].divergence = Some(Divergence { ahead, behind });
            snap.items[0].is_rewritten = is_rewritten;
            return divergence_badges(&snap, &snap.items[0])
                .into_iter()
                .map(|badge| {
                    let button = badge.button.unwrap();
                    return (format!("{} {}", button.word, badge.text), button.action);
                })
                .collect::<Vec<_>>();
        };
        let (up, down) = (icons::AHEAD, icons::BEHIND);
        let pull = |rebase_onto: Option<&str>| {
            return ItemAction::Pull(PullOrder {
                branch: "fix".to_owned(),
                rebase_onto: rebase_onto.map(str::to_owned),
            });
        };
        let rebase = pull(Some("refs/remotes/origin/main"));
        assert_eq!(badges(0, 0, false), [], "up to date");
        let push = ItemAction::Push("fix".to_owned());
        assert_eq!(badges(2, 0, false), [(format!("push {up} 2"), push)]);
        assert_eq!(
            badges(0, 5, false),
            [(format!("pull {down} 5"), pull(None))]
        );
        assert_eq!(
            badges(2, 5, false),
            [
                (format!("pull first {up} 2"), rebase.clone()),
                (format!("pull {down} 5"), rebase.clone()),
            ]
        );
        let force = ItemAction::Open(Topic::ForcePush("fix".to_owned()));
        assert_eq!(
            badges(2, 5, true),
            [
                (format!("force push… {up} 2"), force),
                (format!("pull {down} 5"), rebase),
            ]
        );
    }

    fn item(key: &str, kind: ItemKind, worktree: Option<usize>) -> Item {
        return Item {
            divergence: None,
            is_rewritten: false,
            key: key.to_owned(),
            kind,
            name: item_name(key).to_owned(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
            worktree,
        };
    }

    fn item_name(key: &str) -> &str {
        return key
            .strip_prefix(LOCAL_PREFIX)
            .or_else(|| return key.strip_prefix("refs/remotes/"))
            .unwrap_or(key);
    }

    #[test]
    fn parts_give_a_slot_to_each_worktree_and_the_free_branches_to_the_shelf() {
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
            .map(|slot| return (slot.position, slot.item.map(|held| return held.key.clone())))
            .collect();
        assert_eq!(
            slots,
            [
                (0, Some("refs/heads/main".to_owned())),
                (1, Some("worktree:/wt/spike".to_owned())),
            ],
            "a missing worktree has no slot"
        );
        assert_eq!(
            keys(&found.shelf),
            ["refs/heads/fix"],
            "a branch of a worktree is only in its slot"
        );
        assert_eq!(found.remotes.len(), 1);
        assert_eq!(found.remotes[0].name, "origin");
        assert_eq!(
            keys(&found.remotes[0].branches),
            ["refs/remotes/origin/main"]
        );
    }

    #[test]
    fn project_items_show_the_changes_and_the_distance_to_the_upstream() {
        let mut snap = snapshot();
        snap.items[1].divergence = Some(Divergence {
            ahead: 3,
            behind: 4,
        });
        snap.worktrees[1].versus_main = Some(Divergence {
            ahead: 1,
            behind: 2,
        });
        snap.worktrees[1].branch = Some("detached HEAD".to_owned());
        snap.worktrees[1].changes.unstaged = vec![ChangedFile {
            kind: ChangeKind::Modified,
            old_path: None,
            path: PathBuf::from("a"),
        }];
        snap.worktrees.push(worktree("empty", false));
        let ctx = theme::tests::context();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            project_items(ui, &snap);
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        let count = |wanted: &str| {
            return output
                .shapes
                .iter()
                .filter(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == wanted);
                })
                .count();
        };
        let id = git::short_id(Oid::from_bytes(&[1; 20]).unwrap());
        for (wanted, times) in [
            (format!("{} 3", icons::AHEAD), 1),
            (format!("{} 4", icons::BEHIND), 1),
            (format!("{} 1", icons::AHEAD), 0),
            (format!("{} 1", icons::CHANGES), 1),
            (format!("detached at {id}"), 1),
            ("no commit".to_owned(), 1),
            (icons::LINKED_WORKTREE.to_owned(), 2),
            (icons::LOCAL_BRANCH.to_owned(), 1),
            (icons::REMOTE_BRANCH.to_owned(), 1),
            ("origin/main".to_owned(), 0),
        ] {
            assert_eq!(count(&wanted), times, "{wanted}");
        }
    }

    #[test]
    fn pull_order_asks_for_a_rebase_only_with_commits_of_its_own() {
        let mut snap = snapshot();
        let main = Some("origin/main".to_owned());
        snap.settings.upstreams = main
            .map(|upstream| return ("fix".to_owned(), upstream))
            .into_iter()
            .collect();
        let mut order = |ahead: usize, behind: usize| {
            snap.items[0].divergence = Some(Divergence { ahead, behind });
            return pull_order(&snap, &snap.items[0]).map(|found| return found.rebase_onto);
        };
        assert_eq!(order(2, 0), None, "nothing to pull");
        assert_eq!(order(0, 5), Some(None));
        let upstream = "refs/remotes/origin/main".to_owned();
        assert_eq!(order(2, 5), Some(Some(upstream)));
        assert_eq!(pull_order(&snap, &snap.items[2]), None, "a remote branch");
    }

    #[test]
    fn pull_shows_under_the_pointer_and_takes_the_clicks() {
        let mut snap = snapshot();
        snap.items[0].divergence = Some(Divergence {
            ahead: 0,
            behind: 5,
        });
        let ctx = theme::tests::context();
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut action = None;
            let mut output = ctx.run_ui(input, |ui| action = project_items(ui, &snap));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return (action, output.shapes.clone());
        };
        let place = |shapes: &[ClippedShape], wanted: &str| {
            return shapes
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == wanted);
                })
                .map(|clipped| return clipped.shape.visual_bounding_rect().center());
        };
        let button = |pos: egui::Pos2, pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        let badge = format!("{} 5", icons::BEHIND);
        let word = format!("pull {badge}");
        let (_, rest) = frame(Vec::new());
        let (arrow, name) = (place(&rest, &badge).unwrap(), place(&rest, "fix").unwrap());
        assert_eq!(place(&rest, &word), None, "only under the pointer");
        frame(vec![egui::Event::PointerMoved(arrow)]);
        let (_, hovered) = frame(Vec::new());
        assert!(place(&hovered, &word).is_some());
        assert_eq!(place(&hovered, &badge), None, "one time");
        let pull = ItemAction::Pull(PullOrder {
            branch: "fix".to_owned(),
            rebase_onto: None,
        });
        // The second click must not switch the main worktree
        for click in ["first", "second"] {
            frame(vec![button(arrow, true)]);
            let (action, _) = frame(vec![button(arrow, false)]);
            assert_eq!(action.as_ref(), Some(&pull), "{click}");
        }
        frame(vec![egui::Event::PointerMoved(name)]);
        let (_, left) = frame(Vec::new());
        assert_eq!(place(&left, &word), None);
        frame(vec![button(name, true)]);
        let (action, _) = frame(vec![button(name, false)]);
        assert!(matches!(action, Some(ItemAction::Show(_))), "{action:?}");
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(arrow),
                egui::Event::PointerButton {
                    button: egui::PointerButton::Secondary,
                    modifiers: egui::Modifiers::NONE,
                    pos: arrow,
                    pressed,
                },
            ]);
        }
        frame(Vec::new());
        let (_, shapes) = frame(Vec::new());
        assert!(place(&shapes, "Rename…").is_none(), "no menu");
    }

    #[test]
    fn remotes_give_a_section_to_each_remote_with_a_branch_and_to_origin() {
        let mut snap = snapshot();
        snap.settings.remotes = ["empty", "fork", "origin", "team/shop"]
            .map(str::to_owned)
            .to_vec();
        snap.items = [
            "deleted/dev",
            "fork/feat/cart",
            "origin/dev",
            "origin/feat/cart",
            "team/shop/dev",
        ]
        .map(|name| {
            return item(
                &format!("refs/remotes/{name}"),
                ItemKind::RemoteBranch,
                None,
            );
        })
        .to_vec();
        let found: Vec<_> = remotes(&snap)
            .iter()
            .map(|remote| {
                let names = remote
                    .branches
                    .iter()
                    .map(|branch| return remote_look(&egui::Visuals::dark(), &snap, branch).name)
                    .collect();
                return (remote.name, names);
            })
            .collect();
        let names = |all: &[&str]| {
            return all
                .iter()
                .map(|&name| return name.to_owned())
                .collect::<Vec<_>>();
        };
        assert_eq!(
            found,
            [
                ("origin", names(&["dev", "feat/cart"])),
                ("deleted", names(&["dev"])),
                ("fork", names(&["feat/cart"])),
                ("team/shop", names(&["dev"])),
            ]
        );
        snap.items.clear();
        let alone = remotes(&snap);
        assert_eq!(alone.len(), 1, "origin without a branch");
        assert_eq!(alone[0].name, ORIGIN);
    }

    #[test]
    fn slot_content_aligns_the_name_with_its_branch() {
        let mut snap = snapshot();
        snap.items[3] = item("refs/heads/topic", ItemKind::Worktree, Some(1));
        snap.items[3].name = "topic".to_owned();
        let ctx = theme::tests::context();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            project_items(ui, &snap);
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        let left = |wanted: &str| {
            let found = output
                .shapes
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == wanted);
                })
                .unwrap();
            return found.shape.visual_bounding_rect().left();
        };
        let gap = left("spike") - left("topic");
        assert!(gap.abs() < 3.0, "{gap}");
    }

    #[test]
    fn slot_hint_gives_the_changes_and_the_two_distances() {
        let mut spike = worktree("spike", false);
        spike.changes.staged = vec![ChangedFile {
            kind: ChangeKind::Modified,
            old_path: None,
            path: PathBuf::from("a"),
        }];
        spike.versus_main = Some(Divergence::default());
        let mut branch = item("refs/heads/spike", ItemKind::Worktree, Some(1));
        branch.divergence = Some(Divergence::default());
        let slot = Slot {
            item: Some(&branch),
            position: 1,
            worktree: &spike,
        };
        assert_eq!(
            slot_hint(&slot),
            "Worktree: /wt/spike\n1 file is not committed\nUp to date with its upstream\nOn the \
             commit of the main worktree"
        );
    }

    #[test]
    fn slot_title_of_a_linked_worktree_moves_and_the_main_one_stays() {
        let snap = snapshot();
        let ctx = theme::tests::context();
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                project_items(ui, &snap);
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return output.shapes.clone();
        };
        // The first one: the name of a folder is over the name of its branch
        let place = |wanted: &str| {
            return frame(Vec::new())
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == wanted);
                })
                .map(|clipped| return clipped.shape.visual_bounding_rect().center());
        };
        let drag_from = |pos: egui::Pos2| {
            let button = |pressed| {
                return egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                    pos,
                    pressed,
                };
            };
            frame(vec![egui::Event::PointerMoved(pos)]);
            frame(vec![button(true)]);
            frame(vec![egui::Event::PointerMoved(pos + egui::vec2(40.0, 4.0))]);
            let is_marked = place(DRAGGED).is_some();
            let kind = drag::current(&ctx, &snap).map(|thing| return thing.kind.clone());
            frame(vec![button(false)]);
            return (kind, is_marked);
        };
        let spike = DragKind::Worktree(PathBuf::from("/wt/spike"));
        assert_eq!(drag_from(place("spike").unwrap()), (Some(spike), true));
        assert_eq!(drag_from(place("main").unwrap()), (None, false));
    }

    fn snapshot() -> RepoSnapshot {
        return RepoSnapshot {
            colors: Vec::new(),
            commits: Vec::new(),
            git_dir: PathBuf::from("/wt/main/.git"),
            graph: graph::Layout::default(),
            index: HashMap::new(),
            items: vec![
                item("refs/heads/fix", ItemKind::LocalBranch, None),
                item("refs/heads/main", ItemKind::Worktree, Some(0)),
                item("refs/remotes/origin/main", ItemKind::RemoteBranch, None),
                item("worktree:/wt/spike", ItemKind::Worktree, Some(1)),
            ],
            name: "main".to_owned(),
            path: PathBuf::from("/wt/main"),
            settings: Settings::default(),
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
    fn title_name_stops_before_the_name_of_the_drop() {
        let long = "a-worktree-with-a-name-that-is-very-long-for-a-sidebar";
        let mut snap = snapshot();
        snap.worktrees[1].path = PathBuf::from(format!("/wt/{long}"));
        let ctx = theme::tests::context();
        let kind = DragKind::Branch("refs/heads/fix".to_owned());
        egui::DragAndDrop::set_payload(
            &ctx,
            drag::Dragged {
                holders: Vec::new(),
                kind,
                project: snap.path.clone(),
            },
        );
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let width = content_width(ui, &snap);
            ui.allocate_ui(egui::vec2(width, 600.0), |list| {
                project_items(list, &snap);
            });
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        let rects = |start: &str| {
            return output
                .shapes
                .iter()
                .filter(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text().starts_with(start));
                })
                .map(|clipped| return clipped.shape.visual_bounding_rect())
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
    fn title_of_the_main_worktree_prunes_and_the_one_of_origin_moves() {
        let snap = snapshot();
        let ctx = theme::tests::context();
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut action = None;
            let mut output = ctx.run_ui(input, |ui| action = project_items(ui, &snap));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return (action, output.shapes.clone());
        };
        let place = |shapes: &[ClippedShape], wanted: &str| {
            return shapes
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == wanted);
                })
                .map(|clipped| return clipped.shape.visual_bounding_rect().center());
        };
        let click = |pos: egui::Pos2| {
            let button = |pressed| {
                return egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                    pos,
                    pressed,
                };
            };
            frame(vec![egui::Event::PointerMoved(pos)]);
            frame(vec![button(true)]);
            return frame(vec![button(false)]).0;
        };
        let (_, rest) = frame(Vec::new());
        let prune = place(&rest, "prune 1").unwrap();
        assert_eq!(click(prune), Some(ItemAction::Prune));
        let origin = place(&rest, ORIGIN).unwrap();
        frame(vec![egui::Event::PointerMoved(origin)]);
        assert_eq!(place(&frame(Vec::new()).1, "edit url"), None, "no word");
        frame(vec![egui::Event::PointerButton {
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
            pos: origin,
            pressed: true,
        }]);
        frame(Vec::new());
        assert!(drag::current(&ctx, &snap).is_none(), "a press is no drag");
        frame(vec![egui::Event::PointerMoved(
            origin + egui::vec2(40.0, 40.0),
        )]);
        let (_, moved) = frame(Vec::new());
        let kind = drag::current(&ctx, &snap).map(|thing| return thing.kind.clone());
        assert_eq!(kind, Some(DragKind::Origin));
        assert!(place(&moved, DRAGGED).is_some());
    }

    fn worktree(name: &str, prunable: bool) -> WorktreeInfo {
        return WorktreeInfo {
            branch: None,
            changes: WorktreeStatus::default(),
            head: None,
            locked: false,
            name: name.to_owned(),
            path: PathBuf::from(format!("/wt/{name}")),
            prunable,
            versus_main: None,
        };
    }
}
