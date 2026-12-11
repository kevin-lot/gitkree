//! Application state and panels: toolbar, projects/worktrees,
//! commit details.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, CursorIcon, Frame, Margin, RichText};
use git2::Oid;
use serde::{Deserialize, Serialize};

use crate::graph_view::{self, wt_color};
use crate::icons;
use crate::worker::{Request, Response, Worker};
use gitree_core::git::{self, Item, ItemKind, RepoSnapshot};

const MAX_COMMITS: usize = 20_000;
/// The inner margin of the side panels and of the toolbar.
const PANEL_MARGIN: Margin = Margin::symmetric(16, 12);
/// The height of a row of the item list.
const ITEM_ROW_H: f32 = 28.0;

/// Gives more space to the widgets than the egui defaults, and removes the vertical line on the
/// left of an indented list.
fn set_style(style: &mut egui::Style) {
    style.visuals.indent_has_left_vline = false;
    // A hand on the buttons and on the other widgets that do an action
    style.visuals.interact_cursor = Some(CursorIcon::PointingHand);
    let s = &mut style.spacing;
    s.item_spacing = egui::vec2(10.0, 8.0);
    s.button_padding = egui::vec2(12.0, 5.0);
    s.interact_size.y = 26.0;
    s.indent = 22.0;
}

/// Opens the folder in the file manager of the system, without waiting for it.
fn open_folder(path: &Path) {
    if let Err(e) = open::that_detached(path) {
        eprintln!("cannot open {}: {e}", path.display());
    }
}

/// The icon of an item: a branch for a local branch, a cloud for a remote branch, a folder for a
/// worktree.
fn item_icon(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::LocalBranch => icons::LOCAL_BRANCH,
        ItemKind::RemoteBranch => icons::REMOTE_BRANCH,
        ItemKind::Worktree => icons::WORKTREE,
    }
}

/// The hint of an icon.
fn item_hint(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::LocalBranch => "Local branch",
        ItemKind::RemoteBranch => "Remote branch",
        ItemKind::Worktree => "Worktree",
    }
}

/// Shows the branches and the worktrees of a repository, sorted by name. A click on a row selects
/// it or not. `sel` is the list of the keys of the selected items.
fn item_list(ui: &mut egui::Ui, s: &RepoSnapshot, sel: &mut Vec<String>) {
    // The rows almost touch: their backgrounds make the space between them
    ui.spacing_mut().item_spacing.y = 2.0;
    for (k, item) in s.items.iter().enumerate() {
        let on = sel.contains(&item.key);
        let hint = match item.worktree {
            Some(wi) => format!(
                "{}: {}",
                item_hint(item.kind),
                s.worktrees[wi].path.display()
            ),
            None => item_hint(item.kind).to_owned(),
        };
        let r = item_row(ui, item, wt_color(k), on)
            .on_hover_text(hint)
            .on_hover_cursor(CursorIcon::PointingHand);
        if r.clicked() {
            match on {
                true => sel.retain(|key| *key != item.key),
                false => sel.push(item.key.clone()),
            }
        }
        if let Some(wi) = item.worktree {
            let path = &s.worktrees[wi].path;
            r.context_menu(|ui| {
                if ui.button("Open folder").clicked() {
                    open_folder(path);
                    ui.close();
                }
            });
        }
    }
}

/// Draws one row of the item list, and gives its response. A selected row has a tint of the color
/// of its column, a bar of that color on the left, and an icon of that color.
fn item_row(ui: &mut egui::Ui, item: &Item, color: Color32, on: bool) -> egui::Response {
    let size = egui::vec2(ui.available_width(), ITEM_ROW_H);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    let bg = match (on, r.hovered()) {
        (true, _) => color.gamma_multiply(0.16),
        (false, true) => visuals.widgets.hovered.weak_bg_fill,
        (false, false) => Color32::TRANSPARENT,
    };
    painter.rect_filled(rect, egui::CornerRadius::same(6), bg);
    if on {
        let bar = egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height()));
        painter.rect_filled(bar, egui::CornerRadius::same(2), color);
    }
    let (icon_color, text_color) = match on {
        true => (color, visuals.strong_text_color()),
        false => (visuals.weak_text_color(), visuals.text_color()),
    };
    let cy = rect.center().y;
    painter.text(
        egui::pos2(rect.left() + 12.0, cy),
        egui::Align2::LEFT_CENTER,
        item_icon(item.kind),
        egui::FontId::proportional(16.0),
        icon_color,
    );
    painter.text(
        egui::pos2(rect.left() + 36.0, cy),
        egui::Align2::LEFT_CENTER,
        &item.name,
        egui::FontId::proportional(14.0),
        text_color,
    );
    r
}

/// The masks of the checked items for each commit, and the keys that they come from.
struct Reach {
    keys: Vec<String>,
    masks: Vec<u64>,
}

/// The data that stays after a restart (eframe saves it)
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Persisted {
    projects: Vec<PathBuf>,
    active: Option<PathBuf>,
    /// project -> keys of the checked branches and worktrees
    selected: HashMap<PathBuf, Vec<String>>,
}

enum RepoState {
    Loading,
    Ready(Box<RepoSnapshot>),
    Error(String),
}

pub struct GitreeApp {
    p: Persisted,
    repos: BTreeMap<PathBuf, RepoState>,
    worker: Worker,
    selected_commit: Option<Oid>,
    scroll_to: Option<usize>,
    /// project -> masks of the checked items, calculated again when the selection changes
    reach: HashMap<PathBuf, Reach>,
}

impl GitreeApp {
    pub fn new(cc: &eframe::CreationContext<'_>, open: impl Iterator<Item = PathBuf>) -> Self {
        let p: Persisted = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            .unwrap_or_default();
        cc.egui_ctx.all_styles_mut(set_style);
        icons::set_fonts(&cc.egui_ctx);
        let worker = Worker::spawn(cc.egui_ctx.clone(), MAX_COMMITS);
        let mut app = Self {
            p,
            repos: BTreeMap::new(),
            worker,
            selected_commit: None,
            scroll_to: None,
            reach: HashMap::new(),
        };
        for proj in app.p.projects.clone() {
            app.request_load(proj);
        }
        for path in open {
            app.add_project(path);
        }
        app
    }

    fn request_load(&mut self, path: PathBuf) {
        self.repos.entry(path.clone()).or_insert(RepoState::Loading);
        self.worker.send(Request::Load(path));
    }

    fn add_project(&mut self, path: PathBuf) {
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        if !self.p.projects.contains(&path) {
            self.p.projects.push(path.clone());
        }
        self.p.active = Some(path.clone());
        self.selected_commit = None;
        self.request_load(path);
    }

    fn remove_project(&mut self, path: &Path) {
        self.p.projects.retain(|p| p != path);
        self.p.selected.remove(path);
        self.repos.remove(path);
        self.worker.send(Request::Forget(path.to_path_buf()));
        if self.p.active.as_deref() == Some(path) {
            self.p.active = self.p.projects.first().cloned();
        }
    }

    fn drain_worker(&mut self) {
        while let Ok(resp) = self.worker.rx.try_recv() {
            match resp {
                Response::Loaded(requested, snap) => {
                    // If the user added a linked worktree, replace it
                    // with the root of the main repository.
                    let root = snap.path.clone();
                    if root != requested {
                        self.repos.remove(&requested);
                        self.worker.send(Request::Forget(requested.clone()));
                        self.p.projects.retain(|p| *p != requested);
                        if !self.p.projects.contains(&root) {
                            self.p.projects.push(root.clone());
                        }
                        if self.p.active.as_ref() == Some(&requested) {
                            self.p.active = Some(root.clone());
                        }
                        self.worker.send(Request::Load(root.clone()));
                    }
                    // Default: the item of the main worktree is checked
                    let main_key = snap
                        .items
                        .iter()
                        .find(|it| it.worktree == Some(0))
                        .map(|it| it.key.clone());
                    self.p
                        .selected
                        .entry(root.clone())
                        .or_insert_with(|| main_key.into_iter().collect());
                    self.reach.remove(&root);
                    self.repos.insert(root, RepoState::Ready(snap));
                }
                Response::Failed(path, err) => {
                    self.repos.insert(path, RepoState::Error(err));
                }
            }
        }
    }

    fn handle_dropped_folders(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| p.is_dir())
                .collect()
        });
        for p in dropped {
            self.add_project(p);
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("➕ Add repository…").clicked()
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
            {
                self.add_project(dir);
            }
            if ui.button("⟳ Refresh").clicked() {
                for p in self.p.projects.clone() {
                    self.worker.send(Request::Load(p));
                }
            }
            ui.separator();
            if let Some(RepoState::Ready(s)) =
                self.p.active.as_ref().and_then(|a| self.repos.get(a))
            {
                let mut txt = format!("{} — {} commits", s.name, s.commits.len());
                if s.truncated {
                    txt.push_str(&format!(" (limited to {MAX_COMMITS})"));
                }
                ui.label(RichText::new(txt).weak());
            }
        });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        if self.p.projects.is_empty() {
            ui.label(RichText::new("Add a repository, or drop a folder into the window.").weak());
        }

        let mut to_remove = None;
        let mut to_activate = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for proj in &self.p.projects {
                let active = self.p.active.as_ref() == Some(proj);
                let state = self.repos.get(proj);
                let title = match state {
                    Some(RepoState::Ready(s)) => s.name.clone(),
                    _ => proj
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                };

                let id = ui.make_persistent_id(proj);
                egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    id,
                    true,
                )
                .show_header(ui, |ui| {
                    let r = ui.selectable_label(active, RichText::new(&title).strong());
                    if r.clicked() {
                        to_activate = Some(proj.clone());
                    }
                    r.on_hover_text(proj.display().to_string())
                        .context_menu(|ui| {
                            if ui.button("Open folder").clicked() {
                                open_folder(proj);
                                ui.close();
                            }
                            if ui.button("Remove from the list").clicked() {
                                to_remove = Some(proj.clone());
                                ui.close();
                            }
                        });
                })
                .body(|ui| match state {
                    None | Some(RepoState::Loading) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Loading…");
                        });
                    }
                    Some(RepoState::Error(e)) => {
                        ui.colored_label(Color32::LIGHT_RED, e);
                    }
                    Some(RepoState::Ready(s)) => {
                        let sel = self.p.selected.entry(proj.clone()).or_default();
                        item_list(ui, s, sel);
                    }
                });
                ui.add_space(12.0);
            }
        });

        if let Some(p) = to_activate {
            if self.p.active.as_ref() != Some(&p) {
                self.selected_commit = None;
            }
            self.p.active = Some(p);
        }
        if let Some(p) = to_remove {
            self.remove_project(&p);
        }
    }

    fn details(&mut self, ui: &mut egui::Ui, snap: &RepoSnapshot) {
        let Some(oid) = self.selected_commit else {
            ui.label(RichText::new("Select a commit").weak());
            return;
        };
        let Some(&i) = snap.index.get(&oid) else {
            return;
        };
        let c = &snap.commits[i];

        ui.heading(&c.summary);
        ui.add_space(12.0);
        egui::Grid::new("commit_meta")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Commit").weak());
                ui.monospace(c.oid.to_string());
                ui.end_row();
                ui.label(RichText::new("Author").weak());
                ui.label(format!("{} <{}>", c.author, c.email));
                ui.end_row();
                ui.label(RichText::new("Date").weak());
                ui.label(
                    chrono::DateTime::from_timestamp(c.time, 0)
                        .map(|d| {
                            d.with_timezone(&chrono::Local)
                                .format("%Y-%m-%d %H:%M")
                                .to_string()
                        })
                        .unwrap_or_default(),
                );
                ui.end_row();
                ui.label(RichText::new("Parents").weak());
                ui.vertical(|ui| {
                    for p in &c.parents {
                        let short = p.to_string()[..8].to_owned();
                        match snap.index.get(p) {
                            Some(&pi) => {
                                if ui.link(RichText::new(short).monospace()).clicked() {
                                    self.selected_commit = Some(*p);
                                    self.scroll_to = Some(pi);
                                }
                            }
                            None => {
                                ui.monospace(short);
                            }
                        }
                    }
                });
                ui.end_row();
                ui.label(RichText::new("Worktrees").weak())
                    .on_hover_text("The worktrees whose HEAD contains this commit");
                ui.horizontal_wrapped(|ui| {
                    for (wi, wt) in snap.worktrees.iter().enumerate() {
                        if c.wt_mask & (1 << wi) != 0 {
                            ui.label(RichText::new(&wt.name).color(wt_color(wi)))
                                .on_hover_text(wt.path.display().to_string());
                        }
                    }
                });
                ui.end_row();
            });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(c.message.trim_end());
        });
    }
}

impl eframe::App for GitreeApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_worker();
        self.handle_dropped_folders(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let panel_frame = Frame::side_top_panel(ui.style()).inner_margin(PANEL_MARGIN);
        egui::Panel::top("toolbar")
            .frame(panel_frame)
            .show(ui, |ui| self.toolbar(ui));

        egui::Panel::left("projects")
            .frame(panel_frame)
            .default_size(300.0)
            .resizable(true)
            .show(ui, |ui| self.sidebar(ui));

        // Take the active snapshot out for a short time, so that the panels
        // can borrow `self` as mutable.
        let active = self.p.active.clone();
        let taken = active.as_ref().and_then(|a| match self.repos.remove(a) {
            Some(RepoState::Ready(s)) => Some(s),
            Some(other) => {
                self.repos.insert(a.clone(), other);
                None
            }
            None => None,
        });

        if let Some(snap) = &taken {
            egui::Panel::right("details")
                .frame(panel_frame)
                .default_size(380.0)
                .min_size(280.0)
                .resizable(true)
                .show(ui, |ui| self.details(ui, snap));
        }

        egui::CentralPanel::default()
            .frame(Frame::central_panel(ui.style()).inner_margin(Margin::symmetric(12, 8)))
            .show(ui, |ui| {
                match (&taken, active.as_ref().and_then(|a| self.repos.get(a))) {
                    (Some(snap), _) => {
                        let keys = self.p.selected.get(&snap.path).cloned().unwrap_or_default();
                        // The checked items in the order of the list: 64 at most (one mask bit each)
                        let checked: Vec<usize> = snap
                            .items
                            .iter()
                            .enumerate()
                            .filter(|(_, it)| keys.contains(&it.key))
                            .map(|(k, _)| k)
                            .take(64)
                            .collect();
                        let checked_keys: Vec<String> =
                            checked.iter().map(|&k| snap.items[k].key.clone()).collect();
                        let stale = self
                            .reach
                            .get(&snap.path)
                            .is_none_or(|r| r.keys != checked_keys);
                        if stale {
                            let tips: Vec<Option<Oid>> =
                                checked.iter().map(|&k| Some(snap.items[k].tip)).collect();
                            let masks = git::reach_masks(&snap.commits, &snap.index, &tips);
                            let reach = Reach {
                                keys: checked_keys,
                                masks,
                            };
                            self.reach.insert(snap.path.clone(), reach);
                        }
                        let masks = self.reach.get(&snap.path).map_or(&[][..], |r| &r.masks);
                        let columns: Vec<graph_view::Column> = checked
                            .iter()
                            .map(|&k| graph_view::Column {
                                color: wt_color(k),
                                head: snap.index.get(&snap.items[k].tip).copied(),
                            })
                            .collect();
                        graph_view::show(
                            ui,
                            snap,
                            graph_view::ViewState {
                                columns: &columns,
                                masks,
                                selected_commit: &mut self.selected_commit,
                                scroll_to: &mut self.scroll_to,
                            },
                        );
                    }
                    (None, Some(RepoState::Error(e))) => {
                        ui.centered_and_justified(|ui| ui.colored_label(Color32::LIGHT_RED, e));
                    }
                    (None, Some(RepoState::Loading)) => {
                        ui.centered_and_justified(|ui| ui.spinner());
                    }
                    _ => {
                        ui.centered_and_justified(|ui| {
                            ui.label(
                                RichText::new(
                                    "Drop a git folder here, or click \"Add repository…\"",
                                )
                                .weak(),
                            )
                        });
                    }
                }
            });

        if let (Some(a), Some(s)) = (active, taken) {
            self.repos.insert(a, RepoState::Ready(s));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.p);
    }
}
