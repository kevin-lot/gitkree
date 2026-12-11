//! Application state and panels: toolbar, projects/worktrees,
//! commit details.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, CursorIcon, Frame, Margin, RichText};
use git2::Oid;
use serde::{Deserialize, Serialize};

use crate::graph_view::{self, wt_color};
use crate::worker::{Request, Response, Worker};
use gitree_core::git::{RepoSnapshot, WorktreeInfo};
use gitree_core::tree::{self, Link, Relation};

const MAX_COMMITS: usize = 20_000;
/// The inner margin of the side panels and of the toolbar.
const PANEL_MARGIN: Margin = Margin::symmetric(16, 12);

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

/// The width of one level of the branch tree.
const TREE_INDENT: f32 = 16.0;
const DIRTY_COLOR: Color32 = Color32::from_rgb(0xe5, 0x8e, 0x3a);

/// The path with "~" for the home folder.
fn short_path(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match home.as_deref().and_then(|h| path.strip_prefix(h).ok()) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// Draws the lines of the tree on the left of a row. `prefix` comes from `tree::lines`: each
/// level is 3 characters, and its first character tells the line to draw.
fn draw_tree_prefix(ui: &mut egui::Ui, prefix: &str) {
    let levels: Vec<char> = prefix.chars().step_by(3).collect();
    let size = egui::vec2(
        levels.len() as f32 * TREE_INDENT,
        ui.spacing().interact_size.y,
    );
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    let stroke = egui::Stroke::new(1.0, ui.visuals().weak_text_color());
    // The lines go into the space between the rows, so that they join
    let gap = ui.spacing().item_spacing.y / 2.0;
    let (top, bottom, cy) = (rect.top() - gap, rect.bottom() + gap, rect.center().y);
    for (k, c) in levels.into_iter().enumerate() {
        let x = rect.left() + k as f32 * TREE_INDENT + TREE_INDENT / 2.0;
        let end = match c {
            '│' | '├' => bottom,
            '└' => cy,
            _ => continue,
        };
        painter.line_segment([egui::pos2(x, top), egui::pos2(x, end)], stroke);
        if c != '│' {
            painter.line_segment(
                [egui::pos2(x, cy), egui::pos2(x + TREE_INDENT / 2.0, cy)],
                stroke,
            );
        }
    }
}

/// Shows the branch tree of a repository: one row for each branch, and the worktree that has it.
/// `sel` is the list of the checked worktrees.
fn branch_tree(ui: &mut egui::Ui, s: &RepoSnapshot, sel: &mut Vec<PathBuf>) {
    let links: Vec<Link> = s.branches.iter().map(|b| b.link).collect();
    // The branches with a worktree first, then by name
    let key = |i: &usize| (s.branches[*i].worktree.is_none(), &s.branches[*i].name);
    for line in tree::lines(&links, |a, b| key(a).cmp(&key(b))) {
        let node = &s.branches[line.node];
        let parent = node.link.parent.map_or("", |p| s.branches[p].name.as_str());
        let name = match node.link.relation {
            Relation::Root => RichText::new(&node.name).strong(),
            _ => RichText::new(&node.name),
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            draw_tree_prefix(ui, &line.prefix);
            match node.worktree {
                Some(wi) => worktree_row(ui, wi, &s.worktrees[wi], name, sel),
                None => {
                    // The space of the dot and of the check box, so that the names align
                    let sp = ui.spacing();
                    ui.add_space(10.0 + sp.item_spacing.x + sp.icon_width + sp.icon_spacing);
                    ui.label(name);
                }
            }
            let label = node.link.relation.label(parent);
            if !label.is_empty() {
                ui.label(RichText::new(label).weak().small())
                    .on_hover_text(node.link.relation.hint(parent));
            }
            if let Some(wi) = node.worktree {
                let path = &s.worktrees[wi].path;
                ui.label(RichText::new(short_path(path)).weak().small())
                    .on_hover_text(path.display().to_string());
            }
        });
    }
}

/// The part of a tree row for a worktree: its color, its check box, its menu and its state.
fn worktree_row(
    ui: &mut egui::Ui,
    wi: usize,
    wt: &WorktreeInfo,
    name: RichText,
    sel: &mut Vec<PathBuf>,
) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 5.0, wt_color(wi));
    let mut on = sel.contains(&wt.path);
    let r = ui
        .checkbox(&mut on, name)
        .on_hover_text(wt.path.display().to_string())
        .on_hover_cursor(CursorIcon::PointingHand);
    if r.changed() {
        match on {
            true => sel.push(wt.path.clone()),
            false => sel.retain(|p| *p != wt.path),
        }
    }
    r.context_menu(|ui| {
        // A missing worktree has no folder to open
        let open = ui.add_enabled(!wt.prunable, egui::Button::new("Open folder"));
        if open.clicked() {
            open_folder(&wt.path);
            ui.close();
        }
    });
    if wt.dirty {
        ui.label(RichText::new("●").color(DIRTY_COLOR))
            .on_hover_text("Uncommitted changes");
    }
    if wt.locked {
        ui.label(RichText::new("locked").weak().small());
    }
    if wt.prunable {
        ui.label(RichText::new("missing").color(Color32::LIGHT_RED).small())
            .on_hover_text("The folder does not exist. Run `git worktree prune` to remove it.");
    }
}

/// The data that stays after a restart (eframe saves it)
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Persisted {
    projects: Vec<PathBuf>,
    active: Option<PathBuf>,
    /// project -> paths of the checked worktrees
    selected: HashMap<PathBuf, Vec<PathBuf>>,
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
}

impl GitreeApp {
    pub fn new(cc: &eframe::CreationContext<'_>, open: impl Iterator<Item = PathBuf>) -> Self {
        let p: Persisted = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            .unwrap_or_default();
        cc.egui_ctx.all_styles_mut(set_style);
        let worker = Worker::spawn(cc.egui_ctx.clone(), MAX_COMMITS);
        let mut app = Self {
            p,
            repos: BTreeMap::new(),
            worker,
            selected_commit: None,
            scroll_to: None,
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
                    // Default: the main worktree is checked
                    self.p
                        .selected
                        .entry(root.clone())
                        .or_insert_with(|| vec![snap.worktrees[0].path.clone()]);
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
                        branch_tree(ui, s, sel);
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
                        let sel_paths =
                            self.p.selected.get(&snap.path).cloned().unwrap_or_default();
                        let selected_wts: Vec<usize> = snap
                            .worktrees
                            .iter()
                            .enumerate()
                            .filter(|(_, w)| sel_paths.contains(&w.path))
                            .map(|(i, _)| i)
                            .collect();
                        graph_view::show(
                            ui,
                            snap,
                            graph_view::ViewState {
                                selected_wts: &selected_wts,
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
