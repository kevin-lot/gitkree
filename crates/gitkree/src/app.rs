//! Application state and panels: toolbar, projects/worktrees,
//! commit details.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Color32, CursorIcon, Frame, Margin, RichText, collapsing_header::CollapsingState,
};
use git2::Oid;
use serde::{Deserialize, Serialize};

use crate::console;
use crate::folder_picker::FolderPicker;
use crate::graph_view::{self, wt_color};
use crate::icons;
use crate::worker::{Request, Response, SpawnError, Worker};
use gitkree_core::changes::{ChangeKind, ChangedFile, FilesError};
use gitkree_core::git::{self, CommitRow, Item, LoadError, RepoSnapshot};
use gitkree_core::graph;
use gitkree_exit::OrError as _;

/// The height of a row of the file list.
const FILE_ROW_H: f32 = 22.0;
/// The height of a row of the item list.
const ITEM_ROW_H: f32 = 28.0;
const MAX_COMMITS: usize = 20_000;
/// The most items that can have a color in the graph: a mask has one bit for each.
const MAX_SELECTED: usize = 64;
/// The inner margin of the side panels and of the toolbar.
const PANEL_MARGIN: Margin = Margin::symmetric(16, 12);

pub(crate) struct GitkreeApp {
    /// The files of the last commit that the details showed.
    files: Option<CommitFiles>,
    picker: FolderPicker,
    /// project -> masks of the checked items, calculated again when the selection changes.
    reach: HashMap<PathBuf, Reach>,
    repos: BTreeMap<PathBuf, RepoState>,
    /// The data that stays after a restart.
    saved: Persisted,
    scroll_to: Option<usize>,
    selected_commit: Option<Oid>,
    worker: Worker,
}

impl GitkreeApp {
    pub(crate) fn new<I>(cc: &eframe::CreationContext<'_>, open: I) -> Result<Self, SpawnError>
    where
        I: Iterator<Item = PathBuf>,
    {
        let saved: Persisted = cc
            .storage
            .and_then(|storage| return eframe::get_value(storage, eframe::APP_KEY))
            .unwrap_or_default();
        cc.egui_ctx.all_styles_mut(set_style);
        icons::set_fonts(&cc.egui_ctx);
        let worker = Worker::spawn(cc.egui_ctx.clone(), MAX_COMMITS).or_error()?;
        let mut app = Self {
            saved,
            repos: BTreeMap::new(),
            picker: FolderPicker::new(cc.egui_ctx.clone()),
            worker,
            selected_commit: None,
            scroll_to: None,
            files: None,
            reach: HashMap::new(),
        };
        for project in app.saved.projects.clone() {
            app.request_load(project);
        }
        for path in open {
            app.add_project(path);
        }
        return Ok(app);
    }

    fn add_project(&mut self, path: PathBuf) {
        let path = fs::canonicalize(&path).unwrap_or(path);
        if !self.saved.projects.contains(&path) {
            self.saved.projects.push(path.clone());
        }
        self.saved.active = Some(path.clone());
        self.selected_commit = None;
        self.request_load(path);
    }

    fn details(&mut self, ui: &mut egui::Ui, snap: &RepoSnapshot) {
        // A refresh can remove the selected commit from the history (an amend, a rebase)
        let commit = match self
            .selected_commit
            .and_then(|oid| return snap.index.get(&oid))
            .and_then(|&row| return snap.commits.get(row))
        {
            None => {
                ui.label(RichText::new("Select a commit").weak());
                return;
            }
            Some(commit) => commit,
        };

        ui.heading(&commit.summary);
        ui.add_space(12.0);
        egui::Grid::new("commit_meta")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show(ui, |grid| {
                grid.label(RichText::new("Commit").weak());
                grid.monospace(commit.oid.to_string());
                grid.end_row();
                grid.label(RichText::new("Author").weak());
                grid.label(format!("{} <{}>", commit.author, commit.email));
                grid.end_row();
                grid.label(RichText::new("Date").weak());
                grid.label(graph_view::date(commit.time));
                grid.end_row();
                grid.label(RichText::new("Parents").weak());
                grid.vertical(|cell| self.parent_links(cell, snap, commit));
                grid.end_row();
                grid.label(RichText::new("Worktrees").weak())
                    .on_hover_text("The worktrees whose HEAD contains this commit");
                grid.horizontal_wrapped(|cell| worktree_names(cell, snap, commit));
                grid.end_row();
            });
        ui.separator();
        // A long message leaves half of the height to the files
        egui::ScrollArea::vertical()
            .id_salt(("message", commit.oid))
            .max_height(ui.available_height() / 2.0)
            .auto_shrink([false, true])
            .show(ui, |area| return area.label(commit.message.trim_end()));
        ui.separator();
        self.request_files(&snap.path, commit.oid);
        match &self.files {
            None => {}
            Some(files) => file_list(ui, files),
        }
    }

    /// Shows the graph, with the colors of the selected items.
    fn graph(&mut self, ui: &mut egui::Ui, snap: &RepoSnapshot) {
        let keys = self
            .saved
            .selected
            .get(&snap.path)
            .cloned()
            .unwrap_or_default();
        let selected = selected_items(&snap.items, &keys);
        let selected_keys: Vec<String> = selected
            .iter()
            .map(|(_, item)| return item.key.clone())
            .collect();
        let is_stale = self
            .reach
            .get(&snap.path)
            .is_none_or(|reach| return reach.keys != selected_keys);
        if is_stale {
            let tips: Vec<Option<Oid>> = selected
                .iter()
                .map(|(_, item)| return Some(item.tip))
                .collect();
            let masks = git::reach_masks(&snap.commits, &snap.index, &tips);
            let reach = Reach {
                keys: selected_keys,
                lane_masks: graph::lane_masks(&snap.graph.rows, &masks),
                masks,
            };
            self.reach.insert(snap.path.clone(), reach);
        }
        let (lane_masks, masks) = self.reach.get(&snap.path).map_or_default(|reach| {
            return (reach.lane_masks.as_slice(), reach.masks.as_slice());
        });
        let items: Vec<graph_view::SelectedItem> = selected
            .iter()
            .map(|(position, item)| {
                return graph_view::SelectedItem {
                    color: wt_color(*position),
                    head: snap.index.get(&item.tip).copied(),
                };
            })
            .collect();
        graph_view::show(
            ui,
            snap,
            graph_view::ViewState {
                items: &items,
                lane_masks,
                masks,
                selected_commit: &mut self.selected_commit,
                scroll_to: &mut self.scroll_to,
            },
        );
    }

    fn handle_dropped_folders(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|input| {
            return input
                .raw
                .dropped_files
                .iter()
                .map(|file| return file.path().to_path_buf())
                .filter(|path| return path.is_dir())
                .collect();
        });
        for path in dropped {
            self.add_project(path);
        }
    }

    /// The parents of a commit. A click on a parent selects it, when the history has it.
    fn parent_links(&mut self, ui: &mut egui::Ui, snap: &RepoSnapshot, commit: &CommitRow) {
        for parent in &commit.parents {
            let short = git::short_id(*parent);
            match snap.index.get(parent) {
                None => {
                    ui.monospace(short);
                }
                Some(&row) => {
                    if ui.link(RichText::new(short).monospace()).clicked() {
                        self.selected_commit = Some(*parent);
                        self.scroll_to = Some(row);
                    }
                }
            }
        }
    }

    /// Keeps the result of a load. The user can remove a project during its load: its result is then
    /// ignored.
    fn receive(&mut self, response: Response) {
        match response {
            Response::Failed(path, error) => {
                if self.saved.projects.contains(&path) {
                    self.repos.insert(path, RepoState::Error(error));
                }
            }
            Response::Files(project, oid, result) => self.receive_files(&project, oid, result),
            Response::Loaded(requested, snap) => {
                if self.saved.projects.contains(&requested) {
                    self.receive_snapshot(&requested, snap);
                }
            }
        }
    }

    /// Keeps the files of a commit, if the details still show it.
    fn receive_files(
        &mut self,
        project: &Path,
        oid: Oid,
        result: Result<Vec<ChangedFile>, FilesError>,
    ) {
        match &mut self.files {
            Some(files) if files.oid == oid && files.project == project => {
                files.state = match result {
                    Err(error) => FilesState::Error(error),
                    Ok(changed) => FilesState::Ready(changed),
                };
            }
            None | Some(_) => {}
        }
    }

    fn receive_snapshot(&mut self, requested: &Path, snap: Box<RepoSnapshot>) {
        // If the user added a linked worktree, replace it
        // with the root of the main repository.
        let root = snap.path.clone();
        if root != requested {
            self.repos.remove(requested);
            self.worker.send(Request::Forget(requested.to_path_buf()));
            self.saved
                .projects
                .retain(|project| return project != requested);
            if !self.saved.projects.contains(&root) {
                self.saved.projects.push(root.clone());
            }
            if self.saved.active.as_deref() == Some(requested) {
                self.saved.active = Some(root.clone());
            }
            self.worker.send(Request::Load(root.clone()));
        }
        // Default: the item of the main worktree is checked
        let main_key = snap
            .items
            .iter()
            .find(|item| return item.worktree == Some(0))
            .map(|item| return item.key.clone());
        self.saved
            .selected
            .entry(root.clone())
            .or_insert_with(|| return main_key.into_iter().collect());
        self.reach.remove(&root);
        // The change can correct an error: the details then ask for the files again
        self.files = self.files.take().filter(|files| {
            return files.project != root || !matches!(files.state, FilesState::Error(_));
        });
        self.repos.insert(root, RepoState::Ready(snap));
    }

    fn remove_project(&mut self, path: &Path) {
        self.saved.projects.retain(|project| return project != path);
        self.saved.selected.remove(path);
        self.repos.remove(path);
        self.worker.send(Request::Forget(path.to_path_buf()));
        if self.saved.active.as_deref() == Some(path) {
            self.saved.active = self.saved.projects.first().cloned();
        }
    }

    /// Asks the worker for the files of a commit, one time.
    fn request_files(&mut self, project: &Path, oid: Oid) {
        if self
            .files
            .as_ref()
            .is_some_and(|files| return files.oid == oid && files.project == project)
        {
            return;
        }
        self.files = Some(CommitFiles {
            oid,
            project: project.to_path_buf(),
            state: FilesState::Loading,
        });
        self.worker.send(Request::Files(project.to_path_buf(), oid));
    }

    fn request_load(&mut self, path: PathBuf) {
        self.repos.entry(path.clone()).or_insert(RepoState::Loading);
        self.worker.send(Request::Load(path));
    }

    /// Nothing watches a folder that is not a repository: only the user can load it again.
    fn retry(&mut self, path: PathBuf) {
        self.repos.remove(&path);
        self.request_load(path);
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        if self.saved.projects.is_empty() {
            ui.label(RichText::new("Add a repository, or drop a folder into the window.").weak());
        }

        let mut action = None;
        egui::ScrollArea::vertical().show(ui, |list| {
            for project in &self.saved.projects {
                let is_active = self.saved.active.as_ref() == Some(project);
                let state = self.repos.get(project);
                let id = list.make_persistent_id(project);
                CollapsingState::load_with_default_open(list.ctx(), id, true)
                    .show_header(list, |header| {
                        match project_header(header, project, state, is_active) {
                            None => {}
                            Some(asked) => {
                                action = Some(asked);
                            }
                        }
                    })
                    .body(|body| match state {
                        None | Some(RepoState::Loading) => {
                            body.horizontal(|line| {
                                line.spinner();
                                line.label("Loading…");
                            });
                        }
                        Some(RepoState::Error(error)) => {
                            body.colored_label(Color32::LIGHT_RED, error.to_string());
                            if body.button("Retry").clicked() {
                                action = Some(ProjectAction::Retry(project.clone()));
                            }
                        }
                        Some(RepoState::Ready(snap)) => {
                            let selected = self.saved.selected.entry(project.clone()).or_default();
                            item_list(body, snap, selected);
                        }
                    });
                list.add_space(12.0);
            }
        });

        match action {
            None => {}
            Some(ProjectAction::Activate(project)) => {
                if self.saved.active.as_ref() != Some(&project) {
                    self.selected_commit = None;
                }
                self.saved.active = Some(project);
            }
            Some(ProjectAction::Remove(project)) => self.remove_project(&project),
            Some(ProjectAction::Retry(project)) => self.retry(project),
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|bar| {
            let add = egui::Button::new("➕ Add repository…");
            if bar.add_enabled(!self.picker.is_open(), add).clicked() {
                self.picker.open();
            }
            bar.separator();
            match self
                .saved
                .active
                .as_ref()
                .and_then(|active| return self.repos.get(active))
            {
                None | Some(RepoState::Error(_) | RepoState::Loading) => {}
                Some(RepoState::Ready(snap)) => {
                    let limit = if snap.truncated {
                        format!(" (limited to {MAX_COMMITS})")
                    } else {
                        String::new()
                    };
                    let summary = format!("{} — {} commits{limit}", snap.name, snap.commits.len());
                    bar.label(RichText::new(summary).weak());
                }
            }
        });
    }
}

impl eframe::App for GitkreeApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Some(response) = self.worker.next_response() {
            self.receive(response);
        }
        match self.picker.take_folder() {
            None => {}
            Some(folder) => self.add_project(folder),
        }
        self.handle_dropped_folders(ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.saved);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let panel_frame = Frame::side_top_panel(ui.style()).inner_margin(PANEL_MARGIN);
        egui::Panel::top("toolbar")
            .frame(panel_frame)
            .show(ui, |panel| self.toolbar(panel));

        egui::Panel::left("projects")
            .frame(panel_frame)
            .default_size(300.0)
            .resizable(true)
            .show(ui, |panel| self.sidebar(panel));

        // Take the active snapshot out for a short time, so that the panels
        // can borrow `self` as mutable.
        let active = self.saved.active.clone();
        let taken = active
            .as_ref()
            .and_then(|project| match self.repos.remove(project) {
                None => return None,
                Some(RepoState::Ready(snap)) => return Some(snap),
                Some(other @ (RepoState::Error(_) | RepoState::Loading)) => {
                    self.repos.insert(project.clone(), other);
                    return None;
                }
            });

        match &taken {
            None => {}
            Some(snap) => {
                egui::Panel::right("details")
                    .frame(panel_frame)
                    .default_size(380.0)
                    .min_size(280.0)
                    .resizable(true)
                    .show(ui, |panel| self.details(panel, snap));
            }
        }

        egui::CentralPanel::default()
            .frame(Frame::central_panel(ui.style()).inner_margin(Margin::symmetric(12, 8)))
            .show(ui, |panel| {
                match &taken {
                    None => {}
                    Some(snap) => {
                        self.graph(panel, snap);
                        return;
                    }
                }
                let state = active
                    .as_ref()
                    .and_then(|project| return self.repos.get(project));
                empty_view(panel, state);
            });

        match (active, taken) {
            (None, _) | (_, None) => {}
            (Some(project), Some(snap)) => {
                self.repos.insert(project, RepoState::Ready(snap));
            }
        }
    }
}

/// The files of a commit.
struct CommitFiles {
    oid: Oid,
    project: PathBuf,
    state: FilesState,
}

enum FilesState {
    Error(FilesError),
    Loading,
    Ready(Vec<ChangedFile>),
}

/// The data that stays after a restart (eframe saves it).
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Persisted {
    active: Option<PathBuf>,
    projects: Vec<PathBuf>,
    /// project -> keys of the checked branches and worktrees.
    selected: HashMap<PathBuf, Vec<String>>,
}

/// What the user asks for with the title of a project.
enum ProjectAction {
    Activate(PathBuf),
    Remove(PathBuf),
    /// Load a project again after an error.
    Retry(PathBuf),
}

/// The masks of the checked items for each commit, and the keys that they come from.
struct Reach {
    keys: Vec<String>,
    /// For each row, the masks of the lanes at its top.
    lane_masks: Vec<Vec<u64>>,
    masks: Vec<u64>,
}

enum RepoState {
    Error(LoadError),
    Loading,
    Ready(Box<RepoSnapshot>),
}

/// The letter, the name and the color of a kind of change.
const fn change_label(kind: ChangeKind) -> (&'static str, &'static str, Color32) {
    match kind {
        ChangeKind::Added => return ("A", "Added", Color32::from_rgb(0x5c, 0xb8, 0x5c)),
        ChangeKind::Deleted => return ("D", "Deleted", Color32::from_rgb(0xe0, 0x5a, 0x5a)),
        ChangeKind::Modified => return ("M", "Modified", Color32::from_rgb(0xd4, 0xa0, 0x3f)),
        ChangeKind::Renamed => return ("R", "Renamed", Color32::from_rgb(0x4e, 0x9a, 0xf1)),
    }
}

/// What the center shows when no repository is ready.
fn empty_view(ui: &mut egui::Ui, state: Option<&RepoState>) {
    ui.centered_and_justified(|center| match state {
        None | Some(RepoState::Ready(_)) => {
            return center.label(
                RichText::new("Drop a git folder here, or click \"Add repository…\"").weak(),
            );
        }
        Some(RepoState::Error(error)) => {
            return center.colored_label(Color32::LIGHT_RED, error.to_string());
        }
        Some(RepoState::Loading) => return center.spinner(),
    });
}

/// Shows the files that a commit changes. Only the visible rows are drawn: a commit can change
/// thousands of files.
fn file_list(ui: &mut egui::Ui, commit: &CommitFiles) {
    let files = match &commit.state {
        FilesState::Error(error) => {
            ui.colored_label(Color32::LIGHT_RED, error.to_string());
            return;
        }
        FilesState::Loading => {
            ui.spinner();
            return;
        }
        FilesState::Ready(files) => files,
    };
    ui.label(RichText::new(format!("Files ({})", files.len())).strong());
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::both()
        .id_salt(("files", commit.oid))
        .auto_shrink([false, false])
        .show_rows(ui, FILE_ROW_H, files.len(), |list, range| {
            for file in files.get(range).unwrap_or_default() {
                file_row(list, file);
            }
        });
}

/// Draws one row of the file list. Its height must be [`FILE_ROW_H`]: the list calculates the
/// visible rows with it.
fn file_row(ui: &mut egui::Ui, file: &ChangedFile) -> egui::Response {
    let (letter, name, color) = change_label(file.kind);
    ui.spacing_mut().interact_size.y = FILE_ROW_H;
    return ui
        .horizontal(|line| {
            line.label(RichText::new(letter).monospace().color(color))
                .on_hover_text(name);
            line.add(egui::Label::new(file_text(file)).extend());
        })
        .response;
}

/// The path of a file, with the old one before it when the file has a new name.
fn file_text(file: &ChangedFile) -> String {
    let path = file.path.display();
    return file.old_path.as_ref().map_or_else(
        || return path.to_string(),
        |old_path| return format!("{} → {path}", old_path.display()),
    );
}

/// Shows the branches and the worktrees of a repository, sorted by name. A click on a row selects
/// it or not. `selected` is the list of the keys of the selected items.
fn item_list(ui: &mut egui::Ui, snap: &RepoSnapshot, selected: &mut Vec<String>) {
    // The rows almost touch: their backgrounds make the space between them
    ui.spacing_mut().item_spacing.y = 2.0;
    for (position, item) in snap.items.iter().enumerate() {
        let is_selected = selected.contains(&item.key);
        let folder = item
            .worktree
            .and_then(|worktree| return snap.worktrees.get(worktree))
            .map(|worktree| return worktree.path.as_path());
        let kind = icons::item_hint(item.kind);
        let hint = folder.map_or_else(
            || return kind.to_owned(),
            |path| format!("{kind}: {}", path.display()),
        );
        let response = item_row(ui, item, wt_color(position), is_selected)
            .on_hover_text(hint)
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            toggle(selected, &item.key);
        }
        match folder {
            None => {}
            Some(path) => {
                response.context_menu(|menu| {
                    if menu.button("Open folder").clicked() {
                        open_folder(path);
                        menu.close();
                    }
                });
            }
        }
    }
}

/// Draws one row of the item list, and gives its response. A selected row has a tint of the color
/// of its commits in the graph, a bar of that color on the left, and an icon of that color.
fn item_row(ui: &mut egui::Ui, item: &Item, color: Color32, is_selected: bool) -> egui::Response {
    let size = egui::vec2(ui.available_width(), ITEM_ROW_H);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    let background = match (is_selected, response.hovered()) {
        (true, _) => color.gamma_multiply(0.16),
        (false, true) => visuals.widgets.hovered.weak_bg_fill,
        (false, false) => Color32::TRANSPARENT,
    };
    painter.rect_filled(rect, egui::CornerRadius::same(6), background);
    if is_selected {
        let bar = egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height()));
        painter.rect_filled(bar, egui::CornerRadius::same(2), color);
    }
    let (icon_color, text_color) = if is_selected {
        (color, visuals.strong_text_color())
    } else {
        (visuals.weak_text_color(), visuals.text_color())
    };
    let middle = rect.center().y;
    painter.text(
        egui::pos2(rect.left() + 12.0, middle),
        egui::Align2::LEFT_CENTER,
        icons::item_icon(item.kind),
        egui::FontId::proportional(16.0),
        icon_color,
    );
    painter.text(
        egui::pos2(rect.left() + 36.0, middle),
        egui::Align2::LEFT_CENTER,
        &item.name,
        egui::FontId::proportional(14.0),
        text_color,
    );
    return response;
}

/// Opens the folder in the file manager of the system, without waiting for it.
fn open_folder(path: &Path) {
    match open::that_detached(path) {
        Err(error) => {
            console::error(&format!("cannot open {}: {error}", path.display()));
        }
        Ok(()) => {}
    }
}

/// Shows the title of a project, and gives what the user asks for.
fn project_header(
    ui: &mut egui::Ui,
    project: &Path,
    state: Option<&RepoState>,
    is_active: bool,
) -> Option<ProjectAction> {
    let title = match state {
        None | Some(RepoState::Error(_) | RepoState::Loading) => project
            .file_name()
            .map_or_default(|folder| return folder.to_string_lossy().into_owned()),
        Some(RepoState::Ready(snap)) => snap.name.clone(),
    };
    let response = ui.selectable_label(is_active, RichText::new(title).strong());
    let mut action = response
        .clicked()
        .then(|| return ProjectAction::Activate(project.to_path_buf()));
    response
        .on_hover_text(project.display().to_string())
        .context_menu(|menu| {
            if menu.button("Open folder").clicked() {
                open_folder(project);
                menu.close();
            }
            if menu.button("Remove from the list").clicked() {
                action = Some(ProjectAction::Remove(project.to_path_buf()));
                menu.close();
            }
        });
    return action;
}

/// The selected items and their positions in the list. The item of the main worktree is the first
/// one, then the order of the list: the first item that contains a commit gives its color.
fn selected_items<'item>(items: &'item [Item], keys: &[String]) -> Vec<(usize, &'item Item)> {
    let mut selected: Vec<(usize, &Item)> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| return keys.contains(&item.key))
        .collect();
    selected.sort_by_key(|(_, item)| return item.worktree != Some(0));
    selected.truncate(MAX_SELECTED);
    return selected;
}

/// Gives more space to the widgets than the egui defaults, and removes the vertical line on the
/// left of an indented list.
const fn set_style(style: &mut egui::Style) {
    style.visuals.indent_has_left_vline = false;
    // A hand on the buttons and on the other widgets that do an action
    style.visuals.interact_cursor = Some(CursorIcon::PointingHand);
    let spacing = &mut style.spacing;
    spacing.item_spacing = egui::vec2(10.0, 8.0);
    spacing.button_padding = egui::vec2(12.0, 5.0);
    spacing.interact_size.y = 26.0;
    spacing.indent = 22.0;
}

/// Adds the key, or removes it when the list has it.
fn toggle(keys: &mut Vec<String>, key: &str) {
    match keys.iter().position(|selected| return selected == key) {
        None => {}
        Some(position) => {
            keys.remove(position);
            return;
        }
    }
    keys.push(key.to_owned());
}

/// The color of a worktree: the color of its item in the list.
fn worktree_color(items: &[Item], worktree: usize) -> Option<Color32> {
    return items
        .iter()
        .position(|item| return item.worktree == Some(worktree))
        .map(wt_color);
}

/// The names of the worktrees whose HEAD contains the commit.
fn worktree_names(ui: &mut egui::Ui, snap: &RepoSnapshot, commit: &CommitRow) {
    for (position, worktree) in snap.worktrees.iter().enumerate() {
        if commit.wt_mask & git::mask_bit(position) != 0 {
            let color = worktree_color(&snap.items, position)
                .unwrap_or_else(|| return ui.visuals().text_color());
            ui.label(RichText::new(&worktree.name).color(color))
                .on_hover_text(worktree.path.display().to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use gitkree_core::git::ItemKind;

    use super::*;

    #[test]
    fn a_files_error_is_asked_again_after_a_load() {
        let (project, oid) = (
            PathBuf::from("/project"),
            Oid::from_bytes(&[1; 20]).unwrap(),
        );
        let mut app = empty_app();
        app.request_files(&project, oid);
        app.receive_files(&project, oid, Ok(Vec::new()));
        app.receive_snapshot(&project, empty_snapshot(&project));
        assert!(app.files.is_some(), "the files of a commit do not change");
        app.files = None;
        app.request_files(&project, oid);
        app.receive_files(
            &project,
            oid,
            Err(FilesError::ReadParent(git2::Error::from_str("no parent"))),
        );
        app.receive_snapshot(&project, empty_snapshot(&project));
        assert!(app.files.is_none(), "the error is cleared");
    }

    #[test]
    fn a_project_is_loading_after_a_retry() {
        let folder = PathBuf::from("/project");
        let mut app = empty_app();
        app.repos
            .insert(folder.clone(), RepoState::Error(LoadError::NoMainWorktree));
        app.retry(folder.clone());
        assert!(matches!(app.repos.get(&folder), Some(RepoState::Loading)));
        let end = Instant::now().checked_add(Duration::from_secs(10)).unwrap();
        let mut response = None;
        while response.is_none() && Instant::now() < end {
            thread::sleep(Duration::from_millis(10));
            response = app.worker.next_response();
        }
        assert!(matches!(response, Some(Response::Failed(path, _)) if path == folder));
    }

    #[test]
    fn a_project_removed_during_its_load_does_not_come_back() {
        let folder = PathBuf::from("/project");
        let mut app = empty_app();
        let failed = || return Response::Failed(folder.clone(), LoadError::NoMainWorktree);
        app.receive(failed());
        assert!(app.repos.is_empty(), "not in the list");
        app.saved.projects.push(folder.clone());
        app.receive(failed());
        assert!(matches!(app.repos.get(&folder), Some(RepoState::Error(_))));
    }

    fn empty_app() -> GitkreeApp {
        return GitkreeApp {
            files: None,
            picker: FolderPicker::new(egui::Context::default()),
            reach: HashMap::new(),
            repos: BTreeMap::new(),
            saved: Persisted::default(),
            scroll_to: None,
            selected_commit: None,
            worker: Worker::spawn(egui::Context::default(), 1).unwrap(),
        };
    }

    fn empty_snapshot(path: &Path) -> Box<RepoSnapshot> {
        return Box::new(RepoSnapshot {
            commits: Vec::new(),
            git_dir: path.join(".git"),
            graph: graph::Layout::default(),
            index: HashMap::new(),
            items: Vec::new(),
            name: String::new(),
            path: path.to_path_buf(),
            truncated: false,
            worktrees: Vec::new(),
        });
    }

    #[test]
    fn file_row_has_the_height_that_the_list_expects() {
        let file = ChangedFile {
            kind: ChangeKind::Modified,
            old_path: None,
            path: PathBuf::from("doc/usage.md"),
        };
        let ctx = egui::Context::default();
        ctx.all_styles_mut(set_style);
        let mut height = 0.0;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            height = file_row(ui, &file).rect.height();
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        assert!((height - FILE_ROW_H).abs() < 0.1, "{height}");
    }

    #[test]
    fn file_text_shows_the_old_path_of_a_renamed_file() {
        let mut file = ChangedFile {
            kind: ChangeKind::Added,
            old_path: None,
            path: PathBuf::from("doc/new.md"),
        };
        assert_eq!(file_text(&file), "doc/new.md");
        file.kind = ChangeKind::Renamed;
        file.old_path = Some(PathBuf::from("doc/old.md"));
        assert_eq!(file_text(&file), "doc/old.md → doc/new.md");
    }

    #[test]
    fn files_of_another_commit_or_project_are_ignored() {
        let [shown, other] = [1, 2].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let mut app = empty_app();
        let project = Path::new("/project");
        app.request_files(project, shown);
        app.receive_files(project, other, Ok(Vec::new()));
        app.receive_files(Path::new("/other"), shown, Ok(Vec::new()));
        let is_ready = |shown_app: &GitkreeApp| {
            return shown_app
                .files
                .as_ref()
                .is_some_and(|files| return matches!(files.state, FilesState::Ready(_)));
        };
        assert!(!is_ready(&app), "the files of another commit or project");
        app.receive_files(project, shown, Ok(Vec::new()));
        assert!(is_ready(&app), "the files of the commit");
    }

    fn item(name: &str, worktree: Option<usize>) -> Item {
        return Item {
            key: name.to_owned(),
            kind: ItemKind::Worktree,
            name: name.to_owned(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
            worktree,
        };
    }

    #[test]
    fn selected_items_start_with_the_main_worktree() {
        let items = [
            item("dev", None),
            item("feat", Some(1)),
            item("main", Some(0)),
            item("old", None),
        ];
        let keys = ["feat", "main", "old"].map(str::to_owned);
        let positions: Vec<usize> = selected_items(&items, &keys)
            .iter()
            .map(|(position, _)| return *position)
            .collect();
        assert_eq!(positions, [2, 1, 3]);
    }

    #[test]
    fn toggle_adds_a_key_then_removes_it() {
        let mut keys = vec!["main".to_owned()];
        toggle(&mut keys, "dev");
        assert_eq!(keys, ["main", "dev"]);
        toggle(&mut keys, "main");
        assert_eq!(keys, ["dev"]);
    }

    #[test]
    fn worktree_color_is_the_color_of_its_item() {
        let items = [item("dev", None), item("main", Some(0))];
        assert_eq!(worktree_color(&items, 0), Some(wt_color(1)));
        assert_eq!(worktree_color(&items, 1), None);
    }
}
