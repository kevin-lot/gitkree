//! The items of a project in the sidebar: a slot for each worktree with its branch, then the shelf of
//! the local branches, then the remote branches. A worktree has one branch, and a branch is in one
//! worktree: a branch in a slot has the worktree icon on the shelf.

use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::{
    self,
    Color32,
    CursorIcon,
    Margin,
    RichText,
    Stroke,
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

use crate::dialog::{
    self,
    Topic,
};
use crate::graph_view::{
    branch_color,
    color_slot,
};
use crate::icons;
use crate::rebase_dialog::commits_text;

/// The size of the text of a badge.
const BADGE_FONT: f32 = 12.0;
/// The space between the border of a card and its content.
const CARD_MARGIN: i8 = 4;
/// The space on the right of a row.
const END_GAP: f32 = 10.0;
/// The height of a row of an item.
const ITEM_ROW_H: f32 = 28.0;
/// The size of the text of a name.
const NAME_FONT: f32 = 14.0;
/// The space before the name of a row: the icon is in it.
const NAME_LEFT: f32 = 36.0;

/// What the user drags to a slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DragKind {
    /// A free branch: its full name.
    Branch(String),
    /// A commit of the graph.
    Commit(Oid),
    /// The branch of a slot: its short name.
    Slot(String),
}

/// A thing that the user drags, and its project: it goes only into a slot of its project.
pub(crate) struct Dragged {
    pub kind: DragKind,
    pub project: PathBuf,
}

/// What the user asks for with a branch or a worktree of the sidebar.
pub(crate) enum ItemAction {
    /// Create a worktree for the branch: its full name.
    AddWorktree(String),
    /// Fetch `origin`.
    Fetch,
    /// Move the branch of the main worktree forward to a branch: its short name.
    Land(String),
    /// Open a dialog for the branch or the worktree.
    Open(Topic),
    /// Apply a commit on a local branch: its short name.
    Pick(Oid, String),
    /// Forget the worktrees whose folder is missing.
    Prune,
    /// Show its last commit.
    Show(Oid),
    /// Switch the main worktree to the branch: its full name.
    Switch(String),
    /// Switch a worktree to a branch: the folder of the worktree, and the full name of the branch.
    SwitchIn(PathBuf, String),
}

/// The items of a project, in the order of the screen.
struct Parts<'snap> {
    /// The remote branches.
    remote: Vec<&'snap Item>,
    /// The local branches: the free ones, and the ones that a worktree has.
    shelf: Vec<&'snap Item>,
    /// The worktrees whose folder exists, the main one first.
    slots: Vec<Slot<'snap>>,
}

/// How a row looks.
struct RowLook {
    /// The text on the right, such as "↑2 ↓5".
    badge: Option<String>,
    /// The color of the icon and of the name. None gives the colors of the text.
    color: Option<Color32>,
    /// None for a branch that is not checked out.
    icon: Option<&'static str>,
    name: String,
}

/// A worktree, and the item of its HEAD: its branch, or the worktree without a branch.
struct Slot<'snap> {
    /// None when the HEAD has no commit.
    item: Option<&'snap Item>,
    /// The position of the worktree in the snapshot: 0 is the main worktree.
    position: usize,
    worktree: &'snap WorktreeInfo,
}

/// The width that shows each row of a project without a cut.
pub(crate) fn content_width(ui: &egui::Ui, snap: &RepoSnapshot) -> f32 {
    let parts = parts(snap);
    let slots = parts
        .slots
        .iter()
        .map(|slot| return slot_width(ui, snap, slot));
    let shelf = parts
        .shelf
        .iter()
        .map(|item| return row_width(ui, &shelf_look(ui.visuals(), snap, item)));
    let remote = parts
        .remote
        .iter()
        .map(|item| return row_width(ui, &remote_look(snap, item)));
    return slots.chain(shelf).chain(remote).fold(0.0, f32::max);
}

/// Starts the drag of a thing of a project.
pub(crate) fn drag(response: &egui::Response, kind: DragKind, project: &Path) {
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

/// The color of an item: the color of the branch of its last commit. An item on the main branch
/// has none.
pub(crate) fn item_color(snap: &RepoSnapshot, item: &Item) -> Option<Color32> {
    let commit = snap
        .index
        .get(&item.tip)
        .and_then(|&position| return snap.commits.get(position))
        .or_none()?;
    let owner = commit
        .owner
        .and_then(|owner| return snap.items.get(owner))
        .or_none()?;
    return Some(branch_color(color_slot(&owner.name)));
}

/// Shows the slots, the shelf and the remote branches of a project, each item in the color of its
/// branch in the graph. A click asks to show the last commit of the item. A double-click on a branch
/// asks for a switch: the branch of the main worktree and a worktree without a branch give none.
pub(crate) fn project_items(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    is_fetching: bool,
) -> Option<ItemAction> {
    let parts = parts(snap);
    let mut action = None;
    // The rows almost touch: their backgrounds make the space between them
    ui.spacing_mut().item_spacing.y = 2.0;
    for slot in &parts.slots {
        let found = slot_card(ui, snap, slot);
        action = found.or(action);
        ui.add_space(4.0);
    }
    action = new_slot_zone(ui, snap).or(action);
    if !parts.shelf.is_empty() {
        section_title(ui, "Branches");
    }
    for item in &parts.shelf {
        let found = shelf_row(ui, snap, item);
        action = found.or(action);
    }
    // Also without a remote branch: the first fetch brings them
    if !parts.remote.is_empty() || snap.settings.origin.is_some() {
        action = remote_title(ui, snap, is_fetching).or(action);
    }
    for item in &parts.remote {
        let response =
            item_row(ui, &remote_look(snap, item)).on_hover_text(icons::item_hint(item.kind));
        drag(&response, DragKind::Branch(item.key.clone()), &snap.path);
        let found = item_action(&response, item);
        action = found.or(action);
    }
    return action;
}

/// The color of the changes of a worktree: the warning color when it has some.
fn changes_color(visuals: &egui::Visuals, text: &str) -> Color32 {
    if text == "clean" {
        return visuals.weak_text_color();
    }
    return visuals.warn_fg_color;
}

/// The number of files of a worktree that are not committed, or "clean". A file that is staged and
/// changed again counts one time.
fn changes_text(worktree: &WorktreeInfo) -> String {
    let changes = &worktree.changes;
    let mut paths: Vec<&Path> = changes
        .staged
        .iter()
        .chain(&changes.unstaged)
        .map(|file| return file.path.as_path())
        .collect();
    paths.sort_unstable();
    paths.dedup();
    match paths.len() {
        0 => return "clean".to_owned(),
        1 => return "1 change".to_owned(),
        count => return format!("{count} changes"),
    }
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

/// The badge of a distance, such as "↑2 ↓5". No distance gives no badge.
fn divergence_text(divergence: Divergence) -> Option<String> {
    let parts: Vec<String> = [
        (icons::AHEAD, divergence.ahead),
        (icons::BEHIND, divergence.behind),
    ]
    .into_iter()
    .filter(|(_, count)| return *count > 0)
    .map(|(icon, count)| return format!("{icon}{count}"))
    .collect();
    return (!parts.is_empty()).then(|| return parts.join(" "));
}

/// What is dragged now, when it is of this project.
fn dragged_here(ctx: &egui::Context, snap: &RepoSnapshot) -> Option<DragKind> {
    let dragged = egui::DragAndDrop::payload::<Dragged>(ctx).or_none()?;
    return (dragged.project == snap.path).then(|| return dragged.kind.clone());
}

/// What a drop on a slot asks for: a branch goes in the slot, a commit goes on its branch, and the
/// branch of a different slot is rebased on its branch.
fn drop_action(slot: &Slot<'_>, kind: &DragKind) -> Option<ItemAction> {
    let branch = slot.worktree.branch.as_deref();
    match kind {
        DragKind::Branch(full) => {
            return Some(ItemAction::SwitchIn(
                slot.worktree.path.clone(),
                full.clone(),
            ));
        }
        DragKind::Commit(oid) => {
            return branch.map(|branch| return ItemAction::Pick(*oid, branch.to_owned()));
        }
        DragKind::Slot(dragged) => {
            let onto = branch.filter(|onto| return onto != dragged).or_none()?;
            return Some(ItemAction::Open(Topic::Rebase {
                branch: dragged.clone(),
                onto: Some(format!("{LOCAL_PREFIX}{onto}")),
            }));
        }
    }
}

/// The name of the folder of a path, or the full path when it has none.
fn folder_name(path: &Path) -> String {
    return path.file_name().map_or_else(
        || return path.display().to_string(),
        |name| return name.to_string_lossy().into_owned(),
    );
}

/// The worktree where a local branch is checked out.
fn holder<'snap>(snap: &'snap RepoSnapshot, item: &Item) -> Option<&'snap WorktreeInfo> {
    let position = item.worktree.or_none()?;
    return snap.worktrees.get(position);
}

/// What a click, a double-click or the menu of a row asks for. The menu wins, then the double-click.
fn item_action(response: &egui::Response, item: &Item) -> Option<ItemAction> {
    let is_switch =
        response.double_clicked() && item.worktree != Some(0) && item.key.starts_with("refs/");
    let switch = is_switch.then(|| return ItemAction::Switch(item.key.clone()));
    let show = response
        .clicked()
        .then(|| return ItemAction::Show(item.tip));
    return menu_action(response, item).or(switch).or(show);
}

/// Draws one row: the icon, the name, and the badge on the right. The name stops before the badge.
fn item_row(ui: &mut egui::Ui, look: &RowLook) -> egui::Response {
    let size = egui::vec2(ui.available_width(), ITEM_ROW_H);
    // A drag of a free branch puts it in a slot
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    if response.hovered() {
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(6),
            visuals.widgets.hovered.weak_bg_fill,
        );
    }
    let (icon_color, text_color) = look.color.map_or_else(
        || return (visuals.weak_text_color(), visuals.text_color()),
        |color| return (color, color),
    );
    let middle = rect.center().y;
    // The names stay aligned, also without an icon
    painter.text(
        egui::pos2(rect.left() + 12.0, middle),
        egui::Align2::LEFT_CENTER,
        look.icon.unwrap_or_default(),
        egui::FontId::proportional(16.0),
        icon_color,
    );
    let name_right = look.badge.as_ref().map_or_else(
        || return rect.right(),
        |text| {
            let badge = painter.text(
                egui::pos2(rect.right() - END_GAP, middle),
                egui::Align2::RIGHT_CENTER,
                text,
                egui::FontId::proportional(BADGE_FONT),
                visuals.weak_text_color(),
            );
            return badge.left() - 8.0;
        },
    );
    ui.painter_at(rect.with_max_x(name_right)).text(
        egui::pos2(rect.left() + NAME_LEFT, middle),
        egui::Align2::LEFT_CENTER,
        &look.name,
        egui::FontId::proportional(NAME_FONT),
        text_color,
    );
    return response.on_hover_cursor(CursorIcon::PointingHand);
}

/// Why "Land in main" is off: the main branch has commits of its own, or all the commits already.
fn land_hint(divergence: Divergence, main: &str) -> String {
    if divergence.behind > 0 {
        return format!(
            "{main} has {} that this branch does not have: rebase on {main} first",
            commits_text(divergence.behind)
        );
    }
    return format!("{main} has all the commits of this branch");
}

/// The dialog that the user chooses in the menu of a local branch.
fn menu_action(response: &egui::Response, item: &Item) -> Option<ItemAction> {
    let branch = item.key.strip_prefix(LOCAL_PREFIX).or_none()?;
    let mut action = None;
    response.context_menu(|menu| {
        action = dialog::branch_menu(menu, branch).map(ItemAction::Open);
        // A branch of a worktree cannot be in a second one
        if item.worktree.is_none() && menu.button("New worktree").clicked() {
            menu.close();
            action = Some(ItemAction::AddWorktree(item.key.clone()));
        }
    });
    return action;
}

/// The number of the linked worktrees whose folder is missing: they have no slot.
fn missing_count(snap: &RepoSnapshot) -> usize {
    return snap
        .worktrees
        .iter()
        .filter(|worktree| return worktree.prunable)
        .count();
}

/// The space under the slots, during the drag of a branch: a drop there creates a worktree for it.
fn new_slot_zone(ui: &mut egui::Ui, snap: &RepoSnapshot) -> Option<ItemAction> {
    // Only a free branch can make a worktree
    if !matches!(dragged_here(ui.ctx(), snap), Some(DragKind::Branch(_))) {
        return None;
    }
    let frame = egui::Frame::new()
        .corner_radius(8)
        .inner_margin(Margin::same(10));
    let (_, dropped) = ui.dnd_drop_zone::<Dragged, _>(frame, |zone| {
        zone.set_width(zone.available_width());
        zone.label(RichText::new("Drop here: new worktree").weak());
    });
    ui.add_space(4.0);
    let dropped = dropped.or_none()?;
    match &dropped.kind {
        DragKind::Branch(full) => return Some(ItemAction::AddWorktree(full.clone())),
        DragKind::Commit(_) | DragKind::Slot(_) => return None,
    }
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
    let is_local = |item: &&Item| return item.key.starts_with(LOCAL_PREFIX);
    return Parts {
        remote: snap
            .items
            .iter()
            .filter(|item| return item.kind == ItemKind::RemoteBranch)
            .collect(),
        shelf: snap.items.iter().filter(is_local).collect(),
        slots,
    };
}

/// How a remote branch looks.
fn remote_look(snap: &RepoSnapshot, item: &Item) -> RowLook {
    return RowLook {
        badge: None,
        color: item_color(snap, item),
        icon: Some(icons::REMOTE_BRANCH),
        name: item.name.clone(),
    };
}

/// The title of the remote branches, with the button that fetches `origin`. A spinner replaces the
/// button during a fetch.
fn remote_title(ui: &mut egui::Ui, snap: &RepoSnapshot, is_fetching: bool) -> Option<ItemAction> {
    ui.add_space(6.0);
    let mut action = None;
    ui.horizontal(|line| {
        line.label(RichText::new("Remote").small().weak());
        let right = egui::Layout::right_to_left(egui::Align::Center);
        line.with_layout(right, |end| {
            if is_fetching {
                end.spinner().on_hover_text("git fetch is in progress");
                return;
            }
            if snap.settings.origin.is_some()
                && end
                    .small_button("Fetch")
                    .on_hover_text("git fetch --prune origin")
                    .clicked()
            {
                action = Some(ItemAction::Fetch);
            }
        });
    });
    return action;
}

/// The width that a row needs for its name and its badge.
fn row_width(ui: &egui::Ui, look: &RowLook) -> f32 {
    let badge = look.badge.as_ref().map_or(0.0, |text| {
        return text_width(ui, text, BADGE_FONT) + 8.0;
    });
    return NAME_LEFT + text_width(ui, &look.name, NAME_FONT) + badge + END_GAP;
}

/// A small title above a part of the items.
fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).small().weak());
}

/// How a local branch looks on the shelf. A branch that is checked out in a worktree has the worktree
/// icon and the name of this worktree.
fn shelf_look(visuals: &egui::Visuals, snap: &RepoSnapshot, item: &Item) -> RowLook {
    match holder(snap, item) {
        None => {
            return RowLook {
                badge: item.divergence.and_then(divergence_text),
                color: item_color(snap, item),
                icon: None,
                name: item.name.clone(),
            };
        }
        Some(worktree) => {
            return RowLook {
                badge: Some(format!("in {}", folder_name(&worktree.path))),
                color: Some(visuals.weak_text_color()),
                icon: Some(icons::WORKTREE),
                name: item.name.clone(),
            };
        }
    }
}

/// Draws a local branch on the shelf. Only a free branch can be dragged.
fn shelf_row(ui: &mut egui::Ui, snap: &RepoSnapshot, item: &Item) -> Option<ItemAction> {
    let row = item_row(ui, &shelf_look(ui.visuals(), snap, item));
    let response = match holder(snap, item) {
        None => {
            let kind = icons::item_hint(ItemKind::LocalBranch);
            let hint = item.divergence.map_or_else(
                || return kind.to_owned(),
                |divergence| return format!("{kind}\n{}", divergence_hint(divergence)),
            );
            drag(&row, DragKind::Branch(item.key.clone()), &snap.path);
            row.on_hover_text(hint)
        }
        Some(worktree) => row.on_hover_text(format!(
            "Checked out in the worktree {}. A branch is in one worktree at a time: it cannot move.",
            worktree.path.display()
        )),
    };
    return item_action(&response, item);
}

/// The buttons of a linked slot: the rebase of its branch on the main branch, and the landing of its
/// branch in the main branch. A button that has nothing to do is off, and its tooltip tells why.
fn slot_buttons(ui: &mut egui::Ui, snap: &RepoSnapshot, slot: &Slot<'_>) -> Option<ItemAction> {
    if slot.position == 0 {
        return None;
    }
    let branch = slot.worktree.branch.as_deref().or_none()?;
    let main = snap
        .worktrees
        .first()
        .and_then(|main| return main.branch.as_deref())
        .or_none()?;
    let divergence = slot.worktree.versus_main.or_none()?;
    let mut action = None;
    ui.horizontal(|line| {
        line.add_space(8.0);
        let rebase = line
            .add_enabled(
                divergence.behind > 0,
                egui::Button::new(format!("Rebase on {main}")).small(),
            )
            .on_hover_text(format!("Rebase {branch} on {main}, after a confirmation"))
            .on_disabled_hover_text(format!("{branch} has all the commits of {main}"));
        if rebase.clicked() {
            action = Some(ItemAction::Open(Topic::Rebase {
                branch: branch.to_owned(),
                onto: Some(format!("{LOCAL_PREFIX}{main}")),
            }));
        }
        let land = line
            .add_enabled(
                divergence.ahead > 0 && divergence.behind == 0,
                egui::Button::new(format!("Land in {main}")).small(),
            )
            .on_hover_text(format!(
                "Move {main} forward to {branch}, as git merge --ff-only"
            ))
            .on_disabled_hover_text(land_hint(divergence, main));
        if land.clicked() {
            action = Some(ItemAction::Land(branch.to_owned()));
        }
    });
    return action;
}

/// Draws the card of a worktree: its folder and its changes, then its branch. A branch dropped on the
/// card asks to switch this worktree to it.
fn slot_card(ui: &mut egui::Ui, snap: &RepoSnapshot, slot: &Slot<'_>) -> Option<ItemAction> {
    let stroke = slot_stroke(ui.visuals(), slot.position == 0);
    let frame = egui::Frame::new()
        .stroke(stroke)
        .corner_radius(8)
        .inner_margin(Margin::same(CARD_MARGIN));
    // A slot that refuses the thing is no drop zone: it does not light up
    let accepts =
        dragged_here(ui.ctx(), snap).is_some_and(|kind| return drop_action(slot, &kind).is_some());
    if !accepts {
        return frame
            .show(ui, |card| return slot_content(card, snap, slot))
            .inner;
    }
    let (card, dropped) = ui.dnd_drop_zone::<Dragged, _>(frame, |card| {
        return slot_content(card, snap, slot);
    });
    let asked = dropped.and_then(|dragged| return drop_action(slot, &dragged.kind));
    return asked.or(card.inner);
}

/// The inside of the card of a worktree: its folder and its changes, then its branch.
fn slot_content(ui: &mut egui::Ui, snap: &RepoSnapshot, slot: &Slot<'_>) -> Option<ItemAction> {
    let worktree = slot.worktree;
    let missing = missing_count(snap);
    let menu = ui
        .horizontal(|line| {
            line.add_space(8.0);
            let title = slot_title(worktree);
            let label = egui::Label::new(RichText::new(title).weak()).sense(egui::Sense::click());
            let header = line
                .add(label)
                .on_hover_text(title_hint(&worktree.path, missing));
            let right = egui::Layout::right_to_left(egui::Align::Center);
            line.with_layout(right, |end| {
                end.add_space(8.0);
                let text = changes_text(worktree);
                let color = changes_color(end.visuals(), &text);
                end.label(RichText::new(text).small().color(color));
            });
            return slot_menu(&header, slot, missing);
        })
        .inner;
    let item = slot_item(ui, snap, slot);
    let buttons = slot_buttons(ui, snap, slot);
    return item.or(buttons).or(menu);
}

/// The tooltip of the item of a slot: the kind and the folder, then the distance.
fn slot_hint(slot: &Slot<'_>, item: &Item) -> String {
    let place = format!("Worktree: {}", slot.worktree.path.display());
    if slot.position == 0 {
        return item.divergence.map_or_else(
            || return place.clone(),
            |divergence| return format!("{place}\n{}", divergence_hint(divergence)),
        );
    }
    return slot.worktree.versus_main.map_or_else(
        || return place.clone(),
        |divergence| return format!("{place}\n{}", versus_main_hint(divergence)),
    );
}

/// Draws the item of a slot, and gives what the user asks for with it.
fn slot_item(ui: &mut egui::Ui, snap: &RepoSnapshot, slot: &Slot<'_>) -> Option<ItemAction> {
    let item = slot.item.or_none()?;
    let look = slot_look(ui.visuals(), snap, slot, item);
    let response = item_row(ui, &look).on_hover_text(slot_hint(slot, item));
    match slot.worktree.branch.as_deref() {
        None => {}
        Some(branch) => drag(&response, DragKind::Slot(branch.to_owned()), &snap.path),
    }
    return item_action(&response, item);
}

/// How the item of a slot looks: its branch, or "detached at <id>" in the warning color. The main
/// slot shows the distance to the upstream, and the other slots the distance to the main worktree.
fn slot_look(
    visuals: &egui::Visuals,
    snap: &RepoSnapshot,
    slot: &Slot<'_>,
    item: &Item,
) -> RowLook {
    if !item.key.starts_with(LOCAL_PREFIX) {
        return RowLook {
            badge: None,
            color: Some(visuals.warn_fg_color),
            icon: Some(icons::DETACHED),
            name: format!("detached at {}", git::short_id(item.tip)),
        };
    }
    let badge = match slot.position {
        0 => item.divergence.and_then(divergence_text),
        _ => slot
            .worktree
            .versus_main
            .and_then(divergence_text)
            .map(|text| return format!("{text} main")),
    };
    return RowLook {
        badge,
        color: item_color(snap, item),
        // The title of the card has the worktree icon
        icon: None,
        name: item.name.clone(),
    };
}

/// The menu of the title of a slot: the removal of a linked worktree, and the prune of the missing
/// ones.
fn slot_menu(response: &egui::Response, slot: &Slot<'_>, missing: usize) -> Option<ItemAction> {
    // The main worktree cannot be removed: with no missing worktree, its menu is empty
    if slot.position == 0 && missing == 0 {
        return None;
    }
    let mut action = None;
    response.context_menu(|menu| {
        if slot.position != 0 && menu.button("Remove worktree…").clicked() {
            menu.close();
            let folder = slot.worktree.path.clone();
            action = Some(ItemAction::Open(Topic::RemoveWorktree(folder)));
        }
        if missing > 0
            && menu
                .button(format!("Prune {missing} missing worktrees"))
                .clicked()
        {
            menu.close();
            action = Some(ItemAction::Prune);
        }
    });
    return action;
}

/// The border of a slot: the color of the selection for the main worktree, which the other slots
/// compare to.
fn slot_stroke(visuals: &egui::Visuals, is_main: bool) -> Stroke {
    if is_main {
        return Stroke::new(1.5, visuals.selection.bg_fill);
    }
    return visuals.widgets.noninteractive.bg_stroke;
}

/// The title of the card of a worktree.
fn slot_title(worktree: &WorktreeInfo) -> String {
    return format!("{} {}", icons::WORKTREE, folder_name(&worktree.path));
}

/// The width that the card of a worktree needs for its title and for its branch.
fn slot_width(ui: &egui::Ui, snap: &RepoSnapshot, slot: &Slot<'_>) -> f32 {
    let body = egui::TextStyle::Body.resolve(ui.style()).size;
    // The spaces are on the two sides and between the two texts
    let title = text_width(ui, &slot_title(slot.worktree), body)
        + text_width(ui, &changes_text(slot.worktree), BADGE_FONT)
        + 32.0;
    let branch = slot.item.map_or(0.0, |item| {
        return row_width(ui, &slot_look(ui.visuals(), snap, slot, item));
    });
    return title.max(branch) + 2.0 * f32::from(CARD_MARGIN);
}

/// The width of a text on one line.
fn text_width(ui: &egui::Ui, text: &str, size: f32) -> f32 {
    let font = egui::FontId::proportional(size);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    return galley.size().x;
}

/// The tooltip of the title of a slot: its folder, and the missing worktrees that its menu prunes.
fn title_hint(folder: &Path, missing: usize) -> String {
    let place = folder.display().to_string();
    if missing == 0 {
        return place;
    }
    return format!("{place}\n{missing} worktrees have no folder: right-click to prune them.");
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
    fn a_free_branch_dropped_on_a_slot_or_under_the_slots() {
        let snap = snapshot();
        let ctx = egui::Context::default();
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut action = None;
            let mut output = ctx.run_ui(input, |ui| action = project_items(ui, &snap, false));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            let shapes = output.shapes.clone();
            return (action, shapes);
        };
        let place = |shapes: &[ClippedShape], wanted: &str| {
            let found = shapes
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text().ends_with(wanted));
                })
                .unwrap();
            return found.shape.visual_bounding_rect().center();
        };
        let button = |pos: egui::Pos2, pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        let drop_on = |target: &str| {
            let (_, places) = frame(Vec::new());
            let start = place(&places, "fix");
            frame(vec![egui::Event::PointerMoved(start), button(start, true)]);
            let moved = start + egui::vec2(0.0, 20.0);
            frame(vec![egui::Event::PointerMoved(moved)]);
            // The zone of a new worktree shows from the frame after the start of the drag
            let (_, dragging) = frame(Vec::new());
            let end = place(&dragging, target);
            frame(vec![egui::Event::PointerMoved(end)]);
            let (action, _) = frame(vec![button(end, false)]);
            return action;
        };
        let switch = drop_on("spike");
        assert!(
            matches!(&switch, Some(ItemAction::SwitchIn(folder, full)) if folder == Path::new("/wt/spike") && full == "refs/heads/fix"),
            "a drop on the slot spike"
        );
        let added = drop_on("new worktree");
        assert!(
            matches!(&added, Some(ItemAction::AddWorktree(full)) if full == "refs/heads/fix"),
            "a drop under the slots"
        );
        let (_, places) = frame(Vec::new());
        let slot = place(&places, "spike");
        egui::DragAndDrop::set_payload(
            &ctx,
            Dragged {
                kind: DragKind::Branch("refs/heads/fix".to_owned()),
                project: PathBuf::from("/other"),
            },
        );
        let (_, foreign) = frame(vec![egui::Event::PointerMoved(slot), button(slot, true)]);
        assert!(
            !foreign.iter().any(|clipped| {
                return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text().ends_with("new worktree"));
            }),
            "no zone for a branch of an other project"
        );
        let (refused, _) = frame(vec![button(slot, false)]);
        assert!(refused.is_none(), "no drop from an other project");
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
        assert_eq!(changes_text(&found), "clean");
        found.changes.staged = vec![file("a")];
        assert_eq!(changes_text(&found), "1 change");
        found.changes.unstaged = vec![file("a"), file("b")];
        assert_eq!(
            changes_text(&found),
            "2 changes",
            "a is staged and changed again"
        );
    }

    #[test]
    fn content_width_follows_the_longest_name() {
        let mut snap = snapshot();
        let ctx = egui::Context::default();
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
    fn divergence_shows_only_the_counts_that_are_not_zero() {
        let of = |ahead: usize, behind: usize| return Divergence { ahead, behind };
        let [up, down] = [icons::AHEAD, icons::BEHIND];
        assert_eq!(divergence_text(of(0, 0)), None, "up to date");
        assert_eq!(divergence_text(of(2, 0)), Some(format!("{up}2")));
        assert_eq!(divergence_text(of(2, 5)), Some(format!("{up}2 {down}5")));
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
    fn drop_action_switches_picks_or_rebases_on_the_branch_of_the_slot() {
        let mut spike = worktree("spike", false);
        spike.branch = Some("spike".to_owned());
        let slot = Slot {
            item: None,
            position: 1,
            worktree: &spike,
        };
        let fix = DragKind::Branch("refs/heads/fix".to_owned());
        assert!(matches!(
            drop_action(&slot, &fix),
            Some(ItemAction::SwitchIn(folder, full)) if folder == Path::new("/wt/spike") && full == "refs/heads/fix"
        ));
        let oid = Oid::from_bytes(&[1; 20]).unwrap();
        assert!(matches!(
            drop_action(&slot, &DragKind::Commit(oid)),
            Some(ItemAction::Pick(picked, branch)) if picked == oid && branch == "spike"
        ));
        let other = DragKind::Slot("feature".to_owned());
        assert!(matches!(
            drop_action(&slot, &other),
            Some(ItemAction::Open(Topic::Rebase { branch, onto: Some(onto) }))
                if branch == "feature" && onto == "refs/heads/spike"
        ));
        let itself = DragKind::Slot("spike".to_owned());
        assert!(drop_action(&slot, &itself).is_none(), "a slot on itself");
        let detached = worktree("detached", false);
        let no_branch = Slot {
            item: None,
            position: 2,
            worktree: &detached,
        };
        assert!(
            drop_action(&no_branch, &DragKind::Commit(oid)).is_none(),
            "a commit needs a branch"
        );
    }

    fn item(key: &str, kind: ItemKind, worktree: Option<usize>) -> Item {
        return Item {
            divergence: None,
            key: key.to_owned(),
            kind,
            name: key.rsplit('/').next().unwrap_or(key).to_owned(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
            worktree,
        };
    }

    #[test]
    fn land_hint_tells_why_the_landing_is_off() {
        let behind = Divergence {
            ahead: 1,
            behind: 2,
        };
        assert_eq!(
            land_hint(behind, "main"),
            "main has 2 commits that this branch does not have: rebase on main first"
        );
        let merged = Divergence {
            ahead: 0,
            behind: 0,
        };
        assert_eq!(
            land_hint(merged, "main"),
            "main has all the commits of this branch"
        );
    }

    #[test]
    fn parts_give_a_slot_to_each_worktree_and_keep_the_branches_on_the_shelf() {
        let snap = snapshot();
        let found = parts(&snap);
        let keys = |items: &[&Item]| {
            return items
                .iter()
                .map(|found_item| return found_item.key.clone())
                .collect::<Vec<_>>();
        };
        let slots: Vec<(usize, Option<String>)> = found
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
            ["refs/heads/fix", "refs/heads/main"],
            "a branch of a worktree stays on the shelf"
        );
        assert_eq!(keys(&found.remote), ["refs/remotes/origin/main"]);
    }

    #[test]
    fn project_items_show_the_holder_the_detached_slot_and_the_distance_to_main() {
        let mut snap = snapshot();
        snap.worktrees[1].versus_main = Some(Divergence {
            ahead: 1,
            behind: 2,
        });
        snap.items[3].key = "refs/heads/feature".to_owned();
        snap.items[3].name = "feature".to_owned();
        snap.items
            .push(item("worktree:/wt/third", ItemKind::Worktree, Some(3)));
        snap.worktrees.push(worktree("third", false));
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            project_items(ui, &snap, false);
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        let is_drawn = |wanted: &str| {
            return output.shapes.iter().any(|clipped| {
                return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == wanted);
            });
        };
        let [up, down] = [icons::AHEAD, icons::BEHIND];
        let id = git::short_id(Oid::from_bytes(&[1; 20]).unwrap());
        for wanted in [
            format!("{up}1 {down}2 main"),
            "in spike".to_owned(),
            format!("detached at {id}"),
            "clean".to_owned(),
        ] {
            assert!(is_drawn(&wanted), "{wanted}");
        }
    }

    #[test]
    fn remote_title_has_a_fetch_button_only_with_an_origin_and_no_fetch() {
        let mut snap = snapshot();
        let ctx = egui::Context::default();
        let frame = |shown: &RepoSnapshot, is_fetching: bool, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut action = None;
            let mut output = ctx.run_ui(input, |ui| {
                action = remote_title(ui, shown, is_fetching);
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            let button = output
                .shapes
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == "Fetch");
                })
                .map(|clipped| return clipped.shape.visual_bounding_rect().center());
            return (action, button);
        };
        assert!(frame(&snap, false, Vec::new()).1.is_none(), "no origin");
        snap.settings.origin = Some("git@example.invalid:a.git".to_owned());
        assert!(frame(&snap, true, Vec::new()).1.is_none(), "in progress");
        let pos = frame(&snap, false, Vec::new()).1.unwrap();
        let click = |pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        frame(
            &snap,
            false,
            vec![egui::Event::PointerMoved(pos), click(true)],
        );
        let (action, _) = frame(&snap, false, vec![click(false)]);
        assert!(matches!(action, Some(ItemAction::Fetch)), "a click fetches");
    }

    fn snapshot() -> RepoSnapshot {
        return RepoSnapshot {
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
    fn title_hint_tells_how_to_prune_the_missing_worktrees() {
        let folder = Path::new("/project");
        assert_eq!(title_hint(folder, 0), "/project");
        assert_eq!(
            title_hint(folder, 2),
            "/project\n2 worktrees have no folder: right-click to prune them."
        );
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
