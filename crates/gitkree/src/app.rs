//! Application state and panels: projects/worktrees, graph, commit details.

use std::collections::{
    BTreeMap,
    BTreeSet,
    HashMap,
    HashSet,
};
use std::fs;
use std::iter;
use std::mem;
use std::path::{
    Path,
    PathBuf,
};

use eframe::egui::text::{
    LayoutJob,
    TextFormat,
};
use eframe::egui::{
    self,
    Color32,
    CursorIcon,
    Frame,
    Margin,
    Rangef,
    RichText,
    Stroke,
};
use git2::Oid;
use jiff::{
    Timestamp,
    tz::TimeZone,
};
use serde::{
    Deserialize,
    Serialize,
};

use crate::button::{
    self,
    CopyText,
    Hint,
};
use crate::commit_form::{
    Draft,
    Last,
    Place,
};
use crate::commit_menu::{
    self,
    CommitAction,
};
use crate::console;
use crate::dialog::{
    Dialog,
    Topic,
};
use crate::diff_view::{
    DiffMode,
    DiffText,
};
use crate::drag::{
    self,
    commits_name,
};
use crate::drop_zones;
use crate::folder_picker::FolderPicker;
use crate::graph_view::{
    self,
    ACTIVE,
};
use crate::icons;
use crate::message_edit::{
    self,
    Answer,
    Follow,
    MessageEdit,
    Target,
};
use crate::notifications::{
    Kind,
    Notification,
    Notifications,
};
use crate::options_dialog::{
    Example,
    Options,
    OptionsDialog,
};
use crate::project_order;
use crate::rebase_dialog::commits_text;
use crate::settings_dialog::Field;
use crate::side_panel::SidePanel;
use crate::sidebar::{
    self,
    ItemAction,
    PullOrder,
};
use crate::system_theme::SystemTheme;
use crate::theme;
use crate::touchpad::Touchpad;
use crate::worker::{
    AddedWorktree,
    Request,
    Response,
    SpawnError,
    Worker,
};
use gitkree_core::changes::{
    ChangeKind,
    ChangeSet,
    ChangedFile,
    CommitRange,
    FilesError,
    WorktreeStatus,
};
use gitkree_core::checkout::SwitchError;
use gitkree_core::commit;
use gitkree_core::delete;
use gitkree_core::delete_remote_branch;
use gitkree_core::fetch;
use gitkree_core::file_diff::{
    Context,
    DiffError,
    FileDiff,
    View,
    Whitespace,
};
use gitkree_core::git::{
    self,
    CommitRow,
    Item,
    ItemKind,
    LoadError,
    RepoSnapshot,
};
use gitkree_core::git_command::GitCommand;
use gitkree_core::graph;
use gitkree_core::names::{
    BranchName,
    RefName,
};
use gitkree_core::people::Person;
use gitkree_core::pick::{
    self,
    Picked,
};
use gitkree_core::pull;
use gitkree_core::push::{
    self,
    ForcePlan,
};
use gitkree_core::rebase::{
    Plan,
    Rebased,
    Refusal,
};
use gitkree_core::reset::{
    self,
    Order,
};
use gitkree_core::rewrite::{
    self,
    Edit,
};
use gitkree_core::settings::{
    Change,
    WriteError,
};
use gitkree_core::stage::{
    self,
    Action,
    Files,
};
use gitkree_core::{
    tag,
    undo,
    worktree,
};
use gitkree_exit::{
    OrError as _,
    OrNone as _,
};

/// The space for the number of the other co-authors.
const COUNTER_W: f32 = 40.0;
/// The first height of the description of a commit.
const DESCRIPTION_H: f32 = 12.0 * DESCRIPTION_ROW_H;
/// The lowest height of the description of a commit: less is not enough to read it.
const DESCRIPTION_MIN_H: f32 = 8.0 * DESCRIPTION_ROW_H;
/// The height that a high description leaves: its line, 3 lines of people and worktrees, a separator, the title of
/// the files and 5 files.
const DESCRIPTION_REST_H: f32 =
    9.0 * theme::ROW_H + 2.0 * (theme::MEDIUM + 2.0 * theme::SMALL) + theme::SMALL;
/// The same in a low window, which leaves 2 files.
const DESCRIPTION_REST_MIN_H: f32 = DESCRIPTION_REST_H - 3.0 * theme::ROW_H;
/// The height of a line of the description.
const DESCRIPTION_ROW_H: f32 = 20.0;
/// The name of the panel of the details.
const DETAILS: &str = "details";
/// The first width of the details.
const DETAILS_FIRST_W: f32 = 380.0;
/// The lowest width of the details.
const DETAILS_MIN_W: f32 = 280.0;
/// The width of the names of the details.
const DETAIL_W: f32 = 80.0;
/// The width of the button that fetches a project.
const FETCH_W: f32 = 80.0;
/// The height of the line that changes the height of the description.
const HANDLE_H: f32 = theme::MEDIUM;
/// The most lines of the titles of the marked commits.
const MARKED_ROWS: f32 = 8.0;
const MAX_COMMITS: usize = 20_000;
/// The space after the scroll bar of the sidebar: the border that changes the width would cover the bar.
const SCROLL_GAP: f32 = theme::TINY;
/// The name of the panel of the projects.
const SIDEBAR: &str = "projects";
/// The largest width that the sidebar takes by itself. The user can make it larger.
const SIDEBAR_FIT_W: f32 = 488.0;
/// The lowest width of the sidebar.
const SIDEBAR_MIN_W: f32 = 288.0;
/// The first width of the sidebar.
const SIDEBAR_W: f32 = 348.0;

pub(crate) struct GitkreeApp {
    /// project -> the colors of the rows, calculated one time for each load.
    colors: HashMap<PathBuf, Colors>,
    /// project -> its last `git` commands, or the equivalent of what libgit2 did.
    commands: HashMap<PathBuf, Vec<GitCommand>>,
    /// The dialog that is open.
    dialog: Option<Dialog>,
    /// The selected file. Its diff takes the place of the graph when it is shown.
    diff: Option<OpenDiff>,
    /// worktree -> the commit that the user writes. It does not stay after a restart.
    drafts: BTreeMap<PathBuf, Draft>,
    /// The message that the user changes in the details.
    edit: Option<MessageEdit>,
    /// The projects whose fetch is in progress.
    fetching: BTreeSet<PathBuf>,
    /// The files of the last commits that the details showed.
    files: Option<CommitFiles>,
    /// The selected commit after a change of its message, until the graph has its new id.
    follow: Option<Follow>,
    /// The project whose worktrees the worker reads at a regular interval.
    followed: Option<PathBuf>,
    /// A text field had the focus at the end of the last frame.
    is_typing: bool,
    /// The commits that the user selected together, the last one first. Empty for one commit.
    marked: Vec<Oid>,
    /// The selected commit at the end of the last frame of the graph.
    marked_shown: Option<Oid>,
    /// The notifications: the one on the screen, and the ones that wait.
    notifications: Notifications,
    picker: FolderPicker,
    repos: BTreeMap<PathBuf, RepoState>,
    /// The row of the graph to bring into the view with the least scroll.
    reveal_row: Option<usize>,
    /// The file list brings the selected file into the view: the keyboard selected it.
    reveals_file: bool,
    /// The data that stays after a restart.
    saved: Persisted,
    /// The row of the graph to show.
    scroll_to: Option<usize>,
    selected: Option<ChangeSet>,
    system_theme: SystemTheme,
    /// The branches that can get a new message for the last commit that the details showed.
    targets: Option<Targets>,
    touchpad: Touchpad,
    worker: Worker,
}

impl GitkreeApp {
    pub(crate) fn new<I>(cc: &eframe::CreationContext<'_>, open: I) -> Result<Self, SpawnError>
    where
        I: Iterator<Item = PathBuf>,
    {
        let saved: Persisted = match cc.storage {
            None => Persisted::default(),
            Some(storage) => eframe::get_value(storage, eframe::APP_KEY).unwrap_or_default(),
        };
        theme::set(&cc.egui_ctx);
        let mut system_theme = SystemTheme::follow(&cc.egui_ctx);
        if saved.options.theme.follows_system() {
            system_theme.wait();
        }
        theme::choose(&cc.egui_ctx, saved.options.theme);
        let worker = Worker::spawn(cc.egui_ctx.clone(), MAX_COMMITS).or_error()?;
        let mut app = Self {
            colors: HashMap::new(),
            commands: HashMap::new(),
            saved,
            repos: BTreeMap::new(),
            picker: FolderPicker::new(cc.egui_ctx.clone()),
            worker,
            selected: None,
            reveal_row: None,
            reveals_file: false,
            scroll_to: None,
            diff: None,
            dialog: None,
            is_typing: false,
            marked: Vec::new(),
            marked_shown: None,
            drafts: BTreeMap::new(),
            edit: None,
            fetching: BTreeSet::new(),
            files: None,
            follow: None,
            followed: None,
            notifications: Notifications::default(),
            system_theme,
            targets: None,
            touchpad: Touchpad::default(),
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
        self.selected = None;
        self.request_load(path);
    }

    /// Forgets the marked commits when the user selects something else.
    fn check_marks(&mut self, snap: &RepoSnapshot) {
        let selected = self.selected.as_ref().and_then(graph_view::selected_commit);
        self.marked = commit_menu::valid_marks(
            snap,
            mem::take(&mut self.marked),
            [self.marked_shown, selected],
        );
    }

    /// Closes the diff when the details do not show its changes any more.
    fn close_old_diff(&mut self, snap: Option<&RepoSnapshot>) {
        match snap {
            None => {}
            Some(loaded) => self.check_marks(loaded),
        }
        let selected = snap.and_then(|loaded| return self.shown_changes(loaded));
        self.diff = self.diff.take().filter(|diff| {
            return shows_diff(selected.as_ref(), &diff.change_set)
                && snap.is_some_and(|shown| {
                    return shown.path == diff.project && has_changes(shown, &diff.change_set);
                });
        });
    }

    fn commit_details(&mut self, ui: &mut egui::Ui, snap: &RepoSnapshot, oid: Oid) {
        let commit = match snap
            .index
            .get(&oid)
            .and_then(|&row| return snap.commits.get(row))
        {
            None => return,
            Some(commit) => commit,
        };
        self.load_targets(snap, commit.oid);
        // The id on the left, and the ids of the parents on the right
        ui.horizontal(|line| {
            commit_id(line, commit);
            let right = egui::Layout::right_to_left(egui::Align::Center);
            line.with_layout(right, |parents| self.parent_links(parents, snap, commit));
        });
        theme::separator(ui);
        self.commit_message(ui, snap, commit);
        // No space between the lines of the people and of the worktrees: they make one block
        ui.scope(|block| {
            let spacing = block.spacing_mut();
            spacing.item_spacing.y = 0.0;
            detail(block, "Author", |line| {
                person_and_date(line, &commit.author, commit.author_time);
            });
            detail(block, "Committer", |line| {
                person_and_date(line, &commit.committer, commit.time);
            });
            match commit.co_authors.as_slice() {
                [] => {}
                [first, others @ ..] => {
                    detail(block, "Co-author", |line| {
                        line.horizontal(|cell| co_author_names(cell, first, others));
                    });
                }
            }
            detail(block, "Worktrees", |line| {
                line.horizontal_wrapped(|cell| worktree_names(cell, snap, commit));
            })
            .on_hover_text("The worktrees whose HEAD contains this commit");
        });
        theme::separator(ui);
        self.commit_files(ui, &snap.path, CommitRange::one(commit.oid));
    }

    /// Shows the files that commits change together. A click on a file shows its diff.
    fn commit_files(&mut self, ui: &mut egui::Ui, project: &Path, range: CommitRange) {
        self.request_files(project, range);
        let open = self.diff.as_ref().map(|diff| return &diff.file);
        let reveal = self.reveals_file;
        let clicked = self
            .files
            .as_ref()
            .and_then(|files| return commit_files(ui, files, open, reveal));
        match clicked {
            None => {}
            Some(file) => self.toggle_diff(project, range.change_set(), file),
        }
    }

    /// Shows the message of a commit, or its text field, with a line below it.
    fn commit_message(&mut self, ui: &mut egui::Ui, snap: &RepoSnapshot, commit: &CommitRow) {
        let targets = self
            .targets
            .as_ref()
            .map_or_default(|found| return found.list.as_slice());
        let editing = self
            .edit
            .as_mut()
            .filter(|edit| return edit.commit() == commit.oid);
        let answer = match editing {
            None => {
                self.commit_title(ui, commit);
                if commit.description.is_empty() {
                    theme::separator(ui);
                    return;
                }
                ui.add_space(theme::SMALL);
                description(ui, commit, &mut self.saved.description_h);
                return;
            }
            Some(edit) => edit.show(ui, snap, targets, &commit.message),
        };
        theme::separator(ui);
        match answer {
            None => {}
            Some(Answer::Cancel) => self.edit = None,
            Some(Answer::Save(order)) => {
                self.worker.send(Request::Rewrite(snap.path.clone(), order));
            }
        }
    }

    /// The title of a commit, and the pencil that changes its message on the right, when a branch can get it.
    fn commit_title(&mut self, ui: &mut egui::Ui, commit: &CommitRow) {
        let can_edit = self
            .targets
            .as_ref()
            .is_some_and(|found| return !found.list.is_empty());
        if !can_edit {
            ui.heading(&commit.summary);
            return;
        }
        let place = ui.available_rect_before_wrap();
        // The icon ends at the end of the panel: the space around it goes out
        let right = place.right() + (button::ICON_W - button::ICON_FONT) / 2.0;
        let title = ui.scope(|line| {
            line.set_max_width(right - button::ICON_W - theme::SMALL - place.left());
            return line.heading(&commit.summary).rect;
        });
        // A long title has more than one line: the pencil is on the first one
        let line_h = ui.text_style_height(&egui::TextStyle::Heading);
        let first = title.inner.top() + line_h / 2.0;
        let button = egui::Rect::from_center_size(
            egui::pos2(right - button::ICON_W / 2.0, first),
            egui::vec2(button::ICON_W, button::HEIGHT),
        );
        // Out of the layout: the pencil does not make the line of the title higher
        let mut over = ui.new_child(egui::UiBuilder::new().max_rect(button));
        if button::icon(&mut over, icons::EDIT, false)
            .on_hover_text("Edit the message")
            .clicked()
        {
            self.edit = Some(MessageEdit::new(commit));
        }
    }

    fn details(&mut self, ui: &mut egui::Ui, snap: &RepoSnapshot) {
        self.follow_rewritten(snap);
        self.check_marks(snap);
        if !self.marked.is_empty() {
            self.marked_details(ui, snap);
            self.reveals_file = false;
            return;
        }
        // A refresh can remove the selected commit from the history (an amend, a rebase)
        let selected = self
            .selected
            .clone()
            .filter(|change_set| return has_changes(snap, change_set));
        match selected {
            None | Some(ChangeSet::Commits(_)) => {
                ui.label(RichText::new("Select a commit").weak());
            }
            Some(ChangeSet::Commit(oid)) => self.commit_details(ui, snap, oid),
            Some(
                ChangeSet::Staged(folder)
                | ChangeSet::Unstaged(folder)
                | ChangeSet::Worktree(folder),
            ) => self.worktree_details(ui, snap, &folder),
        }
        self.reveals_file = false;
    }

    /// Shows the drop buttons at their place, or at the bottom of the list when the place is below it.
    fn drop_buttons(&mut self, ctx: &egui::Context, place: Option<egui::Rect>, list: egui::Rect) {
        let (project, below) = match (self.saved.active.clone(), place) {
            (None, _) | (_, None) => return,
            (Some(project), Some(below)) => (project, below),
        };
        let shown = drop_zones::pinned(below, list);
        let dropped = match self.repos.get(&project) {
            None | Some(RepoState::Error(_) | RepoState::Loading) => None,
            Some(RepoState::Ready(snap)) => drop_zones::show(ctx, shown, snap),
        };
        self.open_dropped(&project, dropped);
    }

    /// The branch and the project of the example in the options.
    fn example(&self) -> Example {
        let state = self
            .saved
            .active
            .as_ref()
            .and_then(|project| return self.repos.get(project));
        match state {
            None | Some(RepoState::Error(_) | RepoState::Loading) => return Example::default(),
            Some(RepoState::Ready(snap)) => return Example::of(snap),
        }
    }

    /// Ends the change of a message. A refused change keeps the text of the user.
    fn finish_edit(&mut self, order: &rewrite::Order, new_tip: Option<Oid>) {
        let commit = match &order.edit {
            Edit::Message { commit, .. } => *commit,
            Edit::MoveDown(_) | Edit::MoveUp(_) | Edit::Revert { .. } | Edit::Squash { .. } => {
                return;
            }
        };
        match (
            self.edit.take_if(|edit| return edit.commit() == commit),
            new_tip,
        ) {
            (None, _) => {}
            (Some(mut edit), None) => {
                edit.fail();
                self.edit = Some(edit);
            }
            (Some(edit), Some(tip)) => self.follow = edit.follow(tip),
        }
    }

    /// Asks the worker to follow the active project, when the window has the focus.
    fn follow_active(&mut self, has_focus: bool) {
        let followed = self.saved.active.clone().filter(|_| return has_focus);
        if followed == self.followed {
            return;
        }
        self.followed.clone_from(&followed);
        self.worker.send(Request::Follow(followed));
    }

    /// Selects the new commit after a change of its message, when the graph has it.
    fn follow_rewritten(&mut self, snap: &RepoSnapshot) {
        let follow = match self.follow {
            None => return,
            Some(follow) => follow,
        };
        // The user selected something else
        if self.selected != Some(ChangeSet::Commit(follow.old)) {
            self.follow = None;
            return;
        }
        match follow.find(snap) {
            None => {}
            Some(found) => {
                self.selected = Some(ChangeSet::Commit(found));
                self.follow = None;
            }
        }
    }

    /// Reads the open diff again when the user changes its view: the whitespace or the context.
    fn follow_view(&mut self) {
        let wanted = view(&self.saved);
        match &mut self.diff {
            Some(diff) if diff.view != wanted => {
                diff.view = wanted;
                diff.state = DiffState::Loading;
                diff.load(&self.worker);
            }
            None | Some(_) => {}
        }
    }

    /// The line at the bottom of the window: the active project, the branch of its main worktree and
    /// the number of commits on the left, its folder on the right.
    fn footer(&mut self, ui: &mut egui::Ui) {
        let snap = match self
            .saved
            .active
            .as_ref()
            .and_then(|active| return self.repos.get(active))
        {
            None | Some(RepoState::Error(_) | RepoState::Loading) => {
                // The footer keeps its height without a project
                ui.label(" ");
                return;
            }
            Some(RepoState::Ready(snap)) => snap,
        };
        let commands = self.commands.get(&snap.path).map_or_default(Vec::as_slice);
        let mut action = None;
        let mut is_copied = false;
        ui.horizontal(|line| {
            // The text has its own spaces around each "·"
            line.spacing_mut().item_spacing.x = 0.0;
            line.label(RichText::new(format!("{}   ·   ", footer_text(snap))).weak());
            let mut folder_w = line.available_width();
            // The last command keeps the other half
            if !commands.is_empty() {
                folder_w /= 2.0;
            }
            line.scope(|folder| {
                folder.set_max_width(folder_w);
                action = folder_link(folder, &snap.path);
            });
            // A long command takes all the space after the folder
            line.add_space(theme::MEDIUM);
            let right = egui::Layout::right_to_left(egui::Align::Center);
            line.with_layout(right, |command| {
                is_copied = last_command(command, commands);
            });
        });
        if is_copied {
            let text = "Copied the git command".to_owned();
            let name = snap.name.clone();
            self.notifications
                .push(Notification::new(Kind::Info, name, text));
        }
        let result = match action {
            None => return,
            Some(FolderAction::Copy) => {
                ui.ctx().copy_text(snap.path.display().to_string());
                Some(Notice {
                    kind: Kind::Info,
                    text: "Copied the path of the folder".to_owned(),
                })
            }
            Some(FolderAction::Open) => open_folder(&snap.path),
        };
        match result {
            None => {}
            Some(notice) => {
                let name = snap.name.clone();
                self.notifications
                    .push(Notification::new(notice.kind, name, notice.text));
            }
        }
    }

    /// Shows the graph, with the colors of the branches.
    fn graph(&mut self, ui: &mut egui::Ui, snap: &RepoSnapshot) {
        self.check_marks(snap);
        let colors = self.colors.entry(snap.path.clone()).or_insert_with(|| {
            let masks = row_masks(snap);
            return Colors {
                lane_masks: graph::lane_masks(&snap.graph.rows, &masks, ACTIVE),
                masks,
            };
        });
        let uncommitted = uncommitted_rows(snap, ui.visuals());
        let (mut switch, mut action, mut dropped) = (None, None, None);
        graph_view::show(
            ui,
            snap,
            graph_view::ViewState {
                action: &mut action,
                dropped: &mut dropped,
                lane_masks: &colors.lane_masks,
                marked: &mut self.marked,
                masks: &colors.masks,
                reveal: &mut self.reveal_row,
                scroll_to: &mut self.scroll_to,
                selected: &mut self.selected,
                switch: &mut switch,
                uncommitted: &uncommitted,
            },
        );
        self.marked_shown = self.selected.as_ref().and_then(graph_view::selected_commit);
        // Not `open_dialog`: the snapshot is not in `repos` during the drawing of the graph
        self.dialog = dropped
            .map(|topic| return Dialog::open(&snap.path, snap, &self.saved.options, topic))
            .or_else(|| return self.dialog.take());
        match switch {
            None => {}
            Some(full) => self.switch_branch(snap, full),
        }
        match (action, &self.saved.active) {
            (None, _) | (_, None) => {}
            (Some(CommitAction::Run(order)), Some(project)) => {
                self.worker.send(Request::Rewrite(project.clone(), order));
            }
            (Some(CommitAction::Open(chosen)), Some(project)) => {
                self.dialog = Some(Dialog::open(project, snap, &self.saved.options, chosen));
            }
        }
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

    /// Hides the diff: the file stays selected.
    const fn hide_diff(&mut self) {
        match &mut self.diff {
            None => {}
            Some(diff) => diff.shown = false,
        }
    }

    /// Finds the branches that can get a new message for a commit, one time for each load.
    fn load_targets(&mut self, snap: &RepoSnapshot, commit: Oid) {
        let is_known = self
            .targets
            .as_ref()
            .is_some_and(|found| return found.commit == commit && found.project == snap.path);
        if !is_known {
            self.targets = Some(Targets {
                commit,
                list: message_edit::targets(snap, commit),
                project: snap.path.clone(),
            });
        }
    }

    /// The details of the commits that the user selected together: their titles, and the files that they change.
    fn marked_details(&mut self, ui: &mut egui::Ui, snap: &RepoSnapshot) {
        theme::title(ui, commits_text(self.marked.len()));
        marked_titles(ui, snap, &self.marked);
        theme::separator(ui);
        match commit_menu::range(snap, &self.marked) {
            None => {
                let text = "No common diff: the commits must follow each other";
                ui.label(RichText::new(text).weak());
            }
            Some(range) => self.commit_files(ui, &snap.path, range),
        }
    }

    /// Moves the selection with the keyboard: a row of the graph, or a file of the selection. Enter
    /// shows the diff of the selected file, or hides it.
    fn navigate(&mut self, snap: &RepoSnapshot, navigation: Navigation) {
        match navigation {
            Navigation::File(step) => self.navigate_file(snap, step),
            Navigation::Row(step) => self.navigate_row(snap, step),
            Navigation::Toggle => self.navigate_toggle(snap),
        }
    }

    /// Moves the selection of the active project with a key. The keys act on the selection of this
    /// frame, without the diff of an old selection.
    fn navigate_active(&mut self, key: Option<Navigation>) {
        let active = self.saved.active.clone();
        let taken = self.take_active_snapshot();
        self.close_old_diff(taken.as_deref());
        match (active, taken, key) {
            (Some(project), Some(snap), pressed) => {
                match pressed {
                    None => {}
                    Some(navigation) => self.navigate(&snap, navigation),
                }
                self.repos.insert(project, RepoState::Ready(snap));
            }
            (None, _, _) | (_, None, _) => {}
        }
    }

    /// Selects the file before or after the selected file. A shown diff follows the selection.
    fn navigate_file(&mut self, snap: &RepoSnapshot, step: Step) {
        let files = self.selection_files(snap);
        let current = self.diff.as_ref().map(OpenDiff::listed);
        let shown = self.diff.as_ref().is_some_and(|diff| return diff.shown);
        match neighbor_file(&files, current.as_ref(), step).and_then(|at| return files.get(at)) {
            None => {}
            Some(found) => {
                self.select_file(&snap.path, found.clone(), shown);
                self.reveals_file = true;
            }
        }
    }

    /// Selects the row before or after the selected row of the graph.
    fn navigate_row(&mut self, snap: &RepoSnapshot, step: Step) {
        match next_row(snap, self.selected.as_ref(), step) {
            None => {}
            Some(next) => {
                self.selected = Some(next.change_set);
                self.reveal_row = Some(next.row);
            }
        }
    }

    /// Shows the diff of the selected file, or hides it. Without a selected file, selects the first
    /// file and shows its diff.
    fn navigate_toggle(&mut self, snap: &RepoSnapshot) {
        if self.diff.is_some() {
            self.toggle_shown();
            return;
        }
        match self.selection_files(snap).into_iter().next() {
            None => {}
            Some(first) => {
                self.select_file(&snap.path, first, true);
                self.reveals_file = true;
            }
        }
    }

    /// Adds a notification with the name of the project.
    fn notify(&mut self, project: &Path, kind: Kind, text: String) {
        self.notify_with(project, kind, text, None);
    }

    /// Adds a notification with the name of the project, and the button that sends `undo`.
    fn notify_with(&mut self, project: &Path, kind: Kind, text: String, undo: Option<Request>) {
        let name = match self.repos.get(project) {
            Some(RepoState::Ready(snap)) => snap.name.clone(),
            None | Some(RepoState::Error(_) | RepoState::Loading) => project.display().to_string(),
        };
        self.notifications
            .push(Notification::new(kind, name, text).with_undo(undo));
    }

    /// Opens a dialog for a loaded project.
    fn open_dialog(&mut self, project: &Path, topic: Topic) {
        match self.repos.get(project) {
            None | Some(RepoState::Error(_) | RepoState::Loading) => {}
            Some(RepoState::Ready(snap)) => {
                self.dialog = Some(Dialog::open(project, snap, &self.saved.options, topic));
            }
        }
    }

    /// Opens the dialog of a drop on a button of the sidebar.
    fn open_dropped(&mut self, project: &Path, dropped: Option<Topic>) {
        match dropped {
            None => {}
            // One fetch or push of a project at a time: this dialog starts with a fetch
            Some(Topic::DeleteOnRemote(target)) if !self.fetching.insert(project.to_path_buf()) => {
                let text =
                    format!("No deletion of {target}: wait for the end of the fetch or push");
                self.notify(project, Kind::Error, text);
            }
            Some(topic) => self.open_dialog(project, topic),
        }
    }

    /// The ids of the parents of a commit, in a layout from right to left: the first parent stays
    /// on the left. A click on a parent selects it, when the history has it.
    fn parent_links(&mut self, ui: &mut egui::Ui, snap: &RepoSnapshot, commit: &CommitRow) {
        for (rank, parent) in commit.parents.iter().enumerate().rev() {
            let text = format!("{} {}", git::short_id(*parent), icons::PARENT);
            let hint = parent_hint(rank, commit.parents.len());
            match snap.graph_row(*parent) {
                None => {
                    ui.label(RichText::new(text).monospace().weak())
                        .on_hover_text(format!("{hint}, not loaded"));
                }
                Some(row) => {
                    let color = ui.visuals().strong_text_color();
                    let label = egui::Label::new(RichText::new(text).monospace().color(color))
                        .selectable(false)
                        .sense(egui::Sense::click());
                    let response = ui
                        .add(label)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(format!("{hint}: click to show it"));
                    if response.clicked() {
                        self.selected = Some(ChangeSet::Commit(*parent));
                        self.scroll_to = Some(row);
                    }
                }
            }
        }
    }

    /// Pulls a branch: the worker moves it forward, or a dialog asks to confirm the rebase. One fetch of a
    /// project at a time.
    fn pull(&mut self, project: PathBuf, order: PullOrder) {
        if !self.fetching.insert(project.clone()) {
            return;
        }
        let branch = order.branch;
        match order.rebase_onto {
            None => self.worker.send(Request::Pull(project, branch)),
            Some(onto) => self.open_dialog(&project, Topic::Pull { branch, onto }),
        }
    }

    /// Pushes a branch, when no fetch and no push of the project is in progress.
    fn push(&mut self, project: PathBuf, branch: BranchName) {
        if self.fetching.insert(project.clone()) {
            self.worker.send(Request::Push(project, branch));
        }
    }

    /// Keeps the result of a load. The user can remove a project during its load: its result is then
    /// ignored.
    fn receive(&mut self, response: Response) {
        match response {
            Response::Added(project, result) => self.receive_added(&project, &result),
            Response::Checked(project) => self.refresh_diff(&project),
            Response::Committed(project, worktree, result) => {
                self.receive_committed(&project, worktree, &result);
            }
            Response::DeletePlanned(project, branch, plan) => {
                self.receive_delete_plan(&project, &branch, plan);
            }
            Response::DeletePlannedOnRemote(project, target, plan) => {
                self.fetching.remove(&project);
                self.receive_remote_plan(&project, &target, plan);
            }
            Response::Deleted(project, branch, result) => {
                self.receive_deleted(&project, &branch, &result);
            }
            Response::DeletedOnRemote(project, plan, result) => {
                self.receive_pushed(&project, &result, deleted_on_remote_text(&plan, &result));
            }
            Response::Diff(project, change_set, file, shown_view, result) => {
                self.receive_diff(&project, &change_set, &file, shown_view, result);
            }
            Response::Failed(path, error) => {
                if self.saved.projects.contains(&path) {
                    self.repos.insert(path, RepoState::Error(error));
                }
            }
            Response::Fetched(project, result) => self.receive_fetched(&project, &result),
            Response::Files(project, range, result) => {
                self.receive_files(&project, range, result);
            }
            Response::ForcePlanned(project, branch, plan) => {
                self.receive_force_plan(&project, &branch, plan);
            }
            Response::Forced(project, plan, result) => {
                self.receive_pushed(&project, &result, forced_text(&plan, &result));
            }
            Response::Loaded(requested, snap) => {
                if self.saved.projects.contains(&requested) {
                    self.receive_snapshot(&requested, snap);
                }
            }
            Response::Picked(project, commits, branch, result) => {
                self.receive_picked(&project, &commits, &branch, &result);
            }
            Response::Planned(project, branch, onto, plan) => {
                self.receive_plan(
                    &project,
                    &branch,
                    &onto,
                    plan.map_err(pull::Refusal::Rebase),
                );
            }
            Response::Pruned(project, result) => self.receive_pruned(&project, &result),
            Response::PullPlanned(project, branch, onto, plan) => {
                self.fetching.remove(&project);
                self.receive_plan(&project, &branch, &onto, plan);
            }
            Response::Pulled(project, branch, result) => {
                self.receive_pulled(&project, &branch, &result);
            }
            Response::Pushed(project, branch, result) => {
                self.receive_pushed(&project, &result, pushed_text(&branch, &result));
            }
            Response::Ran(project, commands) => {
                if self.saved.projects.contains(&project) {
                    self.commands.insert(project, commands);
                }
            }
            Response::Rebased(project, plan, result) => {
                self.receive_rebase(&project, &plan, &result);
            }
            Response::Removed(project, folder, result) => {
                self.receive_removed(&project, &folder, &result);
            }
            Response::Reset(project, order, result) => {
                self.receive_reset(&project, &order, &result);
            }
            Response::Rewritten(project, order, result) => {
                self.receive_rewritten(&project, &order, &result);
            }
            Response::Set(project, change, result) => self.receive_set(&project, &change, &result),
            Response::Staged(project, result) => self.receive_stage(&project, &result),
            Response::Switched(project, result) => self.receive_switch(&project, &result),
            Response::Tagged(project, order, result) => {
                self.receive_tagged(&project, &order, &result);
            }
            Response::Undone(project, order, result) => {
                self.receive_undone(&project, &order, &result);
            }
        }
    }

    /// Shows the result of the creation of a worktree.
    fn receive_added(&mut self, project: &Path, result: &Result<AddedWorktree, SwitchError>) {
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(_) => Kind::Info,
        };
        self.notify(project, kind, added_text(result));
    }

    /// Shows the result of a commit. The form keeps the message of a commit that fails.
    fn receive_committed(
        &mut self,
        project: &Path,
        worktree: PathBuf,
        result: &Result<commit::Created, commit::Refusal>,
    ) {
        let error = result.as_ref().err().map(ToString::to_string);
        self.drafts.entry(worktree).or_default().finish(error);
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(_) => Kind::Info,
        };
        let undo = result
            .as_ref()
            .ok()
            .and_then(|created| return amend_undo(project, created));
        self.notify_with(project, kind, committed_text(result), undo);
    }

    /// Gives the plan of a deletion to the dialog that asked for it.
    fn receive_delete_plan(
        &mut self,
        project: &Path,
        branch: &BranchName,
        plan: Result<delete::Unmerged, delete::Refusal>,
    ) {
        match &mut self.dialog {
            None
            | Some(
                Dialog::DeleteOnRemote(_)
                | Dialog::Options(_)
                | Dialog::Push(_)
                | Dialog::Rebase(_)
                | Dialog::Remove(_)
                | Dialog::Reset(_)
                | Dialog::Rewrite(_)
                | Dialog::Setting(_)
                | Dialog::Tag(_)
                | Dialog::Worktree(_),
            ) => {}
            Some(Dialog::Delete(shown)) => shown.receive(project, branch, plan),
        }
    }

    /// Shows the result of the deletion of a branch.
    fn receive_deleted(
        &mut self,
        project: &Path,
        branch: &BranchName,
        result: &Result<Oid, delete::Refusal>,
    ) {
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(_) => Kind::Info,
        };
        self.notify(project, kind, deleted_text(branch, result));
    }

    /// Keeps the diff of a file, if the center still shows it with this whitespace.
    fn receive_diff(
        &mut self,
        project: &Path,
        change_set: &ChangeSet,
        file: &ChangedFile,
        shown_view: View,
        result: Result<FileDiff, DiffError>,
    ) {
        match &mut self.diff {
            Some(diff)
                if diff.change_set == *change_set
                    && diff.project == project
                    && diff.file == *file
                    && diff.view == shown_view =>
            {
                diff.state = match result {
                    Err(error) => DiffState::Error(error),
                    Ok(read) => DiffState::Ready(DiffText::new(read)),
                };
            }
            None | Some(_) => {}
        }
    }

    /// Shows the result of a fetch, and gives the button back.
    fn receive_fetched(&mut self, project: &Path, result: &Result<usize, fetch::Refusal>) {
        self.fetching.remove(project);
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(_) => Kind::Info,
        };
        self.notify(project, kind, fetched_text(result));
    }

    /// Keeps the files of the commits, if the details still show them.
    fn receive_files(
        &mut self,
        project: &Path,
        range: CommitRange,
        result: Result<Vec<ChangedFile>, FilesError>,
    ) {
        match &mut self.files {
            Some(files) if files.range == range && files.project == project => {
                files.state = match result {
                    Err(error) => FilesState::Error(error),
                    Ok(changed) => FilesState::Ready(changed),
                };
            }
            None | Some(_) => {}
        }
    }

    /// Gives the plan of a force push to its dialog, if the user did not close it.
    fn receive_force_plan(
        &mut self,
        project: &Path,
        branch: &BranchName,
        plan: Result<ForcePlan, push::Refusal>,
    ) {
        match &mut self.dialog {
            None
            | Some(
                Dialog::Delete(_)
                | Dialog::DeleteOnRemote(_)
                | Dialog::Options(_)
                | Dialog::Rebase(_)
                | Dialog::Remove(_)
                | Dialog::Reset(_)
                | Dialog::Rewrite(_)
                | Dialog::Setting(_)
                | Dialog::Tag(_)
                | Dialog::Worktree(_),
            ) => {}
            Some(Dialog::Push(shown)) => shown.receive(project, branch, plan),
        }
    }

    /// Shows the result of a cherry-pick.
    fn receive_picked(
        &mut self,
        project: &Path,
        commits: &[Oid],
        branch: &BranchName,
        result: &Result<Picked, pick::Refusal>,
    ) {
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(_) => Kind::Info,
        };
        let undo = result
            .as_ref()
            .ok()
            .map(|picked| return undo_to(project, branch, [picked.new_tip, picked.old_tip]));
        self.notify_with(project, kind, picked_text(commits, branch, result), undo);
    }

    /// Gives the plan to the dialog that asked for it.
    fn receive_plan(
        &mut self,
        project: &Path,
        branch: &BranchName,
        onto: &RefName,
        plan: Result<Plan, pull::Refusal>,
    ) {
        match &mut self.dialog {
            None
            | Some(
                Dialog::Delete(_)
                | Dialog::DeleteOnRemote(_)
                | Dialog::Options(_)
                | Dialog::Push(_)
                | Dialog::Remove(_)
                | Dialog::Reset(_)
                | Dialog::Rewrite(_)
                | Dialog::Setting(_)
                | Dialog::Tag(_)
                | Dialog::Worktree(_),
            ) => {}
            Some(Dialog::Rebase(shown)) => shown.receive(project, branch, onto, plan),
        }
    }

    /// Shows the result of the prune of the worktrees.
    fn receive_pruned(&mut self, project: &Path, result: &Result<usize, worktree::Refusal>) {
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(_) => Kind::Info,
        };
        self.notify(project, kind, pruned_text(result));
    }

    /// Shows the result of a pull, and gives the button of the fetch back.
    fn receive_pulled(
        &mut self,
        project: &Path,
        branch: &BranchName,
        result: &Result<pull::Pulled, pull::Refusal>,
    ) {
        self.fetching.remove(project);
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(_) => Kind::Info,
        };
        self.notify(project, kind, pulled_text(branch, result));
    }

    /// Shows the result of a push or of a deletion on a remote, and gives the button of the fetch back.
    fn receive_pushed<T, E>(&mut self, project: &Path, result: &Result<T, E>, text: String) {
        self.fetching.remove(project);
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(_) => Kind::Info,
        };
        self.notify(project, kind, text);
    }

    /// Shows the result of a rebase.
    fn receive_rebase(&mut self, project: &Path, plan: &Plan, result: &Result<Rebased, Refusal>) {
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(_) => Kind::Info,
        };
        let undo = result
            .as_ref()
            .ok()
            .map(|done| return undo_to(project, &plan.branch, [done.new_tip, plan.tip]));
        self.notify_with(project, kind, rebase_text(plan, result), undo);
    }

    /// Gives the plan of a deletion on a remote to its dialog, if the user did not close it.
    fn receive_remote_plan(
        &mut self,
        project: &Path,
        target: &delete_remote_branch::Target,
        plan: Result<delete_remote_branch::Plan, delete_remote_branch::Refusal>,
    ) {
        match &mut self.dialog {
            None
            | Some(
                Dialog::Delete(_)
                | Dialog::Options(_)
                | Dialog::Push(_)
                | Dialog::Rebase(_)
                | Dialog::Remove(_)
                | Dialog::Reset(_)
                | Dialog::Rewrite(_)
                | Dialog::Setting(_)
                | Dialog::Tag(_)
                | Dialog::Worktree(_),
            ) => {}
            Some(Dialog::DeleteOnRemote(shown)) => shown.receive(project, target, plan),
        }
    }

    /// Shows the result of the removal of a worktree.
    fn receive_removed(
        &mut self,
        project: &Path,
        folder: &Path,
        result: &Result<(), worktree::Refusal>,
    ) {
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(()) => Kind::Info,
        };
        self.notify(project, kind, removed_text(folder, result));
    }

    /// Shows the result of a soft reset.
    fn receive_reset(
        &mut self,
        project: &Path,
        order: &Order,
        result: &Result<(), reset::Refusal>,
    ) {
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(()) => Kind::Info,
        };
        let undo = result.as_ref().ok().map(|()| {
            let back = undo::Order {
                branch: order.branch.clone(),
                from: order.target,
                is_soft: true,
                to: order.tip,
            };
            return Request::Undo(project.to_path_buf(), back);
        });
        self.notify_with(project, kind, reset_text(order, result), undo);
    }

    /// Shows the result of a change in the history of a branch.
    fn receive_rewritten(
        &mut self,
        project: &Path,
        order: &rewrite::Order,
        result: &Result<Oid, rewrite::Refusal>,
    ) {
        self.finish_edit(order, result.as_ref().ok().copied());
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(_) => Kind::Info,
        };
        let undo = result
            .as_ref()
            .ok()
            .map(|new_tip| return undo_to(project, &order.branch, [*new_tip, order.tip]));
        self.notify_with(project, kind, rewritten_text(order, result), undo);
    }

    /// Shows the result of the change of a setting.
    fn receive_set(&mut self, project: &Path, change: &Change, result: &Result<(), WriteError>) {
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(()) => Kind::Info,
        };
        self.notify(project, kind, set_text(change, result));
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
        self.colors.remove(&root);
        self.targets = None;
        // The change can correct an error: the details then ask for the files again
        self.files = self.files.take().filter(|files| {
            return files.project != root || !matches!(files.state, FilesState::Error(_));
        });
        self.reload_diff(&snap);
        self.repos.insert(root, RepoState::Ready(snap));
    }

    /// Shows a refused change of the index. A change that works shows in the lists.
    fn receive_stage(&mut self, project: &Path, result: &Result<usize, stage::Refusal>) {
        match result {
            Err(refusal) => self.notify(
                project,
                Kind::Error,
                format!("No change of the index: {refusal}"),
            ),
            Ok(_) => {}
        }
    }

    /// Shows the result of a switch. A branch of another worktree shows the last commit of this
    /// worktree.
    fn receive_switch(&mut self, project: &Path, result: &Result<BranchName, SwitchError>) {
        let kind = match result {
            Err(SwitchError::CheckedOut(_, worktree)) => {
                let found = match self.repos.get(project) {
                    None | Some(RepoState::Error(_) | RepoState::Loading) => None,
                    Some(RepoState::Ready(snap)) => worktree_item(snap, worktree),
                };
                match found {
                    None => {}
                    Some(found_item) => {
                        self.selected = Some(ChangeSet::Commit(found_item.item.tip));
                        self.scroll_to = found_item.row;
                    }
                }
                Kind::Error
            }
            Err(_) => Kind::Error,
            Ok(_) => Kind::Info,
        };
        self.notify(project, kind, result_text(result));
    }

    /// Shows the result of the creation of a tag, and gives the button of the fetch back after its push.
    fn receive_tagged(
        &mut self,
        project: &Path,
        order: &tag::Order,
        result: &Result<(), tag::Refusal>,
    ) {
        if order.remote.is_some() {
            self.fetching.remove(project);
        }
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(()) => Kind::Info,
        };
        self.notify(project, kind, tagged_text(order, result));
    }

    /// Shows the result of an undo.
    fn receive_undone(
        &mut self,
        project: &Path,
        order: &undo::Order,
        result: &Result<(), undo::Refusal>,
    ) {
        let kind = match result {
            Err(_) => Kind::Error,
            Ok(()) => Kind::Info,
        };
        self.notify(project, kind, undone_text(order, result));
    }

    /// Reads the open diff again when its file is not committed: its text can be different.
    fn refresh_diff(&self, project: &Path) {
        match &self.diff {
            Some(diff) if diff.project == project && diff.change_set.worktree().is_some() => {
                diff.load(&self.worker);
            }
            None | Some(_) => {}
        }
    }

    /// Updates the open diff after a load. A commit does not change: only an error is asked again. A
    /// file that is not committed can have a new kind of change, or no change any more.
    fn reload_diff(&mut self, snap: &RepoSnapshot) {
        let mut diff = match self.diff.take_if(|diff| return diff.project == snap.path) {
            None => return,
            Some(diff) => diff,
        };
        let is_error = matches!(diff.state, DiffState::Error(_));
        let file = match &diff.change_set {
            ChangeSet::Commit(_) | ChangeSet::Commits(_) if is_error => {
                diff.state = DiffState::Loading;
                diff.load(&self.worker);
                self.diff = Some(diff);
                return;
            }
            ChangeSet::Commit(_) | ChangeSet::Commits(_) => Some(diff.file.clone()),
            ChangeSet::Staged(folder)
            | ChangeSet::Unstaged(folder)
            | ChangeSet::Worktree(folder) => worktree_changes(snap, folder)
                .and_then(|changes| {
                    return changes
                        .of(&diff.change_set)
                        .iter()
                        .find(|file| return file.path == diff.file.path);
                })
                .cloned(),
        };
        match file {
            None => {}
            Some(found) => {
                diff.file = found;
                self.diff = Some(diff);
                self.refresh_diff(&snap.path);
            }
        }
    }

    fn remove_project(&mut self, path: &Path) {
        self.saved.projects.retain(|project| return project != path);
        self.colors.remove(path);
        self.commands.remove(path);
        self.repos.remove(path);
        self.worker.send(Request::Forget(path.to_path_buf()));
        if self.saved.active.as_deref() == Some(path) {
            self.saved.active = self.saved.projects.first().cloned();
        }
    }

    /// Asks the worker for the files of the commits, one time.
    fn request_files(&mut self, project: &Path, range: CommitRange) {
        if self
            .files
            .as_ref()
            .is_some_and(|files| return files.range == range && files.project == project)
        {
            return;
        }
        self.files = Some(CommitFiles {
            project: project.to_path_buf(),
            range,
            state: FilesState::Loading,
        });
        self.worker
            .send(Request::Files(project.to_path_buf(), range));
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

    /// Selects a file of a change set. Its diff takes the place of the graph when it is `shown`.
    fn select_file(
        &mut self,
        project: &Path,
        ListedFile { change_set, file }: ListedFile,
        shown: bool,
    ) {
        let diff = OpenDiff {
            change_set,
            file,
            project: project.to_path_buf(),
            shown,
            state: DiffState::Loading,
            view: view(&self.saved),
        };
        diff.load(&self.worker);
        self.diff = Some(diff);
    }

    /// The files of the selection, in the order of the details: the files of a commit, or the unstaged
    /// then the staged files of a worktree. The files of a commit come when the worker read them.
    fn selection_files(&self, snap: &RepoSnapshot) -> Vec<ListedFile> {
        let shown = match self.shown_changes(snap) {
            None => return Vec::new(),
            Some(shown) => shown,
        };
        match &shown {
            ChangeSet::Commit(_) | ChangeSet::Commits(_) => {
                let files = self.files.as_ref().filter(|files| {
                    return files.range.change_set() == shown && files.project == snap.path;
                });
                return files.map_or_default(|files| return commit_file_list(files));
            }
            ChangeSet::Staged(folder)
            | ChangeSet::Unstaged(folder)
            | ChangeSet::Worktree(folder) => {
                let changes = worktree_changes(snap, folder).cloned().unwrap_or_default();
                let staged = changes.staged.into_iter().map(|file| {
                    return ListedFile {
                        change_set: ChangeSet::Staged(folder.clone()),
                        file,
                    };
                });
                let unstaged = changes.unstaged.into_iter().map(|file| {
                    return ListedFile {
                        change_set: ChangeSet::Unstaged(folder.clone()),
                        file,
                    };
                });
                return unstaged.chain(staged).collect();
            }
        }
    }

    /// Sends the request of a dialog. False when it must wait: the dialog then stays open.
    fn send_answer(&mut self, request: Option<Request>) -> bool {
        match request {
            None => {}
            Some(Request::DeleteOnRemote(project, plan)) => {
                self.fetching.insert(project.clone());
                self.worker.send(Request::DeleteOnRemote(project, plan));
            }
            Some(Request::ForcePush(project, plan)) => {
                self.fetching.insert(project.clone());
                self.worker.send(Request::ForcePush(project, plan));
            }
            // One fetch or push of a project at a time
            Some(Request::Tag(project, order))
                if order.remote.is_some() && !self.fetching.insert(project.clone()) =>
            {
                let text = format!(
                    "No tag {}: wait for the end of the fetch or push",
                    order.name
                );
                self.notify(&project, Kind::Error, text);
                return false;
            }
            Some(other) => self.worker.send(other),
        }
        return true;
    }

    /// Shows the open dialog, and sends its request to the worker.
    fn show_dialog(&mut self, ctx: &egui::Context) {
        let outcome = match &mut self.dialog {
            None => return,
            Some(shown) => shown.show(ctx),
        };
        match outcome.error {
            None => {}
            Some(refused) => self.notify(&refused.project, Kind::Error, refused.text),
        }
        let is_sent = self.send_answer(outcome.request);
        match outcome.options {
            None => {}
            Some(options) => self.saved.options = options,
        }
        if outcome.closes && is_sent {
            self.dialog = None;
        }
    }

    /// Activates a project, then selects the last commit of a branch or of a worktree, and scrolls to
    /// it.
    fn show_tip(&mut self, project: PathBuf, tip: Oid) {
        let row = match self.repos.get(&project) {
            Some(RepoState::Ready(snap)) => snap.graph_row(tip),
            None | Some(RepoState::Error(_) | RepoState::Loading) => None,
        };
        self.diff = None;
        self.saved.active = Some(project);
        self.selected = Some(ChangeSet::Commit(tip));
        self.scroll_to = row;
    }

    /// The changes that the details show: the ones of the marked commits together, else the selection. None when the
    /// marked commits do not follow each other.
    fn shown_changes(&self, snap: &RepoSnapshot) -> Option<ChangeSet> {
        if self.marked.is_empty() {
            return self.selected.clone();
        }
        return commit_menu::range(snap, &self.marked).map(CommitRange::change_set);
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        // The rows touch each other, and the sides of the panel
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.spacing_mut().scroll.bar_outer_margin = SCROLL_GAP;
        self.sidebar_header(ui);
        if self.saved.projects.is_empty() {
            Frame::new()
                .inner_margin(theme::PANEL_MARGIN)
                .show(ui, |empty| {
                    empty.label(
                        RichText::new("Add a repository, or drop a folder into the window.").weak(),
                    );
                });
        }

        let mut action = None;
        let mut place = None;
        let mut moved = None;
        let side = ui.max_rect();
        let shown = egui::ScrollArea::vertical().show(ui, |list| {
            let mut rows = Vec::new();
            for project in &self.saved.projects {
                let top = list.cursor().top();
                let state = self.repos.get(project);
                // An accordion: only the active project is open
                if self.saved.active.as_ref() != Some(project) {
                    action = project_title(list, project, state, false, false)
                        .or_else(|| return action.take());
                    rows.push(Rangef::new(top, list.min_rect().bottom()));
                    continue;
                }
                let is_fetching = self.fetching.contains(project);
                // Its own ids: the titles below do not change with its rows
                let card = list
                    .push_id(project, |inside| {
                        return project_card(inside, project, state, is_fetching);
                    })
                    .inner;
                action = card.action.or_else(|| return action.take());
                place = card.drop_place;
                rows.push(Rangef::new(top, list.min_rect().bottom()));
            }
            moved = project_order::show(list, &self.saved.projects, &rows, side);
        });
        match moved {
            None => {}
            Some(order) => {
                project_order::move_to(&mut self.saved.projects, &order.project, order.place);
            }
        }

        self.drop_buttons(ui.ctx(), place, shown.inner_rect);
        match action {
            None => {}
            Some(ProjectAction::Activate(project)) => {
                if self.saved.active.as_ref() != Some(&project) {
                    self.selected = None;
                }
                self.saved.active = Some(project);
            }
            Some(ProjectAction::Fetch(project)) => {
                self.fetching.insert(project.clone());
                self.worker.send(Request::Fetch(project));
            }
            // One fetch or push of a project at a time
            Some(ProjectAction::Open(project, Topic::ForcePush(_)))
                if self.fetching.contains(&project) => {}
            Some(ProjectAction::Open(project, topic)) => self.open_dialog(&project, topic),
            Some(ProjectAction::Pick(project, commits, branch)) => {
                self.worker.send(Request::Pick(project, commits, branch));
            }
            Some(ProjectAction::Prune(project)) => self.worker.send(Request::Prune(project)),
            Some(ProjectAction::Pull(project, order)) => self.pull(project, order),
            Some(ProjectAction::Push(project, branch)) => self.push(project, branch),
            Some(ProjectAction::Remove(project)) => self.remove_project(&project),
            Some(ProjectAction::Retry(project)) => self.retry(project),
            Some(ProjectAction::Show(project, tip)) => self.show_tip(project, tip),
            Some(ProjectAction::Switch(project, full)) => self.switch_in(project, full),
            Some(ProjectAction::SwitchIn(project, worktree, full)) => {
                self.worker.send(Request::Switch(project, worktree, full));
            }
        }
    }

    /// The top of the sidebar: the button that adds a repository, and the options. Its line is at the height of the one
    /// of the graph.
    fn sidebar_header(&mut self, ui: &mut egui::Ui) {
        ui.add_space(theme::PANEL_MARGIN.topf());
        ui.horizontal(|line| {
            let color = line.visuals().weak_text_color();
            let text = format!("{} Add repository…", icons::ADD);
            let add = line.add_enabled(!self.picker.is_open(), button::quiet(&text, color));
            if add.clicked() {
                self.picker.open();
            }
            let right = egui::Layout::right_to_left(egui::Align::Center);
            line.with_layout(right, |end| {
                // The icon ends where the texts of the rows end
                end.add_space(theme::SMALL);
                let gear = button::icon(end, icons::OPTIONS, false);
                if gear.on_hover_text("Options").clicked() {
                    let dialog = OptionsDialog::new(&self.saved.options, self.example());
                    self.dialog = Some(Dialog::Options(dialog));
                }
            });
        });
        ui.add_space(theme::HEADER_H - button::HEIGHT);
        let bottom = ui.cursor().top() - 0.5;
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        ui.painter().hline(ui.max_rect().x_range(), bottom, stroke);
    }

    /// Shows the sidebar in its panel, and gives the width of the panel.
    fn sidebar_panel(&mut self, ui: &mut egui::Ui, frame: Frame) -> f32 {
        let lowest = self.sidebar_width(ui);
        let side = SidePanel {
            first: SIDEBAR_W,
            lowest,
            name: SIDEBAR,
            panel: egui::Panel::left(SIDEBAR).frame(frame),
        };
        let mut chosen = self.saved.sidebar_w;
        let width = side.show(ui, &mut chosen, |panel| self.sidebar(panel));
        self.saved.sidebar_w = chosen;
        return width;
    }

    /// The lowest width of the sidebar: it shows the names of the active project without a cut, up to
    /// a limit.
    fn sidebar_width(&self, ui: &egui::Ui) -> f32 {
        let state = self
            .saved
            .active
            .as_ref()
            .and_then(|project| return self.repos.get(project));
        let content = match state {
            None | Some(RepoState::Error(_) | RepoState::Loading) => 0.0,
            Some(RepoState::Ready(snap)) => sidebar::content_width(ui, snap),
        };
        let sides = ui.spacing().scroll.allocated_width() + SCROLL_GAP;
        return (content + sides).clamp(SIDEBAR_MIN_W, SIDEBAR_FIT_W);
    }

    /// Asks the worker to switch the main worktree to a branch. The branch of the main worktree needs
    /// no switch.
    fn switch_branch(&self, snap: &RepoSnapshot, full: RefName) {
        let main_branch = snap
            .worktrees
            .first()
            .and_then(|main| return main.branch.as_ref());
        if main_branch.is_some_and(|branch| return full == branch.full()) {
            return;
        }
        let main = snap
            .worktrees
            .first()
            .map_or_else(|| return snap.path.clone(), |main| return main.path.clone());
        self.worker
            .send(Request::Switch(snap.path.clone(), main, full));
    }

    /// Switches the main worktree of a loaded project to a branch.
    fn switch_in(&mut self, project: PathBuf, full: RefName) {
        let snap = match self.repos.remove(&project) {
            None => return,
            Some(RepoState::Ready(snap)) => snap,
            Some(other) => {
                self.repos.insert(project, other);
                return;
            }
        };
        self.switch_branch(&snap, full);
        self.repos.insert(project, RepoState::Ready(snap));
    }

    /// Takes the snapshot of the active project out of the list. A project without a snapshot stays in
    /// the list.
    fn take_active_snapshot(&mut self) -> Option<Box<RepoSnapshot>> {
        let project = self.saved.active.as_ref().or_none()?;
        let state = self.repos.remove(project).or_none()?;
        match state {
            RepoState::Error(_) | RepoState::Loading => {
                self.repos.insert(project.clone(), state);
                return None;
            }
            RepoState::Ready(snap) => return Some(snap),
        }
    }

    /// Selects a file and shows its diff. A click on the selected file shows its diff or hides it.
    fn toggle_diff(&mut self, project: &Path, change_set: ChangeSet, file: ChangedFile) {
        let is_selected = self
            .diff
            .as_ref()
            .is_some_and(|open| return open.change_set == change_set && open.file == file);
        if is_selected {
            self.toggle_shown();
            return;
        }
        self.select_file(project, ListedFile { change_set, file }, true);
    }

    /// Shows the diff of the selected file, or hides it. The diff of a hidden file is read when it
    /// comes on the screen.
    fn toggle_shown(&mut self) {
        let wanted = view(&self.saved);
        match &mut self.diff {
            None => {}
            Some(diff) => {
                diff.shown = !diff.shown;
                // The file of a worktree can change while its diff is hidden
                if diff.view != wanted || diff.change_set.worktree().is_some() {
                    diff.view = wanted;
                    diff.state = DiffState::Loading;
                }
                if matches!(diff.state, DiffState::Loading | DiffState::Error(_)) {
                    diff.state = DiffState::Loading;
                    diff.load(&self.worker);
                }
            }
        }
    }

    /// The details of the changes of a worktree that are not committed.
    fn worktree_details(&mut self, ui: &mut egui::Ui, snap: &RepoSnapshot, folder: &Path) {
        theme::title(ui, "Uncommitted changes");
        ui.horizontal_wrapped(|line| {
            line.label(RichText::new("Worktree").weak());
            match uncommitted_rows(snap, line.visuals())
                .iter()
                .find(|row| return row.folder == folder)
            {
                None => {}
                Some(row) => {
                    line.label(RichText::new(row.name).color(row.color))
                        .on_hover_text(folder.display().to_string());
                }
            }
        });
        theme::separator(ui);
        let changes = worktree_changes(snap, folder).cloned().unwrap_or_default();
        let draft = self.drafts.entry(folder.to_path_buf()).or_default();
        let place = commit_place(snap, folder, draft.is_amend());
        // A change of the index during the hooks would go in the commit
        let can_stage = !draft.is_running();
        let lists = [
            (
                ChangeSet::Unstaged(folder.to_path_buf()),
                "Not staged",
                Action::Stage,
            ),
            (
                ChangeSet::Staged(folder.to_path_buf()),
                "Staged",
                Action::Unstage,
            ),
        ];
        // Before the lists: their length does not move it
        let committed = draft.show(ui, folder, &place);
        theme::separator(ui);
        let mut clicked = None;
        for (change_set, title, action) in lists {
            let files = changes.of(&change_set);
            if files.is_empty() {
                continue;
            }
            let open = self
                .diff
                .as_ref()
                .filter(|diff| return diff.change_set == change_set)
                .map(|diff| return &diff.file);
            let list = FileList {
                action: can_stage.then_some(action),
                change_set: &change_set,
                files,
                max_height: list_height(ui, &changes, action),
                reveals_open: self.reveals_file,
                title,
            };
            let found = file_list(ui, &list, open);
            clicked = clicked.or_else(|| {
                return found.map(|click| return (change_set.clone(), action, click));
            });
        }
        match committed {
            None => {}
            Some(wanted) => {
                let worktree = folder.to_path_buf();
                self.worker
                    .send(Request::Commit(snap.path.clone(), worktree, wanted));
            }
        }
        match clicked {
            None => {}
            Some((change_set, _, ListClick::Open(file))) => {
                self.toggle_diff(&snap.path, change_set, file);
            }
            Some((_, action, ListClick::Stage(files))) => {
                let order = stage::Order {
                    action,
                    files,
                    worktree: folder.to_path_buf(),
                };
                self.worker.send(Request::Stage(snap.path.clone(), order));
            }
        }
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
        self.follow_active(ctx.input(|input| return input.focused));
        self.touchpad.continue_glide(ctx);
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.system_theme.correct(raw_input);
        self.touchpad.correct(raw_input);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.saved);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // An open dialog keeps the keys
        if self.dialog.is_none() {
            // `Esc` in a text field only leaves the field
            if !self.is_typing && escapes_diff(ui.ctx()) {
                self.hide_diff();
            }
            self.navigate_active(navigation_key(ui.ctx()));
        }
        let panel_frame = Frame::side_top_panel(ui.style()).inner_margin(theme::PANEL_MARGIN);
        // The footer takes the full width of the window
        let footer_h = egui::Panel::bottom("footer")
            .frame(Frame::side_top_panel(ui.style()).inner_margin(theme::FOOTER_MARGIN))
            .show(ui, |panel| self.footer(panel))
            .response
            .rect
            .height();

        self.sidebar_panel(ui, panel_frame.inner_margin(0));

        // Take the active snapshot out for a short time, so that the panels
        // can borrow `self` as mutable.
        let active = self.saved.active.clone();
        let taken = self.take_active_snapshot();

        match &taken {
            None => {}
            Some(snap) => {
                let side = SidePanel {
                    first: DETAILS_FIRST_W,
                    lowest: DETAILS_MIN_W,
                    name: DETAILS,
                    panel: egui::Panel::right(DETAILS).frame(panel_frame),
                };
                let mut chosen = self.saved.details_w;
                side.show(ui, &mut chosen, |panel| self.details(panel, snap));
                self.saved.details_w = chosen;
            }
        }
        self.close_old_diff(taken.as_deref());

        egui::CentralPanel::default()
            .frame(Frame::central_panel(ui.style()).inner_margin(theme::PANEL_MARGIN))
            .show(ui, |panel| {
                match &self.diff {
                    Some(diff) if diff.shown => {
                        let commits = self.marked.len();
                        if diff_panel(panel, diff, commits, &mut self.saved) {
                            self.hide_diff();
                        }
                        self.follow_view();
                        return;
                    }
                    None | Some(_) => {}
                }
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
        drag::ghost(ui.ctx());

        match (active, taken) {
            (None, _) | (_, None) => {}
            (Some(project), Some(snap)) => {
                self.repos.insert(project, RepoState::Ready(snap));
            }
        }
        self.show_dialog(ui.ctx());
        // The open dialog shows the theme before the user saves it
        let shown = self.dialog.as_ref().and_then(Dialog::theme);
        theme::choose(ui.ctx(), shown.unwrap_or(self.saved.options.theme));
        self.is_typing = ui.ctx().egui_wants_keyboard_input();
        match self.notifications.show(ui.ctx(), footer_h) {
            None => {}
            Some(undo) => self.worker.send(undo),
        }
    }
}

enum DiffState {
    Error(DiffError),
    Loading,
    Ready(DiffText),
}

enum FilesState {
    Error(FilesError),
    Loading,
    Ready(Vec<ChangedFile>),
}

/// What the user asks with the folder in the footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FolderAction {
    Copy,
    Open,
}

/// What the user does in a list of files.
enum ListClick {
    /// Shows or hides the diff of a file.
    Open(ChangedFile),
    /// Stages or unstages files: the action of the list.
    Stage(Files),
}

/// What a key asks: move in the rows of the graph, move in the files, or show the diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Navigation {
    /// ← and →: the file before or after the selected file.
    File(Step),
    /// ↑ and ↓: the row before or after the selected row.
    Row(Step),
    /// Enter: shows the diff of the selected file, or hides it.
    Toggle,
}

/// What the user asks for with the title of a project.
enum ProjectAction {
    Activate(PathBuf),
    /// Fetch the remotes of a project.
    Fetch(PathBuf),
    /// Open a dialog for a project.
    Open(PathBuf, Topic),
    /// Apply commits of a project on a local branch, the oldest first.
    Pick(PathBuf, Vec<Oid>, BranchName),
    /// Forget the worktrees of a project whose folder is missing.
    Prune(PathBuf),
    /// Pull a branch of a project.
    Pull(PathBuf, PullOrder),
    /// Push a branch of a project.
    Push(PathBuf, BranchName),
    Remove(PathBuf),
    /// Load a project again after an error.
    Retry(PathBuf),
    /// Show the last commit of a branch or of a worktree of a project.
    Show(PathBuf, Oid),
    /// Switch the main worktree of a project to a branch.
    Switch(PathBuf, RefName),
    /// Switch a worktree of a project to a branch: the folder of the worktree, and the full name of
    /// the branch.
    SwitchIn(PathBuf, PathBuf, RefName),
}

enum RepoState {
    Error(LoadError),
    Loading,
    Ready(Box<RepoSnapshot>),
}

/// A move to the item before or after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Back,
    Forward,
}

/// How the UI shows a kind of change.
struct ChangeLabel {
    color: Color32,
    icon: &'static str,
    name: &'static str,
}

/// The colors of the rows of a project: bit k of a mask is the color k of the branches.
struct Colors {
    /// For each row, the masks of the lanes at its top.
    lane_masks: Vec<Vec<u64>>,
    masks: Vec<u64>,
}

/// The files that commits change together.
struct CommitFiles {
    project: PathBuf,
    range: CommitRange,
    state: FilesState,
}

/// A list of files of a change set, with its title and the most height that it takes.
struct FileList<'files> {
    /// The button of each row and of the title: none for the files of a commit.
    action: Option<Action>,
    change_set: &'files ChangeSet,
    files: &'files [ChangedFile],
    max_height: f32,
    /// The list brings the open file into the view.
    reveals_open: bool,
    title: &'static str,
}

/// A file of a list, and the list that has it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ListedFile {
    change_set: ChangeSet,
    file: ChangedFile,
}

/// A row of the graph, and what it selects: the uncommitted changes of a worktree, or a commit.
struct NextRow {
    change_set: ChangeSet,
    row: usize,
}

/// The kind and the text of a notification.
struct Notice {
    kind: Kind,
    text: String,
}

/// The selected file, and its diff.
struct OpenDiff {
    change_set: ChangeSet,
    file: ChangedFile,
    project: PathBuf,
    /// The diff takes the place of the graph. A hidden diff keeps the file selected.
    shown: bool,
    state: DiffState,
    /// The whitespace and the context of the diff that the worker reads.
    view: View,
}

impl OpenDiff {
    fn listed(&self) -> ListedFile {
        return ListedFile {
            change_set: self.change_set.clone(),
            file: self.file.clone(),
        };
    }

    /// Asks the worker to read the diff, when it is on the screen.
    fn load(&self, worker: &Worker) {
        if self.shown {
            worker.send(self.request());
        }
    }

    /// The request that reads this diff.
    fn request(&self) -> Request {
        return Request::Diff(
            self.project.clone(),
            self.change_set.clone(),
            self.file.clone(),
            self.view,
        );
    }
}

/// The data that stays after a restart (eframe saves it).
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Persisted {
    active: Option<PathBuf>,
    /// The height of the description of a commit that the user chose.
    description_h: Option<f32>,
    /// The width of the details that the user chose.
    details_w: Option<f32>,
    diff_mode: DiffMode,
    /// The diffs hide the changes of the whitespace and the blank lines.
    hides_whitespace: bool,
    options: Options,
    /// The diffs show all the lines of the file.
    shows_file: bool,
    /// In the order of the sidebar.
    projects: Vec<PathBuf>,
    /// The width of the sidebar that the user chose.
    sidebar_w: Option<f32>,
}

/// What the frame of the open project gives.
struct ProjectCard {
    action: Option<ProjectAction>,
    /// The place of the drop buttons.
    drop_place: Option<egui::Rect>,
}

/// The row of a file, and a click on its button.
struct RowResponse {
    acted: bool,
    row: egui::Response,
}

/// The branches that can get a new message for a commit.
struct Targets {
    commit: Oid,
    list: Vec<Target>,
    project: PathBuf,
}

/// The item of a worktree, and the row of its last commit.
struct WorktreeItem<'snap> {
    item: &'snap Item,
    row: Option<usize>,
}

/// The small button that stages or unstages the file of a row.
fn action_button(ui: &mut egui::Ui, action: Action) -> egui::Response {
    let button = icons::stage_button(action);
    return ui
        .add(egui::Button::new(button.icon).frame(false))
        .on_hover_text(button.hint);
}

/// The commits of the branches that a worktree has: its last commit and its first parents.
fn active_commits(snap: &RepoSnapshot) -> HashSet<Oid> {
    let mut found = HashSet::new();
    for head in snap
        .worktrees
        .iter()
        .filter_map(|worktree| return worktree.head)
    {
        let mut next = snap.commit(head);
        while let Some(commit) = next.filter(|commit| return found.insert(commit.oid)) {
            next = commit
                .parents
                .first()
                .and_then(|parent| return snap.commit(*parent));
        }
    }
    return found;
}

/// The text of the result of the creation of a worktree.
fn added_text(result: &Result<AddedWorktree, SwitchError>) -> String {
    match result {
        Err(error) => return format!("No worktree: {error}"),
        Ok(added) => {
            let folder = added.folder.display();
            return format!("Created the worktree {folder} for {}", added.branch);
        }
    }
}

/// The undo of an amend: the old commit comes back, and the files of the amend are staged again.
fn amend_undo(project: &Path, created: &commit::Created) -> Option<Request> {
    let back = undo::Order {
        branch: created.branch.clone(),
        from: created.oid,
        is_soft: true,
        to: created.amended.or_none()?,
    };
    return Some(Request::Undo(project.to_path_buf(), back));
}

fn change_label(visuals: &egui::Visuals, kind: ChangeKind) -> ChangeLabel {
    let (name, color) = match kind {
        ChangeKind::Added => ("Added", Color32::from_rgb(0x5c, 0xb8, 0x5c)),
        ChangeKind::Deleted => ("Deleted", Color32::from_rgb(0xe0, 0x5a, 0x5a)),
        ChangeKind::Modified => ("Modified", Color32::from_rgb(0xd4, 0xa0, 0x3f)),
        ChangeKind::Renamed => ("Renamed", Color32::from_rgb(0x4e, 0x9a, 0xf1)),
    };
    return ChangeLabel {
        color: theme::readable(visuals, color),
        icon: icons::change_icon(kind),
        name,
    };
}

/// The first co-author, and a counter of the others. Their names are on the counter.
fn co_author_names(ui: &mut egui::Ui, first: &Person, others: &[Person]) {
    let counter = format!("+{}", others.len());
    if others.is_empty() {
        person_name(ui, first);
        return;
    }
    // The counter stays visible after a long name
    ui.scope(|name| {
        name.set_max_width((name.available_width() - COUNTER_W).max(0.0));
        person_name(name, first);
    });
    let names: Vec<String> = others.iter().map(person_text).collect();
    ui.label(RichText::new(counter).weak())
        .on_hover_text(names.join("\n"));
}

const fn command_origin(command: &GitCommand) -> &'static str {
    if command.is_run() {
        return "run by git";
    }
    return "equivalent command: gitkree did it with libgit2";
}

/// The files of the commits with their change set, when the worker read them.
fn commit_file_list(commit: &CommitFiles) -> Vec<ListedFile> {
    match &commit.state {
        FilesState::Error(_) | FilesState::Loading => return Vec::new(),
        FilesState::Ready(files) => {
            return files
                .iter()
                .map(|file| {
                    return ListedFile {
                        change_set: commit.range.change_set(),
                        file: file.clone(),
                    };
                })
                .collect();
        }
    }
}

/// Shows the files of the commits, and gives the one that the user clicks.
fn commit_files(
    ui: &mut egui::Ui,
    commit: &CommitFiles,
    open: Option<&ChangedFile>,
    reveals_open: bool,
) -> Option<ChangedFile> {
    match &commit.state {
        FilesState::Error(error) => {
            ui.colored_label(ui.visuals().error_fg_color, error.to_string());
            return None;
        }
        FilesState::Loading => {
            ui.spinner();
            return None;
        }
        FilesState::Ready(files) => {
            let list = FileList {
                action: None,
                change_set: &commit.range.change_set(),
                files,
                max_height: f32::INFINITY,
                reveals_open,
                title: "Files",
            };
            let click = file_list(ui, &list, open).or_none()?;
            return opened(click);
        }
    }
}

/// The short id of a commit. A click copies the full id.
fn commit_id(ui: &mut egui::Ui, commit: &CommitRow) -> egui::Response {
    let full = commit.oid.to_string();
    let text = CopyText {
        action: "Click to copy the full id",
        hints: vec![Hint {
            note: None,
            text: full.clone(),
        }],
        shown: &commit.short,
    };
    return button::copy(ui, &text, || return full);
}

/// The text after a number of commits that is cut.
fn commit_limit(is_truncated: bool) -> String {
    if is_truncated {
        return format!(" (limited to {MAX_COMMITS})");
    }
    return String::new();
}

/// Where the commit of a worktree goes. Only an amend needs to know if a remote has the last commit.
fn commit_place<'snap>(snap: &'snap RepoSnapshot, folder: &Path, is_amend: bool) -> Place<'snap> {
    let worktree = match snap
        .worktrees
        .iter()
        .find(|worktree| return worktree.path == folder)
    {
        None => return Place::default(),
        Some(worktree) => worktree,
    };
    let last = worktree
        .head
        .and_then(|oid| return snap.commit(oid))
        .map(|commit| {
            return Last {
                is_pushed: is_amend
                    && snap
                        .items_with(commit.oid)
                        .iter()
                        .any(|item| return item.kind == ItemKind::RemoteBranch),
                message: &commit.message,
                oid: commit.oid,
            };
        });
    return Place {
        branch: worktree.branch.as_ref(),
        has_staged: !worktree.changes.staged.is_empty(),
        last,
    };
}

/// The text of the result of a commit. The messages of a hook can be long: the form shows them all.
fn committed_text(result: &Result<commit::Created, commit::Refusal>) -> String {
    match result {
        Err(refusal) => {
            let messages = refusal.to_string();
            return format!("No commit: {}", messages.lines().last().unwrap_or_default());
        }
        Ok(created) => {
            let id = git::short_id(created.oid);
            if created.amended.is_some() {
                return format!("Amended the last commit of {}: {id}", created.branch);
            }
            return format!("Committed {id} on {}", created.branch);
        }
    }
}

/// What the diffs show around the changes.
const fn context(shows_file: bool) -> Context {
    if shows_file {
        return Context::File;
    }
    return Context::Changes;
}

/// The tooltip of the button that shows all the file.
const fn context_hint(shows_file: bool) -> &'static str {
    if shows_file {
        return "Show only the lines near the changes";
    }
    return "Show all the lines of the file";
}

/// The commands on one line for a shell: nothing runs before the user presses Enter.
fn copied_commands(commands: &[GitCommand]) -> String {
    let lines: Vec<String> = commands
        .iter()
        .map(|command| return command.full())
        .collect();
    return lines.join(" && ");
}

/// The time of a commit, then its day. Empty when the time is out of range.
fn date_text(seconds: i64) -> String {
    return Timestamp::from_second(seconds).map_or_default(|time| {
        return time
            .to_zoned_datetime(TimeZone::system())
            .strftime("%H:%M, %Y-%m-%d")
            .to_string();
    });
}

/// The text of a deletion on a remote. It gives the command that brings the branch back.
fn deleted_on_remote_text(
    plan: &delete_remote_branch::Plan,
    result: &Result<(), delete_remote_branch::Refusal>,
) -> String {
    let target = &plan.target;
    match result {
        Err(refusal) => return format!("No deletion of {target}: {refusal}"),
        Ok(()) => {
            let id = git::short_id(plan.tip);
            return format!(
                "Deleted {target}. It was at {id}: git push {} {id}:refs/heads/{} brings it back",
                target.remote, target.branch
            );
        }
    }
}

/// The text of a deletion. It gives the command that brings the branch back.
fn deleted_text(branch: &BranchName, result: &Result<Oid, delete::Refusal>) -> String {
    match result {
        Err(refusal) => return format!("No deletion of {branch}: {refusal}"),
        Ok(tip) => {
            let id = git::short_id(*tip);
            return format!(
                "Deleted {branch}. It was at {id}: git branch {branch} {id} brings it back"
            );
        }
    }
}

/// The description of a commit. The user changes its height with the line below it. A small space
/// makes it lower, but the height that the user chose stays for a larger space.
fn description(ui: &mut egui::Ui, commit: &CommitRow, chosen: &mut Option<f32>) {
    let space = ui.available_height();
    // In a low window, the files count more than the lowest height
    let low = (space - DESCRIPTION_REST_MIN_H).clamp(DESCRIPTION_ROW_H, DESCRIPTION_MIN_H);
    let max_height = (space - DESCRIPTION_REST_H).max(low);
    let height = description_height(*chosen, max_height);
    let line = ui.visuals().widgets.noninteractive.bg_stroke;
    let margin = Margin {
        left: 8,
        ..Margin::ZERO
    };
    let shown = Frame::new().inner_margin(margin).show(ui, |frame| {
        return egui::ScrollArea::vertical()
            .id_salt(commit.oid)
            .auto_shrink([false, true])
            .min_scrolled_height(height)
            .max_height(height)
            .show(frame, |area| {
                let text = RichText::new(&commit.description);
                return area.label(text.line_height(Some(DESCRIPTION_ROW_H)));
            });
    });
    // The line on the left separates the description from the title
    let rect = shown.response.rect;
    let bar = Stroke::new(2.0, line.color);
    ui.painter().vline(rect.left() + 1.0, rect.y_range(), bar);
    let (shown_h, text_h) = (shown.inner.inner_rect.height(), shown.inner.content_size.y);
    let size = egui::vec2(ui.available_width(), HANDLE_H);
    // A short description has nothing to hide: its line does not move
    if text_h <= DESCRIPTION_MIN_H {
        theme::separator(ui);
        return;
    }
    let (place, handle) = ui.allocate_exact_size(size, egui::Sense::drag());
    let handle = handle.on_hover_cursor(CursorIcon::ResizeVertical);
    let moved = handle.drag_delta().y;
    // The space after the text stays empty: the height that the user chose before stays
    if moved < 0.0 || (moved > 0.0 && shown_h < text_h) {
        *chosen = Some(description_height(Some(shown_h + moved), max_height));
    }
    let stroke = match (handle.dragged(), handle.hovered()) {
        (false, false) => line,
        (true, _) | (_, true) => ui.visuals().widgets.active.fg_stroke,
    };
    ui.painter()
        .hline(place.x_range(), place.center().y, stroke);
}

/// The height of the description: the one that the user chose, in the space.
fn description_height(chosen: Option<f32>, max_height: f32) -> f32 {
    return chosen
        .unwrap_or(DESCRIPTION_H)
        .clamp(DESCRIPTION_MIN_H.min(max_height), max_height);
}

/// A line of the details: its name, then its content. Gives the name.
fn detail(ui: &mut egui::Ui, name: &str, content: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    return ui
        .horizontal_top(|line| {
            let size = egui::vec2(DETAIL_W, line.spacing().interact_size.y);
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            let label = line.allocate_ui_with_layout(size, layout, |cell| {
                cell.set_min_width(DETAIL_W);
                return cell.label(RichText::new(name).weak());
            });
            content(line);
            return label.inner;
        })
        .inner;
}

/// Shows the diff of a file in the center, and tells if the user closes it. The buttons change the
/// mode and the whitespace of the diffs in `saved`. `commits` is the number of the marked commits.
fn diff_panel(ui: &mut egui::Ui, diff: &OpenDiff, commits: usize, saved: &mut Persisted) -> bool {
    let ChangeLabel { color, icon, name } = change_label(ui.visuals(), diff.file.kind);
    let size = egui::vec2(ui.available_width(), theme::ROW_H);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let is_closed = ui
        .allocate_ui_with_layout(size, layout, |right| {
            let is_closed = diff_tools(right, saved);
            // The path takes the space that is left
            let left = egui::Layout::left_to_right(egui::Align::Center);
            right.with_layout(left, |title| {
                title
                    .label(RichText::new(icon).color(color))
                    .on_hover_text(name);
                if commits > 1 {
                    title.label(RichText::new(commits_text(commits)).weak());
                }
                title.add(egui::Label::new(path_text(title, &diff.file)).truncate());
            });
            return is_closed;
        })
        .inner;
    theme::separator(ui);
    match &diff.state {
        DiffState::Error(error) => {
            ui.colored_label(ui.visuals().error_fg_color, error.to_string());
        }
        DiffState::Loading => {
            ui.spinner();
        }
        // Each file has its own scroll position
        DiffState::Ready(text) => {
            ui.push_id((&diff.change_set, &diff.file.path), |body| {
                text.show(body, diff.file.kind, saved.diff_mode);
            });
        }
    }
    return is_closed;
}

/// The buttons of a diff, from the right: they have the same height, and a line between two groups. Tells if the
/// user closes the diff.
fn diff_tools(ui: &mut egui::Ui, saved: &mut Persisted) -> bool {
    ui.spacing_mut().item_spacing.x = theme::TINY;
    let is_closed = button::icon(ui, icons::CLOSE, false)
        .on_hover_text("Close (Esc)")
        .clicked();
    tool_line(ui);
    let file = button::icon(ui, icons::FULL_FILE, saved.shows_file);
    if file.on_hover_text(context_hint(saved.shows_file)).clicked() {
        saved.shows_file = !saved.shows_file;
    }
    let toggle = button::icon(ui, icons::WHITESPACE, saved.hides_whitespace);
    if toggle
        .on_hover_text(whitespace_hint(saved.hides_whitespace))
        .clicked()
    {
        saved.hides_whitespace = !saved.hides_whitespace;
    }
    tool_line(ui);
    for (mode, icon, hint) in [
        (
            DiffMode::Split,
            icons::SPLIT,
            "Split: the old text on the left",
        ),
        (DiffMode::Unified, icons::UNIFIED, "Unified: one column"),
    ] {
        let button = button::icon(ui, icon, saved.diff_mode == mode);
        if button.on_hover_text(hint).clicked() {
            saved.diff_mode = mode;
        }
    }
    ui.add_space(theme::SMALL);
    return is_closed;
}

/// Keeps the place of the drop buttons under the items of the project, during a drag that has some.
fn drop_place(ui: &mut egui::Ui, state: Option<&RepoState>) -> Option<egui::Rect> {
    let snap = match state {
        None | Some(RepoState::Error(_) | RepoState::Loading) => return None,
        Some(RepoState::Ready(snap)) => snap,
    };
    let height = drop_zones::height(ui.ctx(), snap).or_none()?;
    return Some(sidebar::section(ui, |part| {
        let size = egui::vec2(part.available_width(), height);
        return part.allocate_exact_size(size, egui::Sense::hover()).0;
    }));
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
            return center.colored_label(center.visuals().error_fg_color, error.to_string());
        }
        Some(RepoState::Loading) => return center.spinner(),
    });
}

/// Tells if the user closes the diff with the keyboard. Call it before the panels: with an open menu,
/// `Esc` closes only the menu.
fn escapes_diff(ctx: &egui::Context) -> bool {
    return !egui::Popup::is_any_open(ctx)
        && ctx.input(|input| return input.key_pressed(egui::Key::Escape));
}

/// Shows the button that fetches the remotes, and tells if the user clicks it. A spinner replaces it during
/// a fetch, with the same width.
fn fetch_button(ui: &mut egui::Ui, is_fetching: bool) -> bool {
    let size = [FETCH_W, theme::TITLE_H];
    if is_fetching {
        ui.add_sized(size, egui::Spinner::new())
            .on_hover_text("git fetch is in progress");
        return false;
    }
    // The color of the name, on the same background
    let color = ui.visuals().selection.stroke.color;
    return ui
        .add_sized(
            size,
            button::quiet(&format!("{} fetch", icons::FETCH), color),
        )
        .on_hover_text("git fetch --all --prune")
        .clicked();
}

/// The text of the result of a fetch.
fn fetched_text(result: &Result<usize, fetch::Refusal>) -> String {
    match result {
        Err(refusal) => return format!("Fetch failed: {refusal}"),
        Ok(0) => return "Fetched: nothing new".to_owned(),
        Ok(1) => return "Fetched: 1 branch changed".to_owned(),
        Ok(count) => return format!("Fetched: {count} branches changed"),
    }
}

/// Shows the files of a change set, and gives the one that the user clicks. Only the visible rows are
/// drawn: a commit can change thousands of files.
fn file_list(
    ui: &mut egui::Ui,
    list: &FileList<'_>,
    open: Option<&ChangedFile>,
) -> Option<ListClick> {
    let files = list.files;
    let mut clicked = None;
    ui.horizontal(|line| {
        line.label(RichText::new(format!("{} ({})", list.title, files.len())).strong());
        let all = list.action.map(|action| {
            let right = egui::Layout::right_to_left(egui::Align::Center);
            return line
                .with_layout(right, |end| {
                    return end.add(button::normal(icons::stage_all(action)));
                })
                .inner;
        });
        if all.is_some_and(|response| return response.clicked()) {
            clicked = Some(ListClick::Stage(Files::All));
        }
    });
    ui.scope(|block| {
        block.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::both()
            .id_salt(("files", list.change_set))
            .auto_shrink([false, false])
            .max_height(list.max_height)
            .show_rows(block, theme::ROW_H, files.len(), |rows, range| {
                let position = open.filter(|_| return list.reveals_open).and_then(|shown| {
                    return files.iter().position(|file| return file == shown);
                });
                match position {
                    None => {}
                    Some(row) => graph_view::reveal_row(rows, range.start, row, theme::ROW_H),
                }
                for file in files.get(range).unwrap_or_default() {
                    let shown = file_row(rows, file, open == Some(file), list.action);
                    if shown.acted {
                        clicked = Some(ListClick::Stage(Files::One(file.clone())));
                    }
                    if shown.row.clicked() {
                        clicked = Some(ListClick::Open(file.clone()));
                    }
                }
            });
    });
    return clicked;
}

/// Draws one row of the file list, with the button of the action of the list. Its height must be
/// [`theme::ROW_H`]: the list calculates the visible rows with it.
fn file_row(
    ui: &mut egui::Ui,
    file: &ChangedFile,
    is_open: bool,
    action: Option<Action>,
) -> RowResponse {
    let ChangeLabel { color, icon, name } = change_label(ui.visuals(), file.kind);
    ui.spacing_mut().interact_size.y = theme::ROW_H;
    let background = ui.painter().add(egui::Shape::Noop);
    let mut button = None;
    let row = ui
        .horizontal(|line| {
            button = action.map(|act| return action_button(line, act));
            if button.is_none() {
                line.add_space(theme::SMALL);
            }
            // A text that can be selected takes the clicks of the row
            for text in [
                RichText::new(icon).color(color),
                RichText::new(file_text(file)),
            ] {
                line.add(egui::Label::new(text).extend().selectable(false));
            }
        })
        .response;
    let right = row.rect.right().max(ui.clip_rect().right());
    // The row starts after the button: the later widget takes the click
    let left = button
        .as_ref()
        .map_or_else(|| return row.rect.left(), |shown| return shown.rect.right());
    let rect = row.rect.with_max_x(right).with_min_x(left);
    let response = ui
        .interact(rect, ui.scope_id().with(&file.path), egui::Sense::click())
        .on_hover_text(name)
        .on_hover_cursor(CursorIcon::PointingHand);
    let visuals = ui.visuals();
    let tint = match (is_open, response.hovered()) {
        (true, _) => visuals.selection.bg_fill.gamma_multiply(0.5),
        (false, true) => visuals.widgets.hovered.weak_bg_fill,
        (false, false) => Color32::TRANSPARENT,
    };
    ui.painter().set(
        background,
        egui::Shape::rect_filled(rect, theme::RADIUS, tint),
    );
    return RowResponse {
        acted: button.is_some_and(|shown| return shown.clicked()),
        row: response,
    };
}

/// The path of a file, with the old one before it when the file has a new name.
fn file_text(file: &ChangedFile) -> String {
    let path = file.path.display();
    return file.old_path.as_ref().map_or_else(
        || return path.to_string(),
        |old_path| return format!("{} → {path}", old_path.display()),
    );
}

/// Draws the folder of the project as a link, and gives what the user asks: a click opens the folder
/// in the file manager, and the menu of a right-click copies its path.
fn folder_link(ui: &mut egui::Ui, path: &Path) -> Option<FolderAction> {
    let text = RichText::new(path.display().to_string()).weak();
    let response = ui
        .add(
            egui::Label::new(text)
                .truncate()
                .sense(egui::Sense::click()),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Open the folder. Right-click to copy its path.");
    if response.hovered() {
        // The line under the text tells that it is a link
        let rect = response.rect;
        let stroke = Stroke::new(1.0, ui.visuals().weak_text_color());
        ui.painter().hline(rect.x_range(), rect.bottom(), stroke);
    }
    let mut action = response.clicked().then_some(FolderAction::Open);
    response.context_menu(|menu| {
        theme::menu_rows(menu);
        if menu.button("Copy path").clicked() {
            action = Some(FolderAction::Copy);
            menu.close();
        }
    });
    return action;
}

/// The text on the left of the footer: the name of the project, the branch of its main worktree
/// and the number of its commits.
fn footer_text(snap: &RepoSnapshot) -> String {
    let branch = snap
        .worktrees
        .first()
        .and_then(git::WorktreeInfo::head_text)
        .unwrap_or("no commit");
    let count = snap.commits.len();
    let limit = commit_limit(snap.truncated);
    return format!("{}   ·   {branch}   ·   {count} commits{limit}", snap.name);
}

/// The text of the result of a force push. It gives the old commit of the remote, to undo the push.
fn forced_text(plan: &ForcePlan, result: &Result<(), push::Refusal>) -> String {
    match result {
        Err(refusal) => return format!("No force push of {}: {refusal}", plan.branch),
        Ok(()) => {
            return format!(
                "Force pushed {}: {}. {} was at {}",
                plan.branch,
                commits_text(plan.commits),
                plan.remote,
                git::short_id(plan.old)
            );
        }
    }
}

/// Tells if the snapshot still has these changes.
fn has_changes(snap: &RepoSnapshot, change_set: &ChangeSet) -> bool {
    match change_set {
        ChangeSet::Commit(oid) => return snap.index.contains_key(oid),
        ChangeSet::Commits(range) => {
            return [range.newest, range.oldest]
                .iter()
                .all(|oid| return snap.index.contains_key(oid));
        }
        ChangeSet::Staged(folder) | ChangeSet::Unstaged(folder) | ChangeSet::Worktree(folder) => {
            return worktree_changes(snap, folder).is_some_and(|changes| {
                return match change_set {
                    ChangeSet::Commit(_) | ChangeSet::Commits(_) | ChangeSet::Worktree(_) => {
                        !changes.is_empty()
                    }
                    ChangeSet::Staged(_) | ChangeSet::Unstaged(_) => {
                        !changes.of(change_set).is_empty()
                    }
                };
            });
        }
    }
}

/// Draws the last `git` command of the project from the right, and tells if the user copies it. The full command is
/// in the tooltip.
fn last_command(ui: &mut egui::Ui, commands: &[GitCommand]) -> bool {
    let last = match commands.last() {
        None => return false,
        Some(last) => last,
    };
    let mut shown = last.short();
    let others = commands.len().saturating_sub(1);
    if others > 0 {
        shown = format!("{shown}  +{others}");
    }
    let text = CopyText {
        action: "Click to copy the full command",
        hints: commands
            .iter()
            .map(|command| {
                return Hint {
                    note: Some(command_origin(command)),
                    text: command.full(),
                };
            })
            .collect(),
        shown: &shown,
    };
    return button::copy(ui, &text, || return copied_commands(commands)).clicked();
}

/// The most height of a list of a worktree, from the space that is left. The staged files are under the ones that are
/// not staged, which take half of the space at most.
fn list_height(ui: &egui::Ui, changes: &WorktreeStatus, action: Action) -> f32 {
    let space = ui.available_height().max(0.0);
    let title_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y * 2.0;
    if action == Action::Unstage {
        return (space - title_h).max(theme::ROW_H);
    }
    if changes.staged.is_empty() {
        return f32::INFINITY;
    }
    let rows_h =
        f32::from(u16::try_from(changes.unstaged.len()).unwrap_or(u16::MAX)) * theme::ROW_H;
    // A long path adds a horizontal bar, which takes its own height
    let bar_h = ui.spacing().scroll.allocated_width();
    return (rows_h + bar_h).min((space / 2.0 - title_h).max(theme::ROW_H));
}

/// The ids and the summaries of the marked commits, on some lines at most: a longer list scrolls.
fn marked_titles(ui: &mut egui::Ui, snap: &RepoSnapshot, marked: &[Oid]) {
    ui.scope(|block| {
        block.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt("marked")
            .auto_shrink([false, true])
            .max_height(MARKED_ROWS * theme::ROW_H)
            .show_rows(block, theme::ROW_H, marked.len(), |rows, range| {
                rows.spacing_mut().interact_size.y = theme::ROW_H;
                for commit in marked
                    .get(range)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|oid| return snap.commit(*oid))
                {
                    rows.horizontal(|line| {
                        line.label(RichText::new(&commit.short).monospace().weak());
                        line.add(egui::Label::new(&commit.summary).truncate());
                    });
                }
            });
    });
}

/// Gives the move that a key asks, and takes the key. A text field or an open menu keeps the keys.
fn navigation_key(ctx: &egui::Context) -> Option<Navigation> {
    let has_modifier = ctx.input(|input| return !input.modifiers.is_none());
    if has_modifier || egui::Popup::is_any_open(ctx) || ctx.egui_wants_keyboard_input() {
        return None;
    }
    let keys = [
        (egui::Key::ArrowDown, Navigation::Row(Step::Forward)),
        (egui::Key::ArrowLeft, Navigation::File(Step::Back)),
        (egui::Key::ArrowRight, Navigation::File(Step::Forward)),
        (egui::Key::ArrowUp, Navigation::Row(Step::Back)),
        (egui::Key::Enter, Navigation::Toggle),
    ];
    return ctx.input_mut(|input| {
        return keys
            .into_iter()
            .find(|(key, _)| return input.consume_key(egui::Modifiers::NONE, *key))
            .map(|(_, navigation)| return navigation);
    });
}

/// The position of the file before or after the `current` file. Without a current file, the first
/// step forward gives the first file. The list does not go round.
fn neighbor_file(files: &[ListedFile], current: Option<&ListedFile>, step: Step) -> Option<usize> {
    let position =
        current.and_then(|file| return files.iter().position(|found| return found == file));
    match (position, step) {
        (None, Step::Back) => return None,
        (None, Step::Forward) => return (!files.is_empty()).then_some(0),
        (Some(at), Step::Back) => return at.checked_sub(1),
        (Some(at), Step::Forward) => {
            return Some(at.saturating_add(1)).filter(|next| return *next < files.len());
        }
    }
}

/// The row before or after the selection. Without a selection, a step gives the first row. The rows do not go round.
fn next_row(snap: &RepoSnapshot, selected: Option<&ChangeSet>, step: Step) -> Option<NextRow> {
    let current = selected.and_then(|change_set| return row_of(snap, change_set));
    let row = match (current, step) {
        (None, _) => 0,
        (Some(at), Step::Back) => at.checked_sub(1).or_none()?,
        (Some(at), Step::Forward) => at.saturating_add(1),
    };
    let change_set = match row.checked_sub(snap.uncommitted.len()) {
        None => snap
            .uncommitted
            .get(row)
            .and_then(|uncommitted| return snap.worktrees.get(uncommitted.worktree))
            .map(|worktree| return ChangeSet::Worktree(worktree.path.clone())),
        Some(position) => snap
            .commits
            .get(position)
            .map(|commit| return ChangeSet::Commit(commit.oid)),
    };
    return change_set.map(|found| {
        return NextRow {
            change_set: found,
            row,
        };
    });
}

/// Opens the folder in the file manager of the system, without waiting for it. Gives the
/// notification of an error.
fn open_folder(path: &Path) -> Option<Notice> {
    match open::that_detached(path) {
        Err(error) => {
            let text = format!("Cannot open the folder: {error}");
            console::error(&format!("{text} ({})", path.display()));
            return Some(Notice {
                kind: Kind::Error,
                text,
            });
        }
        Ok(()) => return None,
    }
}

/// The file of a click that opens a diff. The files of a commit have no other click.
fn opened(click: ListClick) -> Option<ChangedFile> {
    match click {
        ListClick::Open(file) => return Some(file),
        ListClick::Stage(_) => return None,
    }
}

/// The tooltip of a parent: the first parent of a merge is the branch that it goes on.
fn parent_hint(rank: usize, count: usize) -> String {
    match (count, rank) {
        (0 | 1, _) => return "Parent".to_owned(),
        (_, 0) => return "First parent".to_owned(),
        (_, _) => return format!("Parent {}", rank.saturating_add(1)),
    }
}

/// The path of a file: its name stands out from its folder.
fn path_text(ui: &egui::Ui, file: &ChangedFile) -> LayoutJob {
    let text = file_text(file);
    let name_at = text
        .rfind('/')
        .map_or(0, |slash| return slash.saturating_add(1));
    let (folder, name) = text.split_at_checked(name_at).unwrap_or(("", &text));
    let mut job = LayoutJob::default();
    let visuals = ui.visuals();
    for (part, color) in [
        (folder, visuals.weak_text_color()),
        (name, visuals.strong_text_color()),
    ] {
        let format = TextFormat::simple(egui::TextStyle::Body.resolve(ui.style()), color);
        job.append(part, 0.0, format);
    }
    return job;
}

/// The name of a person on the left, and the date on the right.
fn person_and_date(ui: &mut egui::Ui, person: &Person, seconds: i64) {
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, layout, |right| {
        right.label(RichText::new(date_text(seconds)).weak());
        let left = egui::Layout::left_to_right(egui::Align::Center);
        right.with_layout(left, |name| person_name(name, person));
    });
}

/// The name of a person. Its email is on the name.
fn person_name(ui: &mut egui::Ui, person: &Person) {
    ui.add(egui::Label::new(&person.name).truncate())
        .on_hover_text(person_text(person));
}

/// The name and the email of a person. A co-author can have no email.
fn person_text(person: &Person) -> String {
    if person.email.is_empty() {
        return person.name.clone();
    }
    return format!("{} <{}>", person.name, person.email);
}

/// The text of the result of a cherry-pick. It gives the old commit of the branch, to undo it.
fn picked_text(
    commits: &[Oid],
    branch: &BranchName,
    result: &Result<Picked, pick::Refusal>,
) -> String {
    match result {
        Err(refusal) => return format!("No cherry-pick on {branch}: {refusal}"),
        Ok(picked) => {
            return format!(
                "Applied {} on {branch}. It was at {}",
                commits_name(commits),
                git::short_id(picked.old_tip)
            );
        }
    }
}

/// Adds the project to what the user asks for with one of its items.
fn project_action(project: PathBuf, asked: ItemAction) -> ProjectAction {
    match asked {
        ItemAction::Open(topic) => return ProjectAction::Open(project, topic),
        ItemAction::Pick(commits, branch) => {
            return ProjectAction::Pick(project, commits, branch);
        }
        ItemAction::Prune => return ProjectAction::Prune(project),
        ItemAction::Pull(order) => return ProjectAction::Pull(project, order),
        ItemAction::Push(branch) => return ProjectAction::Push(project, branch),
        ItemAction::Show(tip) => return ProjectAction::Show(project, tip),
        ItemAction::Switch(full) => return ProjectAction::Switch(project, full),
        ItemAction::SwitchIn(worktree, full) => {
            return ProjectAction::SwitchIn(project, worktree, full);
        }
    }
}

/// Shows the items of a project, its error or its load, and gives what the user asks for.
fn project_body(
    ui: &mut egui::Ui,
    project: &Path,
    state: Option<&RepoState>,
) -> Option<ProjectAction> {
    match state {
        None | Some(RepoState::Loading) => {
            sidebar::section(ui, |part| {
                part.horizontal(|line| {
                    line.spinner();
                    line.label("Loading…");
                });
            });
            return None;
        }
        Some(RepoState::Error(error)) => {
            return sidebar::section(ui, |part| {
                part.colored_label(part.visuals().error_fg_color, error.to_string());
                return part
                    .add(button::normal("Retry"))
                    .clicked()
                    .then(|| return ProjectAction::Retry(project.to_path_buf()));
            });
        }
        Some(RepoState::Ready(snap)) => {
            return sidebar::project_items(ui, snap)
                .map(|asked| return project_action(project.to_path_buf(), asked));
        }
    }
}

/// Shows the open project on one background: its title, then its items.
fn project_card(
    ui: &mut egui::Ui,
    project: &Path,
    state: Option<&RepoState>,
    is_fetching: bool,
) -> ProjectCard {
    let band = Frame::new().fill(ui.visuals().selection.bg_fill);
    let shown = Frame::new()
        .fill(ui.visuals().window_fill)
        .show(ui, |card| {
            card.spacing_mut().item_spacing.y = 0.0;
            let title = band.show(card, |line| {
                return project_title(line, project, state, true, is_fetching);
            });
            return ProjectCard {
                action: project_body(card, project, state).or(title.inner),
                drop_place: drop_place(card, state),
            };
        });
    // No line on the sides: the card touches them
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let rect = shown.response.rect;
    ui.painter()
        .hline(rect.x_range(), rect.bottom() - 0.5, stroke);
    return shown.inner;
}

/// Shows the name of a project over the available width, and gives what the user asks for. A click opens
/// the project, and closes the others.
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
    // The same look when it is open: only the frame changes
    let mut text = theme::strong(&title).color(ui.visuals().strong_text_color());
    // The error itself shows only when the project is open
    if matches!(state, Some(RepoState::Error(_))) {
        text = text.color(ui.visuals().error_fg_color);
    }
    // The empty text on the right puts the name on the left
    // No line around it in a theme with more contrast: the title touches the sides
    let button = egui::Button::selectable(is_active, text)
        .corner_radius(0)
        .right_text("")
        .stroke(Stroke::NONE)
        .sense(egui::Sense::click_and_drag())
        .truncate();
    // Its own id: the words before it come and go
    let response = ui
        .push_id("name", |name| {
            return name.add_sized([name.available_width(), theme::TITLE_H], button);
        })
        .inner;
    project_order::start(&response, &title, project);
    return response
        .on_hover_text(project.display().to_string())
        .clicked()
        .then(|| return ProjectAction::Activate(project.to_path_buf()));
}

/// Shows the line of a project: its name, and the buttons of the open project. "fetch" needs a remote, "add origin"
/// shows when there is no `origin`, and "remove" shows under the pointer.
fn project_title(
    ui: &mut egui::Ui,
    project: &Path,
    state: Option<&RepoState>,
    is_active: bool,
    is_fetching: bool,
) -> Option<ProjectAction> {
    let remotes = match state {
        Some(RepoState::Ready(snap)) if is_active => Some(&snap.settings.remotes),
        None | Some(RepoState::Error(_) | RepoState::Loading | RepoState::Ready(_)) => None,
    };
    let size = egui::vec2(ui.available_width(), theme::TITLE_H);
    // From the right: the name takes the width that the buttons leave
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    return ui
        .allocate_ui_with_layout(size, layout, |line| {
            let is_pointed = line.rect_contains_pointer(line.max_rect());
            let has_remote = remotes.is_some_and(|names| return !names.is_empty());
            let fetch = (has_remote && fetch_button(line, is_fetching))
                .then(|| return ProjectAction::Fetch(project.to_path_buf()));
            let has_no_origin = remotes.is_some_and(|names| {
                return !names.iter().any(|name| return name.as_str() == "origin");
            });
            let add = (has_no_origin && title_word(line, "add origin", "Give the URL of origin"))
                .then(|| {
                    let topic = Topic::Setting(Field::Origin);
                    return ProjectAction::Open(project.to_path_buf(), topic);
                });
            let hint = "Remove the project from the list: its folder stays";
            let remove = (is_active && is_pointed && title_word(line, "remove", hint))
                .then(|| return ProjectAction::Remove(project.to_path_buf()));
            return project_header(line, project, state, is_active)
                .or(fetch)
                .or(add)
                .or(remove);
        })
        .inner;
}

/// The text of the result of the prune of the worktrees.
fn pruned_text(result: &Result<usize, worktree::Refusal>) -> String {
    match result {
        Err(refusal) => return format!("No prune: {refusal}"),
        Ok(count) => return format!("Pruned {count} missing worktrees"),
    }
}

/// The text of the result of a pull. It gives the old commit, to undo it.
fn pulled_text(branch: &BranchName, result: &Result<pull::Pulled, pull::Refusal>) -> String {
    match result {
        Err(refusal) => return format!("No pull of {branch}: {refusal}"),
        Ok(pulled) if pulled.commits == 0 => return format!("Pulled {branch}: nothing new"),
        Ok(pulled) => {
            return format!(
                "Pulled {branch}: {}. It was at {}",
                commits_text(pulled.commits),
                git::short_id(pulled.old)
            );
        }
    }
}

/// The text of the result of a push.
fn pushed_text(branch: &BranchName, result: &Result<usize, push::Refusal>) -> String {
    match result {
        Err(refusal) => return format!("No push of {branch}: {refusal}"),
        Ok(0) => return format!("Pushed {branch}: nothing new"),
        Ok(count) => return format!("Pushed {branch}: {}", commits_text(*count)),
    }
}

/// The text of the result of a rebase. It gives the old commit, to undo the rebase.
fn rebase_text(plan: &Plan, result: &Result<Rebased, Refusal>) -> String {
    match result {
        Err(refusal) => return format!("No rebase of {}: {refusal}", plan.branch),
        Ok(done) => {
            return format!(
                "Rebased {} onto {}: {}. It was at {}",
                plan.branch,
                plan.onto.short(),
                commits_text(done.commits),
                git::short_id(plan.tip)
            );
        }
    }
}

/// The text of the result of the removal of a worktree.
fn removed_text(folder: &Path, result: &Result<(), worktree::Refusal>) -> String {
    match result {
        Err(refusal) => return format!("No removal of {}: {refusal}", folder.display()),
        Ok(()) => return format!("Removed the worktree {}", folder.display()),
    }
}

/// The text of the result of a soft reset. It gives the old commit, to undo it.
fn reset_text(order: &Order, result: &Result<(), reset::Refusal>) -> String {
    match result {
        Err(refusal) => return format!("No reset of {}: {refusal}", order.branch),
        Ok(()) => {
            return format!(
                "Reset {} to {}. It was at {}",
                order.branch,
                git::short_id(order.target),
                git::short_id(order.tip)
            );
        }
    }
}

/// The text of the result of a switch.
fn result_text(result: &Result<BranchName, SwitchError>) -> String {
    match result {
        Err(error) => return format!("No switch: {error}"),
        Ok(local) => return format!("Switched to {local}"),
    }
}

/// The text of the result of a change in the history of a branch. It gives the old commit, to undo it.
fn rewritten_text(order: &rewrite::Order, result: &Result<Oid, rewrite::Refusal>) -> String {
    let branch = &order.branch;
    let (done, name) = match &order.edit {
        Edit::Message { commit, .. } => (
            format!("Changed the message of {}", git::short_id(*commit)),
            "new message",
        ),
        Edit::MoveDown(commit) => (format!("Moved {} down", git::short_id(*commit)), "move"),
        Edit::MoveUp(commit) => (format!("Moved {} up", git::short_id(*commit)), "move"),
        Edit::Revert { commit, .. } => (format!("Reverted {}", git::short_id(*commit)), "revert"),
        Edit::Squash { newest, oldest, .. } => (
            format!(
                "Squashed {} to {}",
                git::short_id(*oldest),
                git::short_id(*newest)
            ),
            "squash",
        ),
    };
    match result {
        Err(refusal) => return format!("No {name} on {branch}: {refusal}"),
        Ok(_) => {
            return format!("{done} on {branch}. It was at {}", git::short_id(order.tip));
        }
    }
}

/// For each row, the mask of the color of its branch, and the mark of a branch that a worktree has. The
/// uncommitted changes have none.
fn row_masks(snap: &RepoSnapshot) -> Vec<u64> {
    let active = active_commits(snap);
    let commits = snap.commits.iter().map(|commit| {
        let color = snap.color(commit).map_or(0, git::mask_bit);
        if active.contains(&commit.oid) {
            return color | ACTIVE;
        }
        return color;
    });
    return iter::repeat_n(0, snap.uncommitted.len())
        .chain(commits)
        .collect();
}

/// The row of the graph of a selection.
fn row_of(snap: &RepoSnapshot, change_set: &ChangeSet) -> Option<usize> {
    match change_set {
        ChangeSet::Commit(oid) => return snap.graph_row(*oid),
        ChangeSet::Commits(range) => return snap.graph_row(range.newest),
        ChangeSet::Staged(folder) | ChangeSet::Unstaged(folder) | ChangeSet::Worktree(folder) => {
            return snap.uncommitted.iter().position(|uncommitted| {
                return snap
                    .worktrees
                    .get(uncommitted.worktree)
                    .is_some_and(|worktree| return worktree.path == *folder);
            });
        }
    }
}

/// The text of the result of the change of a setting. It does not show the URL: it can have a
/// password.
fn set_text(change: &Change, result: &Result<(), WriteError>) -> String {
    match (result, change) {
        (Err(error), _) => return error.to_string(),
        (Ok(()), Change::Create { at, name }) => {
            return format!("Created {name} at {}", git::short_id(*at));
        }
        (Ok(()), Change::Origin(_)) => return "Changed the URL of origin".to_owned(),
        (Ok(()), Change::Rename { from, to }) => return format!("Renamed {from} to {to}"),
        (Ok(()), Change::Upstream { branch, upstream }) => {
            return upstream.as_ref().map_or_else(
                || return format!("{branch} has no upstream"),
                |name| return format!("The upstream of {branch} is {name}"),
            );
        }
    }
}

/// Tells if the details of the selection show the file list of a diff: a diff of a staged or an
/// unstaged file belongs to the changes of its worktree.
fn shows_diff(selected: Option<&ChangeSet>, change_set: &ChangeSet) -> bool {
    match (selected, change_set) {
        (Some(ChangeSet::Worktree(folder)), ChangeSet::Staged(_) | ChangeSet::Unstaged(_)) => {
            return change_set.worktree() == Some(folder.as_path());
        }
        (None, _) => return false,
        (Some(shown), _) => return shown == change_set,
    }
}

/// The text of the result of the creation of a tag.
fn tagged_text(order: &tag::Order, result: &Result<(), tag::Refusal>) -> String {
    let name = &order.name;
    match (result, &order.remote) {
        (Err(refusal), _) => return format!("Tag {name}: {refusal}"),
        (Ok(()), None) => {
            return format!("Created the tag {name} at {}", git::short_id(order.at));
        }
        (Ok(()), Some(remote)) => {
            return format!("Created the tag {name}, and pushed it to {remote}");
        }
    }
}

/// A word on the line of a project: only the pointer shows its background.
fn title_word(ui: &mut egui::Ui, word: &str, hint: &str) -> bool {
    let color = ui.visuals().selection.stroke.color;
    return ui
        .add(button::quiet(word, color))
        .on_hover_text(hint)
        .clicked();
}

/// The line between two groups of tool buttons.
fn tool_line(ui: &mut egui::Ui) {
    ui.add(egui::Separator::default().vertical().shrink(theme::SMALL));
}

/// The rows of the worktrees with changes, with the name of their items and the color of their last
/// commit. `gray` is the color of the main branch.
fn uncommitted_rows<'snap>(
    snap: &'snap RepoSnapshot,
    visuals: &egui::Visuals,
) -> Vec<graph_view::UncommittedRow<'snap>> {
    return snap
        .uncommitted
        .iter()
        .filter_map(|uncommitted| {
            let worktree = snap.worktrees.get(uncommitted.worktree).or_none()?;
            let item = snap
                .items
                .iter()
                .find(|item| return item.worktree == Some(uncommitted.worktree))
                .or_none()?;
            return Some(graph_view::UncommittedRow {
                color: sidebar::tip_color(visuals, snap, item.tip)
                    .unwrap_or_else(|| return visuals.weak_text_color()),
                count: worktree.changes.count(),
                folder: &worktree.path,
                line_end: uncommitted.line_end,
                name: &item.name,
            });
        })
        .collect();
}

/// The request that moves a branch back, with its files.
fn undo_to(project: &Path, branch: &BranchName, [from, to]: [Oid; 2]) -> Request {
    let order = undo::Order {
        branch: branch.clone(),
        from,
        is_soft: false,
        to,
    };
    return Request::Undo(project.to_path_buf(), order);
}

/// The text of the result of an undo.
fn undone_text(order: &undo::Order, result: &Result<(), undo::Refusal>) -> String {
    match result {
        Err(refusal) => return format!("No undo on {}: {refusal}", order.branch),
        Ok(()) => return format!("{} is back at {}", order.branch, git::short_id(order.to)),
    }
}

/// How the diffs show a file: the choice of the user.
const fn view(saved: &Persisted) -> View {
    return View {
        context: context(saved.shows_file),
        whitespace: whitespace(saved.hides_whitespace),
    };
}

/// What the diffs do with the whitespace.
const fn whitespace(hides: bool) -> Whitespace {
    if hides {
        return Whitespace::Hidden;
    }
    return Whitespace::Shown;
}

/// The tooltip of the whitespace button.
const fn whitespace_hint(hides: bool) -> &'static str {
    if hides {
        return "Show the whitespace changes and the blank lines";
    }
    return "Hide the whitespace changes and the blank lines";
}

/// The files of a worktree that are not committed.
fn worktree_changes<'snap>(
    snap: &'snap RepoSnapshot,
    folder: &Path,
) -> Option<&'snap WorktreeStatus> {
    return snap
        .worktrees
        .iter()
        .find(|worktree| return worktree.path == folder)
        .map(|worktree| return &worktree.changes);
}

fn worktree_item<'snap>(snap: &'snap RepoSnapshot, folder: &Path) -> Option<WorktreeItem<'snap>> {
    let position = snap
        .worktrees
        .iter()
        .position(|worktree| return worktree.path == folder)
        .or_none()?;
    let item = snap
        .items
        .iter()
        .find(|item| return item.worktree == Some(position))
        .or_none()?;
    return Some(WorktreeItem {
        item,
        row: snap.graph_row(item.tip),
    });
}

/// The names of the worktrees whose HEAD contains the commit.
fn worktree_names(ui: &mut egui::Ui, snap: &RepoSnapshot, commit: &CommitRow) {
    for (position, worktree) in snap.worktrees.iter().enumerate() {
        if commit.wt_mask & git::mask_bit(position) != 0 {
            let color = snap
                .items
                .iter()
                .find(|item| return item.worktree == Some(position))
                .and_then(|item| return sidebar::tip_color(ui.visuals(), snap, item.tip))
                .unwrap_or_else(|| return ui.visuals().text_color());
            ui.label(RichText::new(&worktree.name).color(color))
                .on_hover_text(worktree.path.display().to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::{
        Duration,
        Instant,
    };

    use eframe::epaint::ClippedShape;

    use crate::graph_view::branch_color;
    use gitkree_core::git::{
        ItemKind,
        Uncommitted,
        WorktreeInfo,
    };
    use gitkree_core::git_command;
    use gitkree_core::people::Person;
    use gitkree_core::settings::Settings;

    use std::slice;

    use super::*;
    use crate::commit_menu::tests::{
        branch_name,
        item_key,
        ref_name,
        remote_name,
        tag_name,
    };

    /// A frame of the title of a project, and the center of its fetch button.
    struct ButtonFrame {
        action: Option<ProjectAction>,
        button: Option<egui::Pos2>,
    }

    /// The text of a shape, and the center of its place.
    struct TextPlace {
        center: egui::Pos2,
        text: String,
    }

    /// A frame of the title of a project, and its words.
    struct WordsFrame {
        action: Option<ProjectAction>,
        words: Vec<TextPlace>,
    }

    #[test]
    fn a_changed_message_selects_the_new_commit_after_the_load() {
        let snap = commit_menu::tests::snapshot();
        let [old, new_tip] = [3, 4].map(commit_menu::tests::oid);
        let order = rewrite::Order {
            branch: branch_name("shop-cart"),
            edit: Edit::Message {
                commit: old,
                text: "better".to_owned(),
            },
            tip: old,
        };
        let mut app = empty_app();
        app.selected = Some(ChangeSet::Commit(old));
        app.edit = Some(MessageEdit::new(snap.commit(old).unwrap()));
        app.finish_edit(&order, None);
        assert!(app.edit.is_some(), "the text stays after a refusal");
        app.finish_edit(&order, Some(new_tip));
        assert!(app.edit.is_none());
        let follow = Follow {
            depth: 0,
            new_tip,
            old,
        };
        app.follow = Some(follow);
        app.follow_rewritten(&empty_snapshot(Path::new("/project")));
        assert_eq!(app.follow, Some(follow), "not loaded yet");
        app.follow_rewritten(&snap);
        assert_eq!(app.selected, Some(ChangeSet::Commit(new_tip)));
        app.follow = Some(follow);
        app.follow_rewritten(&snap);
        assert_eq!(app.follow, None, "the user selected another commit");
    }

    #[test]
    fn a_diff_error_is_asked_again_after_a_load() {
        let project = PathBuf::from("/project");
        let change_set = ChangeSet::Commit(Oid::from_bytes(&[1; 20]).unwrap());
        let mut app = empty_app();
        let file = changed_file("a");
        app.toggle_diff(&project, change_set.clone(), file.clone());
        app.receive_diff(
            &project,
            &change_set,
            &changed_file("b"),
            View::default(),
            Ok(FileDiff::Binary),
        );
        let is_loading = |shown_app: &GitkreeApp| {
            return shown_app
                .diff
                .as_ref()
                .is_some_and(|diff| return matches!(diff.state, DiffState::Loading));
        };
        assert!(is_loading(&app), "the diff of another file is ignored");
        app.receive_diff(
            &project,
            &change_set,
            &file,
            View::default(),
            Err(DiffError::NoChange),
        );
        assert!(!is_loading(&app), "the error");
        app.receive_snapshot(&project, empty_snapshot(&project));
        assert!(is_loading(&app), "asked again");
    }

    #[test]
    fn a_diff_hides_with_a_second_click_and_closes_with_another_commit() {
        let project = PathBuf::from("/project");
        let [shown, other] = [1, 2].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let mut snap = empty_snapshot(&project);
        snap.index = HashMap::from([(shown, 0), (other, 1)]);
        let mut app = empty_app();
        let open_path = |shown_app: &GitkreeApp| {
            return shown_app
                .diff
                .as_ref()
                .map(|diff| return (diff.file.path.clone(), diff.shown));
        };
        app.selected = Some(ChangeSet::Commit(shown));
        app.toggle_diff(&project, ChangeSet::Commit(shown), changed_file("a"));
        app.toggle_diff(&project, ChangeSet::Commit(shown), changed_file("b"));
        app.close_old_diff(Some(&snap));
        assert_eq!(
            open_path(&app),
            Some((PathBuf::from("b"), true)),
            "another file"
        );
        app.toggle_diff(&project, ChangeSet::Commit(shown), changed_file("b"));
        assert_eq!(
            open_path(&app),
            Some((PathBuf::from("b"), false)),
            "a second click hides the diff, the file stays selected"
        );
        app.toggle_diff(&project, ChangeSet::Commit(shown), changed_file("a"));
        app.selected = Some(ChangeSet::Commit(other));
        app.close_old_diff(Some(&snap));
        assert_eq!(open_path(&app), None, "another commit");
    }

    #[test]
    fn a_diff_is_read_again_with_a_new_view() {
        const NEW_VIEW: View = View {
            context: Context::File,
            whitespace: Whitespace::Hidden,
        };
        let project = PathBuf::from("/project");
        let change_set = ChangeSet::Commit(Oid::from_bytes(&[1; 20]).unwrap());
        let mut app = empty_app();
        let file = changed_file("a");
        app.toggle_diff(&project, change_set.clone(), file.clone());
        app.receive_diff(
            &project,
            &change_set,
            &file,
            View::default(),
            Ok(FileDiff::Binary),
        );
        app.saved.hides_whitespace = true;
        app.saved.shows_file = true;
        app.follow_view();
        let state = |shown_app: &GitkreeApp| {
            return shown_app
                .diff
                .as_ref()
                .map(|diff| return (diff.view, matches!(diff.state, DiffState::Loading)));
        };
        assert_eq!(state(&app), Some((NEW_VIEW, true)), "asked again");
        app.receive_diff(
            &project,
            &change_set,
            &file,
            View::default(),
            Ok(FileDiff::Binary),
        );
        assert_eq!(
            state(&app),
            Some((NEW_VIEW, true)),
            "the old diff is ignored"
        );
        app.receive_diff(
            &project,
            &change_set,
            &file,
            NEW_VIEW,
            Ok(FileDiff::Whitespace),
        );
        assert_eq!(state(&app), Some((NEW_VIEW, false)));
    }

    #[test]
    fn a_files_error_is_asked_again_after_a_load() {
        let (project, range) = (
            PathBuf::from("/project"),
            CommitRange::one(Oid::from_bytes(&[1; 20]).unwrap()),
        );
        let mut app = empty_app();
        app.request_files(&project, range);
        app.receive_files(&project, range, Ok(Vec::new()));
        app.receive_snapshot(&project, empty_snapshot(&project));
        assert!(app.files.is_some(), "the files of a commit do not change");
        app.files = None;
        app.request_files(&project, range);
        app.receive_files(
            &project,
            range,
            Err(FilesError::ReadParent(git2::Error::from_str("no parent"))),
        );
        app.receive_snapshot(&project, empty_snapshot(&project));
        assert!(app.files.is_none(), "the error is cleared");
    }

    #[test]
    fn a_hidden_diff_stays_hidden_after_a_load() {
        let project = PathBuf::from("/project");
        let change_set = ChangeSet::Commit(Oid::from_bytes(&[1; 20]).unwrap());
        let mut app = empty_app();
        let file = changed_file("a");
        app.toggle_diff(&project, change_set.clone(), file.clone());
        app.receive_diff(
            &project,
            &change_set,
            &file,
            View::default(),
            Err(DiffError::NoChange),
        );
        app.hide_diff();
        app.receive_snapshot(&project, empty_snapshot(&project));
        let shown = app.diff.as_ref().map(|diff| return diff.shown);
        assert_eq!(shown, Some(false));
    }

    #[test]
    fn a_hidden_worktree_diff_is_read_again_when_it_is_shown() {
        let project = PathBuf::from("/project");
        let change_set = ChangeSet::Unstaged(project.clone());
        let mut app = empty_app();
        let file = changed_file("a");
        app.toggle_diff(&project, change_set.clone(), file.clone());
        app.receive_diff(
            &project,
            &change_set,
            &file,
            View::default(),
            Ok(FileDiff::Binary),
        );
        app.hide_diff();
        app.navigate(&changed_snapshot(&project, vec![file]), Navigation::Toggle);
        let state = app
            .diff
            .as_ref()
            .map(|diff| return (diff.shown, matches!(diff.state, DiffState::Loading)));
        assert_eq!(state, Some((true, true)), "the file can change on the disk");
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

    #[test]
    fn a_tag_push_waits_for_the_end_of_the_fetch() {
        let mut app = empty_app();
        let project = PathBuf::from("/repo");
        let order = |remote: Option<&str>| {
            let tag = tag::Order {
                at: Oid::from_bytes(&[1; 20]).unwrap(),
                name: tag_name("v1"),
                remote: remote.map(remote_name),
            };
            return Some(Request::Tag(project.clone(), tag));
        };
        app.fetching.insert(project.clone());
        assert!(!app.send_answer(order(Some("origin"))), "the dialog stays");
        assert!(app.send_answer(order(None)), "no network");
        app.fetching.clear();
        assert!(app.send_answer(order(Some("origin"))));
        assert!(app.fetching.contains(&project));
    }

    #[test]
    fn an_undo_has_no_undo() {
        let mut app = empty_app();
        let project = Path::new("/repo");
        let [target, tip] = [1, 2].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let order = Order {
            branch: branch_name("shop"),
            target,
            tip,
        };
        app.receive_reset(project, &order, &Ok(()));
        let back = undo::Order {
            branch: branch_name("shop"),
            from: target,
            is_soft: true,
            to: tip,
        };
        app.receive_undone(project, &back, &Ok(()));
        assert_eq!(app.notifications.undos(), 1, "only the reset has one");
    }

    fn changed_file(path: &str) -> ChangedFile {
        return ChangedFile {
            kind: ChangeKind::Modified,
            old_path: None,
            path: PathBuf::from(path),
        };
    }

    /// A snapshot whose main worktree has one commit and these changes.
    fn changed_snapshot(path: &Path, unstaged: Vec<ChangedFile>) -> Box<RepoSnapshot> {
        let mut snap = empty_snapshot(path);
        snap.items = vec![item("main", Some(0))];
        snap.uncommitted = vec![Uncommitted {
            line_end: 1,
            worktree: 0,
        }];
        snap.worktrees = vec![WorktreeInfo {
            branch: None,
            changes: WorktreeStatus {
                staged: Vec::new(),
                unstaged,
            },
            head: None,
            locked: false,
            name: "main".to_owned(),
            path: path.to_path_buf(),
            prunable: false,
            versus_main: None,
        }];
        return snap;
    }

    #[test]
    fn commit_id_copies_the_full_id_on_a_click() {
        let oid = Oid::from_bytes(&[0xab; 20]).unwrap();
        let commit = CommitRow {
            author: Person::default(),
            author_time: 0,
            co_authors: Vec::new(),
            committer: Person::default(),
            description: String::new(),
            message: String::new(),
            heads_of: Vec::new(),
            oid,
            owner: None,
            parents: Vec::new(),
            refs: Vec::new(),
            short: git::short_id(oid),
            summary: String::new(),
            time: 0,
            wt_mask: 0,
        };
        let ctx = theme::tests::context();
        let mut target = egui::Pos2::ZERO;
        let mut copied = Vec::new();
        // The first frame gives the place of the id, the others click on it
        for pressed in [None, Some(true), Some(false)] {
            let events = pressed.map_or_default(|is_pressed| {
                return vec![
                    egui::Event::PointerMoved(target),
                    egui::Event::PointerButton {
                        button: egui::PointerButton::Primary,
                        modifiers: egui::Modifiers::NONE,
                        pos: target,
                        pressed: is_pressed,
                    },
                ];
            });
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                target = commit_id(ui, &commit).rect.center();
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            copied.extend(output.platform_output.commands);
        }
        assert!(
            matches!(copied.as_slice(), [egui::OutputCommand::CopyText(text)] if *text == oid.to_string()),
            "{copied:?}"
        );
    }

    #[test]
    fn commits_that_follow_each_other_show_their_common_files() {
        let snap = commit_menu::tests::snapshot();
        let [newest, middle, oldest] = [4, 3, 2].map(commit_menu::tests::oid);
        let mut app = empty_app();
        app.selected = Some(ChangeSet::Commit(oldest));
        app.marked_shown = Some(oldest);
        app.marked = vec![newest, middle, oldest];
        let range = CommitRange { newest, oldest };
        app.request_files(&snap.path, range);
        app.receive_files(&snap.path, range, Ok(vec![changed_file("a")]));
        let expected = ListedFile {
            change_set: ChangeSet::Commits(range),
            file: changed_file("a"),
        };
        assert_eq!(app.selection_files(&snap), slice::from_ref(&expected));
        app.toggle_diff(&snap.path, expected.change_set, expected.file);
        app.close_old_diff(Some(&snap));
        assert!(app.diff.is_some());
        app.marked = vec![newest, oldest];
        app.close_old_diff(Some(&snap));
        assert!(app.diff.is_none(), "a commit between them is missing");
        app.navigate_row(&snap, Step::Back);
        app.check_marks(&snap);
        assert!(app.marked.is_empty(), "the keyboard selects one commit");
    }

    #[test]
    fn committed_text_gives_the_last_line_of_a_hook() {
        let failed = commit::Refusal::Failed("a: bad format\nfailed".to_owned());
        assert_eq!(committed_text(&Err(failed)), "No commit: failed");
        let mut created = commit::Created {
            amended: None,
            branch: branch_name("main"),
            oid: Oid::from_bytes(&[0xab; 20]).unwrap(),
        };
        assert!(amend_undo(Path::new("/a"), &created).is_none());
        let text = committed_text(&Ok(created.clone()));
        assert!(text.starts_with("Committed abab") && text.ends_with(" on main"));
        let old = Oid::from_bytes(&[1; 20]).unwrap();
        created.amended = Some(old);
        assert!(matches!(
            amend_undo(Path::new("/a"), &created),
            Some(Request::Undo(_, back)) if back.is_soft && back.to == old && back.from == created.oid
        ));
        let amended = committed_text(&Ok(created));
        assert!(amended.starts_with("Amended the last commit of main: abab"));
    }

    #[test]
    fn date_text_has_the_time_then_the_day_and_is_empty_out_of_range() {
        let text = date_text(0);
        assert_eq!(text.len(), "01:00, 1970-01-01".len());
        assert_eq!(text.find(", "), Some(5));
        assert_eq!(date_text(i64::MAX), "");
    }

    #[test]
    fn deleted_on_remote_text_gives_the_command_that_brings_the_branch_back() {
        let plan = delete_remote_branch::Plan {
            keeper: None,
            lost: 1,
            target: remote_branch("feat/cart"),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
        };
        assert_eq!(
            deleted_on_remote_text(&plan, &Ok(())),
            "Deleted fork/feat/cart. It was at 01010101: git push fork \
             01010101:refs/heads/feat/cart brings it back"
        );
        assert_eq!(
            deleted_on_remote_text(&plan, &Err(delete_remote_branch::Refusal::MainBranch)),
            "No deletion of fork/feat/cart: gitkree never deletes the main branch"
        );
    }

    #[test]
    fn deleted_text_gives_the_command_that_brings_the_branch_back() {
        let tip = Oid::from_bytes(&[1; 20]).unwrap();
        assert_eq!(
            deleted_text(&branch_name("feature"), &Ok(tip)),
            "Deleted feature. It was at 01010101: git branch feature 01010101 brings it back"
        );
        assert_eq!(
            deleted_text(&branch_name("feature"), &Err(delete::Refusal::Head)),
            "No deletion of feature: it is the HEAD of the repository"
        );
    }

    #[test]
    fn description_height_keeps_the_choice_of_the_user_in_the_space() {
        let heights = [
            (None, 500.0),
            (Some(300.0), 200.0),
            (Some(300.0), 500.0),
            (Some(0.0), 500.0),
            (Some(300.0), 50.0),
        ]
        .map(|(chosen, max_height)| return description_height(chosen, max_height));
        let expected = [DESCRIPTION_H, 200.0, 300.0, DESCRIPTION_MIN_H, 50.0];
        for (height, wanted) in heights.into_iter().zip(expected) {
            assert!((height - wanted).abs() < 0.1, "{height}");
        }
    }

    #[test]
    fn description_leaves_space_for_five_files() {
        let mut app = empty_app();
        app.saved.description_h = Some(5000.0);
        let mut snap = commit_menu::tests::snapshot();
        let commit = snap.commits.first_mut().unwrap();
        commit.description = "a line\n".repeat(200);
        let oid = commit.oid;
        app.files = Some(CommitFiles {
            project: snap.path.clone(),
            range: CommitRange::one(oid),
            state: FilesState::Ready(vec![changed_file("cart.rs"); 50]),
        });
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(380.0, 900.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut output = theme::tests::context().run_ui(input, |ui| {
            app.commit_details(ui, &snap, oid);
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        let is_shown = |shown: &ClippedShape| {
            #[expect(clippy::wildcard_enum_match_arm, reason = "only a text has a text")]
            match &shown.shape {
                egui::Shape::Text(text) => {
                    return text.galley.text() == "cart.rs"
                        && shown.clip_rect.contains_rect(text.visual_bounding_rect());
                }
                _ => return false,
            }
        };
        let files = output
            .shapes
            .iter()
            .filter(|shown| return is_shown(shown))
            .count();
        assert_eq!(files, 5);
    }

    #[test]
    fn drop_of_a_commit_on_a_button_of_the_graph_opens_its_dialog() {
        let mut app = empty_app();
        let mut snap = commit_menu::tests::snapshot();
        snap.graph.rows = vec![graph::Row::default(); snap.commits.len()];
        let ctx = theme::tests::context();
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 500.0),
                )),
                ..Default::default()
            };
            // As in the window: `repos` does not have the snapshot
            let mut output = ctx.run_ui(input, |ui| app.graph(ui, &snap));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return output.shapes.clone();
        };
        let place = |shapes: &[ClippedShape], wanted: &str| {
            return shapes
                .iter()
                .find(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == wanted);
                })
                .map(|clipped| return clipped.shape.visual_bounding_rect().center())
                .unwrap();
        };
        let button = |pos: egui::Pos2, pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        let title = place(&frame(Vec::new()), "message");
        let row = title + egui::vec2(0.0, theme::TITLE_H + theme::MEDIUM);
        frame(vec![egui::Event::PointerMoved(row)]);
        frame(vec![button(row, true)]);
        frame(vec![egui::Event::PointerMoved(
            row + egui::vec2(20.0, 20.0),
        )]);
        let target = place(&frame(Vec::new()), "new branch");
        frame(vec![egui::Event::PointerMoved(target)]);
        frame(vec![button(target, false)]);
        assert!(matches!(app.dialog, Some(Dialog::Setting(_))));
    }

    fn empty_app() -> GitkreeApp {
        return GitkreeApp {
            colors: HashMap::new(),
            commands: HashMap::new(),
            diff: None,
            dialog: None,
            drafts: BTreeMap::new(),
            edit: None,
            fetching: BTreeSet::new(),
            files: None,
            follow: None,
            followed: None,
            is_typing: false,
            marked: Vec::new(),
            marked_shown: None,
            notifications: Notifications::default(),
            picker: FolderPicker::new(theme::tests::context()),
            system_theme: SystemTheme::default(),
            targets: None,
            touchpad: Touchpad::default(),
            repos: BTreeMap::new(),
            reveal_row: None,
            reveals_file: false,
            saved: Persisted::default(),
            scroll_to: None,
            selected: None,
            worker: Worker::spawn(theme::tests::context(), 1).unwrap(),
        };
    }

    fn empty_snapshot(path: &Path) -> Box<RepoSnapshot> {
        return Box::new(RepoSnapshot {
            colors: Vec::new(),
            commits: Vec::new(),
            git_dir: path.join(".git"),
            graph: graph::Layout::default(),
            index: HashMap::new(),
            items: Vec::new(),
            name: String::new(),
            path: path.to_path_buf(),
            settings: Settings::default(),
            truncated: false,
            uncommitted: Vec::new(),
            worktrees: Vec::new(),
        });
    }

    #[test]
    fn escapes_diff_with_the_key_and_without_a_menu() {
        let is_escaped = |key: egui::Key, has_menu: bool| {
            let ctx = theme::tests::context();
            let mut is_escaped = false;
            let mut run = |events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    is_escaped = escapes_diff(ui.ctx());
                    let button = ui.button("menu");
                    egui::Popup::menu(&button)
                        .open_memory(has_menu.then_some(egui::SetOpenCommand::Bool(true)))
                        .show(|menu| return menu.label("text"));
                });
                // egui stops the test when nothing draws the textures
                output.textures_delta.clear();
            };
            run(Vec::new());
            run(vec![egui::Event::Key {
                key,
                modifiers: egui::Modifiers::NONE,
                physical_key: None,
                pressed: true,
                repeat: false,
            }]);
            return is_escaped;
        };
        assert!(is_escaped(egui::Key::Escape, false));
        assert!(!is_escaped(egui::Key::Escape, true), "an open menu");
        assert!(!is_escaped(egui::Key::A, false), "a different key");
    }

    #[test]
    fn fetched_text_gives_the_number_of_the_branches() {
        assert_eq!(fetched_text(&Ok(0)), "Fetched: nothing new");
        assert_eq!(fetched_text(&Ok(1)), "Fetched: 1 branch changed");
        assert_eq!(fetched_text(&Ok(3)), "Fetched: 3 branches changed");
        assert_eq!(
            fetched_text(&Err(fetch::Refusal::NoRemote)),
            "Fetch failed: the project has no remote"
        );
    }

    #[test]
    fn file_row_gives_the_click_of_its_button_apart() {
        let file = changed_file("doc/usage.md");
        let ctx = theme::tests::context();
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut shown = None;
            let mut output = ctx.run_ui(input, |ui| {
                let row = file_row(ui, &file, false, Some(Action::Stage));
                shown = Some((row.acted, row.row.clicked(), row.row.rect));
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return shown.unwrap();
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
            frame(vec![egui::Event::PointerMoved(pos), button(true)]);
            let (acted, opened, _) = frame(vec![button(false)]);
            return (acted, opened);
        };
        let (_, _, rect) = frame(Vec::new());
        let on_button = egui::pos2(rect.left() - 6.0, rect.center().y);
        assert_eq!(click(on_button), (true, false), "the button stages");
        assert_eq!(
            click(rect.center()),
            (false, true),
            "the row opens the diff"
        );
    }

    #[test]
    fn file_row_has_the_height_that_the_list_expects() {
        let file = changed_file("doc/usage.md");
        let ctx = theme::tests::context();
        let mut height = 0.0;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            height = file_row(ui, &file, false, Some(Action::Stage))
                .row
                .rect
                .height();
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        assert!((height - theme::ROW_H).abs() < 0.1, "{height}");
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
        app.request_files(project, CommitRange::one(shown));
        app.receive_files(project, CommitRange::one(other), Ok(Vec::new()));
        app.receive_files(Path::new("/other"), CommitRange::one(shown), Ok(Vec::new()));
        let is_ready = |shown_app: &GitkreeApp| {
            return shown_app
                .files
                .as_ref()
                .is_some_and(|files| return matches!(files.state, FilesState::Ready(_)));
        };
        assert!(!is_ready(&app), "the files of another commit or project");
        app.receive_files(project, CommitRange::one(shown), Ok(Vec::new()));
        assert!(is_ready(&app), "the files of the commit");
    }

    #[test]
    fn folder_link_opens_with_a_click() {
        let ctx = theme::tests::context();
        let path = Path::new("/project");
        let frame = |events: Vec<egui::Event>| {
            let mut found = (None, egui::Rect::NOTHING);
            let input = egui::RawInput {
                events,
                ..egui::RawInput::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let top = ui.cursor().min;
                found.0 = folder_link(ui, path);
                found.1 = egui::Rect::from_min_max(top, ui.min_rect().max);
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return found;
        };
        let (nothing, rect) = frame(Vec::new());
        assert_eq!(nothing, None);
        let pos = rect.center();
        let button = |pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        frame(vec![egui::Event::PointerMoved(pos), button(true)]);
        let (clicked, _) = frame(vec![button(false)]);
        assert_eq!(clicked, Some(FolderAction::Open));
    }

    #[test]
    fn follow_active_stops_without_the_focus() {
        let mut app = empty_app();
        app.saved.active = Some(PathBuf::from("/project"));
        app.follow_active(true);
        assert_eq!(app.followed, app.saved.active);
        app.follow_active(false);
        assert_eq!(app.followed, None);
    }

    #[test]
    fn footer_cuts_a_long_folder_before_the_last_command() {
        let project = PathBuf::from(format!("/{}", "folder/".repeat(60)));
        let mut app = empty_app();
        app.saved.projects = vec![project.clone()];
        app.saved.active = Some(project.clone());
        app.repos
            .insert(project.clone(), RepoState::Ready(empty_snapshot(&project)));
        let name = "a-long-name-".repeat(20);
        app.receive(Response::Ran(
            project.clone(),
            git_command::delete_branch(&project, &branch_name(&name)),
        ));
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 100.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut output = theme::tests::context().run_ui(input, |ui| app.footer(ui));
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        let mut rects: Vec<egui::Rect> = output
            .shapes
            .iter()
            .filter(|clipped| return text_place(&clipped.shape).is_some())
            .map(|clipped| return clipped.shape.visual_bounding_rect())
            .collect();
        rects.sort_by(|one, other| return one.left().total_cmp(&other.left()));
        assert_eq!(
            rects.len(),
            4,
            "the text, the folder, the command, the icon"
        );
        for (one, next) in rects.iter().zip(rects.iter().skip(1)) {
            assert!(one.right() <= next.left(), "{rects:?}");
        }
        assert!(rects[3].right() <= screen.right(), "{rects:?}");
        assert!(rects[2].width() > 200.0, "{rects:?}");
        let gap = rects[2].left() - rects[1].right();
        assert!(gap >= theme::MEDIUM, "{gap}");
    }

    #[test]
    fn footer_shows_the_last_command_and_copies_all_of_them() {
        let project = PathBuf::from("/project");
        let mut app = empty_app();
        app.saved.projects = vec![project.clone()];
        app.saved.active = Some(project.clone());
        app.repos
            .insert(project.clone(), RepoState::Ready(empty_snapshot(&project)));
        let mut commands = git_command::prune(&project);
        commands.extend(git_command::delete_branch(&project, &branch_name("fix")));
        app.receive(Response::Ran(project, commands));
        let ctx = theme::tests::context();
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.footer(ui));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            let places: HashMap<String, egui::Pos2> = output
                .shapes
                .iter()
                .filter_map(|clipped| return text_place(&clipped.shape))
                .map(|place| return (place.text, place.center))
                .collect();
            return (places, output.platform_output.commands.clone());
        };
        let (places, _) = frame(Vec::new());
        assert!(
            places.contains_key("git branch -D fix  +1"),
            "the last one: {places:?}"
        );
        let [folder, command, copy] =
            ["/project", "git branch -D fix  +1", icons::COPY].map(|text| return places[text].x);
        assert!(folder < command && command < copy, "{places:?}");
        for part in ["git branch -D fix  +1", icons::COPY] {
            let pos = places[part];
            let click = |pressed| {
                return egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                    pos,
                    pressed,
                };
            };
            frame(vec![egui::Event::PointerMoved(pos), click(true)]);
            let (_, copied) = frame(vec![click(false)]);
            let text = "git -C /project worktree prune && git -C /project branch -D fix";
            assert_eq!(copied, [egui::OutputCommand::CopyText(text.to_owned())]);
        }
    }

    #[test]
    fn footer_text_has_the_name_the_branch_and_the_count() {
        let project = PathBuf::from("/project");
        let mut snap = empty_snapshot(&project);
        snap.name = "gitkree".to_owned();
        let main = WorktreeInfo {
            branch: Some(branch_name("main")),
            changes: WorktreeStatus::default(),
            head: None,
            locked: false,
            name: "main".to_owned(),
            path: project,
            prunable: false,
            versus_main: None,
        };
        snap.worktrees = vec![main];
        let text = footer_text(&snap);
        assert!(text.contains("gitkree"), "{text}");
        assert!(text.contains("main   ·   0 commits"), "{text}");
        snap.worktrees[0].branch = None;
        snap.worktrees[0].head = Some(Oid::from_bytes(&[1; 20]).unwrap());
        assert!(footer_text(&snap).contains("detached HEAD"));
        snap.truncated = true;
        assert!(footer_text(&snap).ends_with(&format!("(limited to {MAX_COMMITS})")));
        snap.worktrees.clear();
        assert!(footer_text(&snap).contains("no commit"));
    }

    fn git_commit(oid: Oid) -> CommitRow {
        return CommitRow {
            author: Person::default(),
            author_time: 0,
            co_authors: Vec::new(),
            committer: Person::default(),
            description: String::new(),
            message: String::new(),
            heads_of: Vec::new(),
            oid,
            owner: None,
            parents: Vec::new(),
            refs: Vec::new(),
            short: git::short_id(oid),
            summary: String::new(),
            time: 0,
            wt_mask: 0,
        };
    }

    fn item(name: &str, worktree: Option<usize>) -> Item {
        return Item {
            divergence: None,
            is_rewritten: false,
            key: item_key(name),
            kind: ItemKind::Worktree,
            name: name.to_owned(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
            worktree,
        };
    }

    #[test]
    fn item_color_is_the_color_of_the_branch_of_its_last_commit() {
        let mut snap = empty_snapshot(Path::new("/project"));
        let (feature, main) = (
            Oid::from_bytes(&[1; 20]).unwrap(),
            Oid::from_bytes(&[2; 20]).unwrap(),
        );
        let row = |oid: Oid, owner: Option<usize>| {
            let mut found = git_commit(oid);
            found.owner = owner;
            return found;
        };
        snap.commits = vec![row(feature, Some(0)), row(main, None)];
        snap.index = HashMap::from([(feature, 0), (main, 1)]);
        let tip = |name: &str, oid: Oid| {
            let mut found = item(name, None);
            found.tip = oid;
            return found;
        };
        snap.items = vec![
            tip("feature", feature),
            tip("main", main),
            tip("origin/feature", feature),
        ];
        snap.colors = vec![Some(3), None, None];
        let visuals = egui::Visuals::dark();
        let color = Some(branch_color(&visuals, 3));
        let colors: Vec<_> = snap
            .items
            .iter()
            .map(|found| return sidebar::tip_color(&visuals, &snap, found.tip))
            .collect();
        // A remote branch on the same commit has the same color
        assert_eq!(colors, [color, None, color]);
        assert_eq!(row_masks(&snap), [git::mask_bit(3), 0]);
    }

    #[test]
    fn list_height_leaves_space_for_the_staged_files() {
        let ctx = theme::tests::context();
        let changes = |unstaged: usize, staged: usize| {
            return WorktreeStatus {
                staged: vec![changed_file("a"); staged],
                unstaged: vec![changed_file("a"); unstaged],
            };
        };
        let mut heights = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let bar_h = ui.spacing().scroll.allocated_width();
            let height = |status: &WorktreeStatus, action: Action| {
                return list_height(ui, status, action);
            };
            let space = ui.available_height();
            let title_h = theme::ROW_H + ui.spacing().item_spacing.y * 2.0;
            assert!(height(&changes(2, 0), Action::Stage).is_infinite());
            assert!(height(&changes(2, 1), Action::Unstage) < space);
            heights = vec![
                (
                    height(&changes(2, 1), Action::Stage),
                    2.0 * theme::ROW_H + bar_h,
                ),
                (
                    height(&changes(1000, 1), Action::Stage),
                    space / 2.0 - title_h,
                ),
            ];
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        for (height, expected) in heights {
            assert!((height - expected).abs() < 0.01, "{height} {expected}");
        }
    }

    #[test]
    fn navigation_key_takes_an_arrow_without_a_modifier() {
        let ctx = theme::tests::context();
        let key = |modifiers: egui::Modifiers| {
            let input = egui::RawInput {
                events: vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::Key {
                        key: egui::Key::ArrowDown,
                        modifiers,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                    },
                ],
                ..egui::RawInput::default()
            };
            let mut found = None;
            let mut output = ctx.run_ui(input, |ui| found = navigation_key(ui.ctx()));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return found;
        };
        assert_eq!(
            key(egui::Modifiers::NONE),
            Some(Navigation::Row(Step::Forward))
        );
        assert_eq!(
            key(egui::Modifiers::SHIFT),
            None,
            "Shift extends a text selection"
        );
    }

    #[test]
    fn neighbor_file_goes_from_the_unstaged_files_to_the_staged_ones() {
        let folder = PathBuf::from("/project");
        let files = [
            (ChangeSet::Unstaged(folder.clone()), "a"),
            (ChangeSet::Staged(folder.clone()), "a"),
            (ChangeSet::Staged(folder), "b"),
        ]
        .map(|(change_set, name)| {
            return ListedFile {
                change_set,
                file: changed_file(name),
            };
        });
        let at = |position: usize| return files.get(position);
        assert_eq!(neighbor_file(&files, None, Step::Forward), Some(0));
        assert_eq!(neighbor_file(&files, None, Step::Back), None);
        assert_eq!(neighbor_file(&files, at(0), Step::Back), None, "no round");
        assert_eq!(
            neighbor_file(&files, at(0), Step::Forward),
            Some(1),
            "same path"
        );
        assert_eq!(
            neighbor_file(&files, at(2), Step::Forward),
            None,
            "no round"
        );
        assert_eq!(neighbor_file(&[], None, Step::Forward), None);
    }

    #[test]
    fn open_dropped_deletes_on_remote_only_after_the_fetch() {
        let mut app = empty_app();
        let project = Path::new("/project");
        app.repos.insert(
            project.to_path_buf(),
            RepoState::Ready(changed_snapshot(project, Vec::new())),
        );
        let topic = || return Some(Topic::DeleteOnRemote(remote_branch("fix")));
        app.fetching.insert(project.to_path_buf());
        app.open_dropped(project, topic());
        assert!(app.dialog.is_none());
        app.fetching.clear();
        app.open_dropped(project, topic());
        assert!(matches!(app.dialog, Some(Dialog::DeleteOnRemote(_))));
        assert!(app.fetching.contains(project), "the plan does a fetch");
        app.receive(Response::DeletePlannedOnRemote(
            project.to_path_buf(),
            remote_branch("fix"),
            Err(delete_remote_branch::Refusal::Gone),
        ));
        assert!(app.fetching.is_empty(), "also after a refusal");
    }

    #[test]
    fn parent_hint_names_the_first_parent_of_a_merge() {
        assert_eq!(parent_hint(0, 1), "Parent");
        assert_eq!(parent_hint(0, 2), "First parent");
        assert_eq!(parent_hint(1, 2), "Parent 2");
    }

    #[test]
    fn person_text_has_the_email_only_when_there_is_one() {
        let texts = [("ann@e.com", "Ann <ann@e.com>"), ("", "Ann")].map(|(email, expected)| {
            let person = Person {
                email: email.to_owned(),
                name: "Ann".to_owned(),
            };
            return (person_text(&person), expected.to_owned());
        });
        for (text, expected) in texts {
            assert_eq!(text, expected);
        }
    }

    #[test]
    fn picked_text_gives_the_old_commit() {
        let oid = Oid::from_bytes(&[3; 20]).unwrap();
        let picked = Picked {
            new_tip: Oid::from_bytes(&[2; 20]).unwrap(),
            old_tip: Oid::from_bytes(&[1; 20]).unwrap(),
        };
        assert_eq!(
            picked_text(&[oid], &branch_name("feature"), &Ok(picked)),
            "Applied 03030303 on feature. It was at 01010101"
        );
        assert_eq!(
            picked_text(&[oid], &branch_name("feature"), &Err(pick::Refusal::Merge)),
            "No cherry-pick on feature: the commit is a merge: cherry-pick it with git"
        );
    }

    #[test]
    fn project_title_has_a_fetch_button_only_with_a_remote_and_no_fetch() {
        let project = PathBuf::from("/project");
        let ctx = theme::tests::context();
        let frame = |state: &RepoState, is_fetching: bool, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut action = None;
            let mut output = ctx.run_ui(input, |ui| {
                action = project_title(ui, &project, Some(state), true, is_fetching);
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            let button = output
                .shapes
                .iter()
                .filter_map(|clipped| return text_place(&clipped.shape))
                .find(|place| return place.text.ends_with("fetch"))
                .map(|place| return place.center);
            return ButtonFrame { action, button };
        };
        let local = RepoState::Ready(empty_snapshot(&project));
        let mut snap = empty_snapshot(&project);
        snap.settings.remotes = vec![remote_name("fork")];
        let remote = RepoState::Ready(snap);
        // Each frame gives the place of "fetch"
        assert!(
            frame(&local, false, Vec::new()).button.is_none(),
            "no remote"
        );
        assert!(
            frame(&remote, true, Vec::new()).button.is_none(),
            "in progress"
        );
        let pos = frame(&remote, false, Vec::new()).button.unwrap();
        let click = |pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        frame(
            &remote,
            false,
            vec![egui::Event::PointerMoved(pos), click(true)],
        );
        let action = frame(&remote, false, vec![click(false)]).action;
        assert!(
            matches!(action, Some(ProjectAction::Fetch(found)) if found == project),
            "a click fetches"
        );
    }

    #[test]
    fn project_title_shows_its_words_when_they_are_useful() {
        let project = PathBuf::from("/project");
        let ctx = theme::tests::context();
        let frame = |state: &RepoState, is_active: bool, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut action = None;
            let mut output = ctx.run_ui(input, |ui| {
                action = project_title(ui, &project, Some(state), is_active, false);
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            let words: Vec<TextPlace> = output
                .shapes
                .iter()
                .filter_map(|clipped| return text_place(&clipped.shape))
                .filter(|place| return ["add origin", "remove"].contains(&place.text.as_str()))
                .collect();
            return WordsFrame { action, words };
        };
        let texts = |words: &[TextPlace]| -> Vec<String> {
            return words.iter().map(|word| return word.text.clone()).collect();
        };
        let mut snap = empty_snapshot(&project);
        let without = RepoState::Ready(empty_snapshot(&project));
        snap.settings.remotes = vec![remote_name("origin")];
        let with = RepoState::Ready(snap);
        assert_eq!(
            texts(&frame(&without, true, Vec::new()).words),
            ["add origin"]
        );
        assert_eq!(texts(&frame(&without, false, Vec::new()).words), [""; 0]);
        assert_eq!(texts(&frame(&with, true, Vec::new()).words), [""; 0]);
        let title = egui::pos2(20.0, 20.0);
        frame(&with, false, vec![egui::Event::PointerMoved(title)]);
        let closed = frame(&with, false, Vec::new()).words;
        assert_eq!(texts(&closed), [""; 0], "a closed project has no button");
        let words = frame(&with, true, Vec::new()).words;
        assert_eq!(texts(&words), ["remove"], "under the pointer");
        let pos = words[0].center;
        let click = |pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        frame(&with, true, vec![egui::Event::PointerMoved(pos)]);
        frame(&with, true, vec![click(true)]);
        let action = frame(&with, true, vec![click(false)]).action;
        assert!(matches!(action, Some(ProjectAction::Remove(found)) if found == project));
    }

    #[test]
    fn pull_asks_the_worker_or_opens_the_dialog_and_waits_for_the_fetch() {
        let mut app = empty_app();
        let project = PathBuf::from("/repo");
        let ready = RepoState::Ready(empty_snapshot(&project));
        app.repos.insert(project.clone(), ready);
        let order = |rebase_onto: Option<&str>| {
            return PullOrder {
                branch: branch_name("feature"),
                rebase_onto: rebase_onto.map(ref_name),
            };
        };
        app.pull(project.clone(), order(None));
        assert!(app.dialog.is_none(), "no question to move forward");
        assert!(app.fetching.contains(&project));
        let upstream = "refs/remotes/origin/feature";
        app.pull(project.clone(), order(Some(upstream)));
        assert!(app.dialog.is_none(), "a fetch is in progress");
        app.receive(Response::Pulled(
            project.clone(),
            branch_name("feature"),
            Err(pull::Refusal::OwnCommits),
        ));
        assert!(app.fetching.is_empty());
        app.pull(project.clone(), order(Some(upstream)));
        assert!(matches!(app.dialog, Some(Dialog::Rebase(_))));
        assert!(app.fetching.contains(&project));
        app.receive(Response::PullPlanned(
            project,
            branch_name("feature"),
            ref_name(upstream),
            Err(pull::Refusal::NoUpstream),
        ));
        assert!(app.fetching.is_empty(), "also after a refusal");
    }

    #[test]
    fn pulled_text_gives_the_count_and_the_old_commit() {
        let old = Oid::from_bytes(&[1; 20]).unwrap();
        let text = |commits: usize| {
            return pulled_text(&branch_name("feature"), &Ok(pull::Pulled { commits, old }));
        };
        assert_eq!(text(0), "Pulled feature: nothing new");
        assert_eq!(text(2), "Pulled feature: 2 commits. It was at 01010101");
        let refused = pulled_text(
            &branch_name("feature"),
            &Err(fetch::Refusal::Unknown("fork".to_owned()).into()),
        );
        assert_eq!(
            refused,
            "No pull of feature: the project has no remote with the name fork"
        );
    }

    #[test]
    fn push_waits_for_the_end_of_the_fetch() {
        let mut app = empty_app();
        let project = PathBuf::from("/repo");
        app.push(project.clone(), branch_name("feature"));
        assert!(app.fetching.contains(&project));
        app.receive(Response::Pushed(
            project.clone(),
            branch_name("feature"),
            Err(push::Refusal::Rejected),
        ));
        assert!(app.fetching.is_empty(), "also after a refusal");
        let oid = Oid::from_bytes(&[1; 20]).unwrap();
        let plan = ForcePlan {
            branch: branch_name("feature"),
            commits: 2,
            lost: 1,
            old: oid,
            remote: remote_name("origin"),
            tip: oid,
        };
        app.fetching.insert(project.clone());
        app.receive(Response::Forced(project, plan, Ok(())));
        assert!(app.fetching.is_empty());
    }

    #[test]
    fn pushed_text_gives_the_count_or_the_refusal() {
        assert_eq!(
            pushed_text(&branch_name("feature"), &Ok(0)),
            "Pushed feature: nothing new"
        );
        assert_eq!(
            pushed_text(&branch_name("feature"), &Ok(1)),
            "Pushed feature: 1 commit"
        );
        assert_eq!(
            pushed_text(
                &branch_name("feature"),
                &Err(push::Refusal::OtherName("shop".to_owned()))
            ),
            "No push of feature: its upstream has an other name, shop: push it with git"
        );
    }

    #[test]
    fn rebase_text_gives_the_old_commit() {
        let tip = Oid::from_bytes(&[1; 20]).unwrap();
        let plan = Plan {
            branch: branch_name("feature"),
            onto: ref_name("refs/remotes/origin/main"),
            onto_tip: tip,
            pushed: 0,
            skipped: Vec::new(),
            tip,
            written: vec!["one".to_owned(), "two".to_owned()],
        };
        assert_eq!(
            rebase_text(
                &plan,
                &Ok(Rebased {
                    commits: 1,
                    new_tip: tip
                })
            ),
            "Rebased feature onto origin/main: 1 commit. It was at 01010101"
        );
        let refused = rebase_text(&plan, &Err(Refusal::Moved));
        assert!(refused.starts_with("No rebase of feature: "), "{refused}");
    }

    #[test]
    fn receive_delete_plan_opens_no_dialog() {
        let mut app = empty_app();
        let project = Path::new("/repo");
        let ready = RepoState::Ready(empty_snapshot(project));
        app.repos.insert(project.to_path_buf(), ready);
        app.receive_delete_plan(project, &branch_name("fix"), Err(delete::Refusal::Head));
        assert!(app.dialog.is_none(), "the user closed it");
        app.open_dialog(project, Topic::DeleteBranch(branch_name("fix")));
        assert!(matches!(app.dialog, Some(Dialog::Delete(_))), "at once");
    }

    #[test]
    fn receive_switch_shows_the_worktree_that_has_the_branch() {
        let project = PathBuf::from("/project");
        let mut snap = empty_snapshot(&project);
        snap.worktrees = ["/project", "/linked"]
            .map(|folder| {
                return WorktreeInfo {
                    branch: None,
                    changes: WorktreeStatus::default(),
                    head: None,
                    locked: false,
                    name: folder.to_owned(),
                    path: PathBuf::from(folder),
                    prunable: false,
                    versus_main: None,
                };
            })
            .to_vec();
        let linked = item("refs/heads/feat-w", Some(1));
        let tip = linked.tip;
        snap.items = vec![linked];
        let mut app = empty_app();
        app.repos.insert(project.clone(), RepoState::Ready(snap));
        app.receive_switch(&project, &Ok(branch_name("feature")));
        assert_eq!(app.notifications.texts(), ["Switched to feature"]);
        let refused = SwitchError::CheckedOut(branch_name("feat-w"), PathBuf::from("/linked"));
        app.receive_switch(&project, &Err(refused));
        assert_eq!(app.selected, Some(ChangeSet::Commit(tip)));
        assert_eq!(
            app.notifications.texts().len(),
            2,
            "the refusal comes after the switch"
        );
    }

    fn remote_branch(branch: &str) -> delete_remote_branch::Target {
        return delete_remote_branch::Target {
            branch: branch_name(branch),
            remote: remote_name("fork"),
        };
    }

    #[test]
    fn remove_and_prune_texts_give_the_folder_and_the_count() {
        let folder = Path::new("/dev/.worktrees/project-feature");
        assert_eq!(
            removed_text(folder, &Ok(())),
            "Removed the worktree /dev/.worktrees/project-feature"
        );
        let locked = removed_text(folder, &Err(worktree::Refusal::Locked));
        assert_eq!(
            locked,
            "No removal of /dev/.worktrees/project-feature: the worktree is locked: unlock it with \
             git worktree unlock"
        );
        assert_eq!(pruned_text(&Ok(2)), "Pruned 2 missing worktrees");
    }

    #[test]
    fn reset_text_gives_the_old_commit() {
        let order = Order {
            branch: branch_name("feature"),
            target: Oid::from_bytes(&[2; 20]).unwrap(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
        };
        assert_eq!(
            reset_text(&order, &Ok(())),
            "Reset feature to 02020202. It was at 01010101"
        );
        let refused = reset_text(&order, &Err(reset::Refusal::Moved));
        assert!(refused.starts_with("No reset of feature: "), "{refused}");
    }

    #[test]
    fn rewritten_text_gives_the_old_commit() {
        let at = Oid::from_bytes(&[1; 20]).unwrap();
        let order = rewrite::Order {
            branch: branch_name("shop"),
            edit: Edit::MoveUp(at),
            tip: at,
        };
        assert_eq!(
            rewritten_text(&order, &Ok(at)),
            "Moved 01010101 up on shop. It was at 01010101"
        );
        assert_eq!(
            rewritten_text(&order, &Err(rewrite::Refusal::SameLines)),
            "No move on shop: the two commits change the same lines"
        );
    }

    #[test]
    fn row_masks_mark_the_first_parents_of_the_worktrees() {
        // `shop` is a merge of 2 and 5: 5 is not one of its first parents
        let mut snap = commit_menu::tests::snapshot();
        snap.worktrees.truncate(1);
        let active: Vec<_> = snap
            .commits
            .iter()
            .zip(row_masks(&snap))
            .filter(|(_, mask)| return mask & ACTIVE != 0)
            .map(|(commit, _)| return commit.oid)
            .collect();
        assert_eq!(active, [6, 2, 1].map(commit_menu::tests::oid));
    }

    #[test]
    fn set_text_does_not_show_the_url() {
        let change = Change::Origin("https://me:secret@example.invalid/a.git".to_owned());
        assert_eq!(set_text(&change, &Ok(())), "Changed the URL of origin");
        let refused = set_text(&change, &Err(WriteError::InvalidUrl));
        assert!(!refused.contains("secret"), "{refused}");
    }

    #[test]
    fn shows_diff_ties_the_diff_of_a_file_to_its_worktree() {
        let (here, other) = (PathBuf::from("/here"), PathBuf::from("/other"));
        let worktree = Some(ChangeSet::Worktree(here.clone()));
        assert!(shows_diff(
            worktree.as_ref(),
            &ChangeSet::Staged(here.clone())
        ));
        assert!(shows_diff(
            worktree.as_ref(),
            &ChangeSet::Unstaged(here.clone())
        ));
        assert!(!shows_diff(worktree.as_ref(), &ChangeSet::Unstaged(other)));
        let commit = ChangeSet::Commit(Oid::from_bytes(&[1; 20]).unwrap());
        assert!(shows_diff(Some(&commit), &commit));
        assert!(!shows_diff(None, &ChangeSet::Staged(here)));
    }

    #[test]
    fn sidebar_header_has_its_line_at_the_height_of_the_graph() {
        let mut app = empty_app();
        let mut snap = commit_menu::tests::snapshot();
        snap.graph.rows = vec![graph::Row::default(); snap.commits.len()];
        let ctx = theme::tests::context();
        let mut first_line = |is_graph: bool| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                if is_graph {
                    // The margin of the center
                    ui.add_space(theme::PANEL_MARGIN.topf());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    app.graph(ui, &snap);
                    return;
                }
                app.sidebar(ui);
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            let lines = output.shapes.iter().filter_map(|clipped| {
                #[expect(clippy::wildcard_enum_match_arm, reason = "only a line has two points")]
                match &clipped.shape {
                    egui::Shape::LineSegment { points, .. } => {
                        let [start, end] = *points;
                        let is_flat = (start.y - end.y).abs() < 0.1 && end.x - start.x > 100.0;
                        return is_flat.then_some(start.y);
                    }
                    _ => return None,
                }
            });
            return lines.fold(f32::INFINITY, f32::min);
        };
        let [sidebar, graph] = [false, true].map(&mut first_line);
        assert!(sidebar.is_finite());
        assert!((sidebar - graph).abs() < 0.1, "{sidebar} {graph}");
    }

    #[test]
    fn sidebar_moves_a_project_with_a_drag_of_its_title() {
        let [first, second, third] = ["/first", "/second", "/third"].map(PathBuf::from);
        let mut app = empty_app();
        app.saved.projects = vec![first.clone(), second.clone(), third.clone()];
        let ctx = theme::tests::context();
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.sidebar(ui));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
        };
        let button = |pos, pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        let list = theme::PANEL_MARGIN.topf() + theme::HEADER_H;
        let title = egui::pos2(20.0, list + theme::TITLE_H / 2.0);
        let end = egui::pos2(20.0, 200.0);
        frame(Vec::new());
        for events in [
            vec![egui::Event::PointerMoved(title)],
            vec![button(title, true)],
            vec![egui::Event::PointerMoved(end)],
            vec![button(end, false)],
        ] {
            frame(events);
        }
        assert_eq!(app.saved.projects, [second, third, first]);
        assert_eq!(app.saved.active, None, "a drag is not a click");
    }

    #[test]
    fn sidebar_opens_only_the_active_project() {
        let [first, second, third] = ["/first", "/second", "/third"].map(PathBuf::from);
        let mut app = empty_app();
        app.saved.projects = vec![first.clone(), second.clone(), third.clone()];
        app.saved.active = Some(first.clone());
        for project in [&first, &second, &third] {
            let mut snap = empty_snapshot(project);
            let name = project.file_name().unwrap().to_string_lossy();
            snap.name = format!("title-{name}");
            snap.items = vec![Item {
                divergence: None,
                is_rewritten: false,
                key: item_key(&format!("refs/heads/branch-{name}")),
                kind: ItemKind::LocalBranch,
                name: format!("branch-{name}"),
                tip: Oid::from_bytes(&[1; 20]).unwrap(),
                worktree: None,
            }];
            app.repos.insert(project.clone(), RepoState::Ready(snap));
        }
        let ctx = theme::tests::context();
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.sidebar(ui));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            let places: HashMap<String, egui::Pos2> = output
                .shapes
                .iter()
                .filter_map(|clipped| return text_place(&clipped.shape))
                .map(|place| {
                    // Without the mark of the accordion
                    let name = place.text.rsplit(' ').next().unwrap_or_default();
                    return (name.to_owned(), place.center);
                })
                .collect();
            return places;
        };
        let places = frame(Vec::new());
        assert!(places.contains_key("branch-first"), "open");
        assert!(!places.contains_key("branch-second"), "closed");
        let title = places["title-second"];
        let gap = places["title-third"].y - title.y;
        assert!(
            gap > theme::TITLE_H - 1.0,
            "the rows of the open project do not bring the titles together: {gap}"
        );
        let click = |pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                // Far from the text: the title takes the full width
                pos: egui::pos2(20.0, title.y),
                pressed,
            };
        };
        frame(vec![egui::Event::PointerMoved(egui::pos2(20.0, title.y))]);
        frame(vec![click(true)]);
        frame(vec![click(false)]);
        let after = frame(Vec::new());
        assert!(after.contains_key("branch-second"), "the click opens it");
        assert!(!after.contains_key("branch-first"), "the other one closes");
    }

    #[test]
    fn sidebar_panel_keeps_its_first_width_without_a_project() {
        let mut app = empty_app();
        let ctx = theme::tests::context();
        let mut frame = || {
            let mut width = 0.0;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                width = app.sidebar_panel(ui, Frame::new());
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return width;
        };
        frame();
        let width = frame();
        assert!((width - SIDEBAR_W).abs() < 2.0, "{width}");
    }

    #[test]
    fn sidebar_panel_keeps_its_width_when_the_user_drags_the_scroll_bar() {
        let mut app = empty_app();
        app.saved.projects = (0..40_u8)
            .map(|name| return PathBuf::from(format!("/project-{name}")))
            .collect();
        let ctx = theme::tests::context();
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 500.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                app.sidebar_panel(ui, Frame::new());
            });
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return (output.shapes.clone(), app.saved.sidebar_w);
        };
        let first_title = |shapes: &[ClippedShape]| {
            return shapes
                .iter()
                .filter_map(|clipped| return text_place(&clipped.shape))
                .find(|place| return place.text == "project-10")
                .map(|place| return place.center.y)
                .unwrap();
        };
        frame(Vec::new());
        let (before, _) = frame(Vec::new());
        // The side of the bar that is near the border
        let list = theme::PANEL_MARGIN.topf() + theme::HEADER_H;
        let start = egui::pos2(SIDEBAR_W - SCROLL_GAP - 1.0, list + 10.0);
        let end = start + egui::vec2(30.0, 40.0);
        let button = |pos, pressed| {
            return egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
                pos,
                pressed,
            };
        };
        frame(vec![egui::Event::PointerMoved(start)]);
        frame(vec![button(start, true)]);
        frame(vec![egui::Event::PointerMoved(end)]);
        frame(vec![button(end, false)]);
        let (after, chosen) = frame(Vec::new());
        assert_eq!(chosen, None, "the panel keeps its width");
        assert!(first_title(&after) < first_title(&before), "the list moves");
    }

    #[test]
    fn tagged_text_tells_if_the_tag_is_pushed() {
        let mut order = tag::Order {
            at: Oid::from_bytes(&[1; 20]).unwrap(),
            name: tag_name("v1"),
            remote: None,
        };
        assert_eq!(
            tagged_text(&order, &Ok(())),
            "Created the tag v1 at 01010101"
        );
        order.remote = Some(remote_name("origin"));
        assert_eq!(
            tagged_text(&order, &Ok(())),
            "Created the tag v1, and pushed it to origin"
        );
    }

    #[test]
    fn take_active_snapshot_takes_only_a_loaded_project() {
        let project = PathBuf::from("/project");
        let mut app = empty_app();
        assert!(app.take_active_snapshot().is_none(), "no active project");
        app.saved.active = Some(project.clone());
        assert!(app.take_active_snapshot().is_none(), "not in the list");
        app.repos.insert(project.clone(), RepoState::Loading);
        assert!(app.take_active_snapshot().is_none(), "not loaded");
        assert!(matches!(app.repos.get(&project), Some(RepoState::Loading)));
        app.repos
            .insert(project.clone(), RepoState::Ready(empty_snapshot(&project)));
        assert!(app.take_active_snapshot().is_some());
        assert!(app.repos.is_empty());
    }

    fn text_place(shape: &egui::Shape) -> Option<TextPlace> {
        #[expect(clippy::wildcard_enum_match_arm, reason = "only a text has a text")]
        match shape {
            egui::Shape::Text(text) => {
                return Some(TextPlace {
                    center: shape.visual_bounding_rect().center(),
                    text: text.galley.text().to_owned(),
                });
            }
            _ => return None,
        }
    }

    #[test]
    fn the_arrows_select_the_files_and_enter_shows_the_diff() {
        let project = PathBuf::from("/project");
        let snap = changed_snapshot(&project, vec![changed_file("a"), changed_file("b")]);
        let mut app = empty_app();
        app.selected = Some(ChangeSet::Worktree(project.clone()));
        let state = |shown_app: &GitkreeApp| {
            return shown_app.diff.as_ref().map(|diff| {
                return (diff.file.path.clone(), diff.shown);
            });
        };
        app.navigate(&snap, Navigation::File(Step::Forward));
        assert_eq!(
            state(&app),
            Some((PathBuf::from("a"), false)),
            "selected, not shown"
        );
        assert!(app.reveals_file);
        app.navigate(&snap, Navigation::File(Step::Forward));
        app.navigate(&snap, Navigation::Toggle);
        assert_eq!(state(&app), Some((PathBuf::from("b"), true)), "shown");
        app.navigate(&snap, Navigation::File(Step::Forward));
        app.navigate(&snap, Navigation::File(Step::Back));
        assert_eq!(
            state(&app),
            Some((PathBuf::from("a"), true)),
            "the diff follows"
        );
        app.hide_diff();
        assert_eq!(
            state(&app),
            Some((PathBuf::from("a"), false)),
            "Esc keeps the file"
        );
        app.toggle_diff(
            &project,
            ChangeSet::Unstaged(project.clone()),
            changed_file("a"),
        );
        assert_eq!(
            state(&app),
            Some((PathBuf::from("a"), true)),
            "a click shows it again"
        );
    }

    #[test]
    fn the_arrows_up_and_down_select_the_rows_of_the_graph() {
        let project = PathBuf::from("/project");
        let mut snap = changed_snapshot(&project, vec![changed_file("a")]);
        let (first, second) = (
            Oid::from_bytes(&[1; 20]).unwrap(),
            Oid::from_bytes(&[2; 20]).unwrap(),
        );
        snap.commits = vec![git_commit(first), git_commit(second)];
        snap.index = HashMap::from([(first, 0), (second, 1)]);
        let worktree = ChangeSet::Worktree(project.clone());
        let mut app = empty_app();
        app.navigate(&snap, Navigation::Row(Step::Forward));
        assert_eq!(app.selected, Some(worktree.clone()), "the first row");
        app.navigate(&snap, Navigation::Row(Step::Back));
        assert_eq!(app.selected, Some(worktree), "no row before the first one");
        app.navigate(&snap, Navigation::File(Step::Forward));
        app.navigate(&snap, Navigation::Row(Step::Forward));
        assert_eq!(app.selected, Some(ChangeSet::Commit(first)));
        assert_eq!(app.reveal_row, Some(1));
        app.close_old_diff(Some(&snap));
        assert!(app.diff.is_none(), "a new row has no selected file");
        app.navigate(&snap, Navigation::Row(Step::Forward));
        app.navigate(&snap, Navigation::Row(Step::Forward));
        assert_eq!(
            app.selected,
            Some(ChangeSet::Commit(second)),
            "no row after the last one"
        );
        let staged = ChangeSet::Staged(project);
        assert_eq!(
            next_row(&snap, Some(&staged), Step::Forward).map(|next| return next.row),
            Some(1)
        );
    }

    #[test]
    fn the_commit_form_is_above_the_files_and_stays_at_its_place() {
        let folder = PathBuf::from("/repo");
        let many: Vec<ChangedFile> = (0_u8..200)
            .map(|index| return changed_file(&format!("file{index}")))
            .collect();
        for unstaged in [Vec::new(), many.clone()] {
            let mut app = empty_app();
            let is_alone = unstaged.is_empty();
            let mut snap = changed_snapshot(&folder, unstaged);
            let ctx = theme::tests::context();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(380.0, 700.0),
                )),
                ..Default::default()
            };
            let find = |tested: &mut GitkreeApp, shown: &RepoSnapshot, name: &str| {
                let mut output = ctx.run_ui(input.clone(), |ui| {
                    tested.worktree_details(ui, shown, &folder);
                });
                // egui stops the test when nothing draws the textures
                output.textures_delta.clear();
                return output
                    .shapes
                    .iter()
                    .filter_map(|clipped| return text_place(&clipped.shape))
                    .find(|place| return place.text == name)
                    .map(|place| return place.center);
            };
            let before = find(&mut app, &snap, "Commit").unwrap();
            snap.worktrees[0].changes.staged = many.clone();
            let place = find(&mut app, &snap, "Commit").unwrap();
            assert_eq!(before, place, "a staged file does not move it");
            assert!(place.x > 300.0, "on the right: {place}");
            let unstage_all = icons::stage_all(Action::Unstage);
            let staged = find(&mut app, &snap, unstage_all).unwrap();
            assert!(
                place.y < staged.y && staged.y < 680.0,
                "under the form: {staged}"
            );
            assert!((staged.x - place.x).abs() < 40.0, "on the right: {staged}");
            match find(&mut app, &snap, icons::stage_all(Action::Stage)) {
                None => assert!(is_alone, "the unstaged files show"),
                Some(first) => assert!(first.y < staged.y, "the unstaged files are first"),
            }
            app.drafts.insert(folder.clone(), Draft::running());
            assert!(find(&mut app, &snap, unstage_all).is_none(), "in progress");
        }
    }

    #[test]
    fn the_diff_of_an_uncommitted_file_follows_the_worktree() {
        let project = PathBuf::from("/project");
        let mut app = empty_app();
        app.selected = Some(ChangeSet::Worktree(project.clone()));
        let change_set = ChangeSet::Unstaged(project.clone());
        app.toggle_diff(&project, change_set, changed_file("a"));
        let mut deleted = changed_file("a");
        deleted.kind = ChangeKind::Deleted;
        let snap = changed_snapshot(&project, vec![deleted]);
        app.close_old_diff(Some(&snap));
        app.receive_snapshot(&project, snap);
        let kind = app.diff.as_ref().map(|diff| return diff.file.kind);
        assert_eq!(kind, Some(ChangeKind::Deleted), "a new kind of change");
        let other = changed_snapshot(&project, vec![changed_file("b")]);
        app.receive_snapshot(&project, other);
        assert!(app.diff.is_none(), "the file has no change any more");
    }

    #[test]
    fn the_pencil_is_on_the_right_of_the_title_and_opens_the_edit() {
        for summary in ["short", &"a long title ".repeat(20)] {
            let mut app = empty_app();
            let mut snap = commit_menu::tests::snapshot();
            // The commit 3 of the branch shop-cart
            let commit = &mut snap.commits[3];
            summary.clone_into(&mut commit.summary);
            let oid = commit.oid;
            let ctx = theme::tests::context();
            let run = |tested: &mut GitkreeApp, events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    ui.set_max_width(360.0);
                    tested.commit_details(ui, &snap, oid);
                });
                // egui stops the test when nothing draws the textures
                output.textures_delta.clear();
                return output.shapes.clone();
            };
            let shapes = run(&mut app, Vec::new());
            let place = |text: &str| {
                return shapes
                    .iter()
                    .find(|clipped| {
                        return text_place(&clipped.shape)
                            .is_some_and(|found| return found.text == text);
                    })
                    .map(|clipped| return clipped.shape.visual_bounding_rect())
                    .unwrap();
            };
            let (title, pencil) = (place(summary), place(icons::EDIT));
            assert!(title.right() < pencil.left(), "{title} {pencil}");
            let gap = pencil.center().y - title.top();
            assert!((0.0..20.0).contains(&gap), "on the first line: {gap}");
            for pressed in [true, false] {
                let event = egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                    pos: pencil.center(),
                    pressed,
                };
                run(
                    &mut app,
                    vec![egui::Event::PointerMoved(pencil.center()), event],
                );
            }
            assert!(app.edit.is_some());
        }
    }

    #[test]
    fn the_smallest_window_shows_the_files() {
        // The window without the footer and the margins of the panel
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 440.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let shown = |frame: &mut dyn FnMut(&mut egui::Ui)| {
            let mut output = theme::tests::context().run_ui(input.clone(), |ui| frame(ui));
            // egui stops the test when nothing draws the textures
            output.textures_delta.clear();
            return output
                .shapes
                .iter()
                .filter_map(|clipped| {
                    let rect = clipped.shape.visual_bounding_rect();
                    let is_visible =
                        clipped.clip_rect.contains_rect(rect) && screen.contains_rect(rect);
                    return text_place(&clipped.shape).filter(|_| return is_visible);
                })
                .map(|place| return place.text)
                .collect::<Vec<_>>();
        };
        let mut app = empty_app();
        let mut snap = commit_menu::tests::snapshot();
        let commit = snap.commits.first_mut().unwrap();
        commit.description = "a line\n".repeat(200);
        let oid = commit.oid;
        app.files = Some(CommitFiles {
            project: snap.path.clone(),
            range: CommitRange::one(oid),
            state: FilesState::Ready(vec![changed_file("cart.rs"); 50]),
        });
        let details = shown(&mut |ui| app.commit_details(ui, &snap, oid));
        assert!(
            details.iter().any(|text| return text == "cart.rs"),
            "{details:?}"
        );

        let folder = PathBuf::from("/repo");
        let mut changed = changed_snapshot(&folder, vec![changed_file("a"); 50]);
        changed.worktrees[0].changes.staged = vec![changed_file("b"); 50];
        app.drafts.insert(folder.clone(), Draft::long());
        let lists = shown(&mut |ui| app.worktree_details(ui, &changed, &folder));
        for wanted in ["a", "b", "Commit"] {
            assert!(
                lists.iter().any(|text| return text == wanted),
                "{wanted}: {lists:?}"
            );
        }
    }

    #[test]
    fn uncommitted_rows_have_the_name_of_the_item_and_the_color_of_its_branch() {
        let mut snap = changed_snapshot(Path::new("/project"), vec![changed_file("a")]);
        snap.items.insert(0, item("dev", None));
        let visuals = egui::Visuals::dark();
        let rows: Vec<_> = uncommitted_rows(&snap, &visuals)
            .iter()
            .map(|row| return (row.name.to_owned(), row.color, row.count))
            .collect();
        // The last commit of the worktree is not in a branch: gray
        let gray = visuals.weak_text_color();
        assert_eq!(rows, [("main".to_owned(), gray, 1)]);
    }
}
