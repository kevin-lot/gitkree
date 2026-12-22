//! Main view: virtualized history with a hand-drawn graph. The lanes have the colors of the
//! branches: the commits of the main branch are gray.

use eframe::egui::{
    self,
    Align2,
    Color32,
    CornerRadius,
    FontId,
    Pos2,
    Rect,
    Sense,
    Stroke,
    StrokeKind,
    Vec2,
    epaint::CubicBezierShape,
    text::{
        LayoutJob,
        TextFormat,
        TextWrapping,
    },
};
use std::collections::{
    BTreeMap,
    HashSet,
};
use std::f32::consts::TAU;
use std::path::Path;
use std::time::Duration;

use git2::Oid;
use jiff::Timestamp;

use gitkree_core::changes::ChangeSet;
use gitkree_core::git::{
    CommitRow,
    RefKind,
    RefLabel,
    RepoSnapshot,
};
use gitkree_core::graph::Row;

use gitkree_exit::OrNone as _;

use crate::commit_menu::{
    self,
    CommitAction,
};
use crate::drag::{
    self,
    DragKind,
};
use crate::{
    icons,
    theme,
    time_marks,
};

/// The colors of the branches (sidebar, lanes, rings).
const BRANCH_COLORS: [Color32; 12] = [
    Color32::from_rgb(0xff, 0xd1, 0x66),
    Color32::from_rgb(0x06, 0xd6, 0xa0),
    Color32::from_rgb(0xef, 0x47, 0x6f),
    Color32::from_rgb(0x11, 0x8a, 0xb2),
    Color32::from_rgb(0xc7, 0x7d, 0xff),
    Color32::from_rgb(0xff, 0x8c, 0x42),
    Color32::from_rgb(0x8a, 0xc9, 0x26),
    Color32::from_rgb(0x5c, 0x7c, 0xfa),
    Color32::from_rgb(0xff, 0x8f, 0xc7),
    Color32::from_rgb(0x4d, 0xd0, 0xe1),
    Color32::from_rgb(0xb0, 0x7d, 0x4f),
    Color32::from_rgb(0xd6, 0x3a, 0xc8),
];

/// The strength of the colors of the branches: 1 is the full color.
const BRANCH_COLOR_STRENGTH: f32 = 0.75;
/// The width of each branch label. A longer name ends with "…".
const BRANCH_LABEL_W: f32 = 180.0;
const CHIP_FONT: f32 = 12.0;
const CHIP_GAP: f32 = 6.0;
const CHIP_H: f32 = 20.0;
const CHIP_PAD: f32 = 8.0;
/// The space between the columns of a row.
const COL_GAP: f32 = 16.0;
/// The dashes of the line from the uncommitted changes to the last commit. With the gap, they divide
/// the height of a row: the line continues in the next row.
const DASH: f32 = 3.0;
const DASH_GAP: f32 = 2.0;
/// The most words of a description that a row shows.
const DESCRIPTION_WORDS: usize = 40;
const LANE_W: f32 = 18.0;
/// The size of the text of a time mark.
const MARK_FONT: f32 = 11.0;
/// The time between two updates of the time marks.
const MARK_UPDATE: Duration = Duration::from_secs(60);
/// The width of the column of the time marks.
const MARK_W: f32 = 90.0;
/// The most lanes that the graph column shows.
const MAX_LANES: usize = 40;
const NODE_R: f32 = 5.0;
/// The padding around the labels of a column.
const POPUP_PAD: f32 = 6.0;
const ROW_H: f32 = 30.0;
/// The width of each tag label. A longer name ends with "…".
const TAG_LABEL_W: f32 = 100.0;

/// The row of a worktree with changes that are not committed.
pub(crate) struct UncommittedRow<'view> {
    pub color: Color32,
    /// The number of the files.
    pub count: usize,
    pub folder: &'view Path,
    /// True for a linked worktree: its name gets the icon.
    pub is_linked: bool,
    /// The row where the line to the last commit ends.
    pub line_end: usize,
    /// The name of the worktree, as in the sidebar.
    pub name: &'view str,
}

pub(crate) struct ViewState<'view> {
    /// What the user chooses in the menu of the commits.
    pub action: &'view mut Option<CommitAction>,
    /// The rows of the last commits of the worktrees: they get a ring.
    pub heads: &'view [usize],
    /// For each row, the masks of the lanes at its top.
    pub lane_masks: &'view [Vec<u64>],
    /// The commits that the user selected together, the last one first. Empty for one commit.
    pub marked: &'view mut Vec<Oid>,
    /// For each row, bit k is set when the commit has the color k of the branches. The commits of the
    /// main branch have no bit: they are gray.
    pub masks: &'view [u64],
    /// The row to bring into the view with the least scroll: the keyboard moves the selection.
    pub reveal: &'view mut Option<usize>,
    pub scroll_to: &'view mut Option<usize>,
    pub selected: &'view mut Option<ChangeSet>,
    /// The full name of the branch that the user double-clicks.
    pub switch: &'view mut Option<String>,
    /// The first rows of the graph.
    pub uncommitted: &'view [UncommittedRow<'view>],
}

/// A label: a text on a background.
struct Chip {
    color: Color32,
    fill: Color32,
    left: f32,
    /// The height of the middle of the label.
    middle: f32,
    width: f32,
}

impl Chip {
    /// Draws the label. A text that is too long ends with "…".
    fn draw(&self, painter: &egui::Painter, text: &str) {
        let mut job = LayoutJob::simple_singleline(
            text.to_owned(),
            FontId::proportional(CHIP_FONT),
            self.color,
        );
        job.wrap = TextWrapping::truncate_at_width(self.width - 2.0 * CHIP_PAD);
        let galley = painter.layout_job(job);
        let rect = Rect::from_min_size(
            Pos2::new(self.left, self.middle - CHIP_H / 2.0),
            Vec2::new(self.width, CHIP_H),
        );
        painter.rect_filled(rect, CornerRadius::same(6), self.fill);
        painter.galley(
            Pos2::new(self.left + CHIP_PAD, self.middle - galley.size().y / 2.0),
            galley,
            self.color,
        );
    }
}

/// What a row of the graph shows.
#[derive(Clone, Copy)]
enum RowKind<'view> {
    Commit(&'view CommitRow),
    Uncommitted(&'view UncommittedRow<'view>),
}

impl RowKind<'_> {
    fn change_set(self) -> ChangeSet {
        match self {
            Self::Commit(commit) => return ChangeSet::Commit(commit.oid),
            Self::Uncommitted(changes) => return ChangeSet::Worktree(changes.folder.to_path_buf()),
        }
    }

    fn is_marked(self, marked: &[Oid]) -> bool {
        match self {
            Self::Commit(commit) => return marked.contains(&commit.oid),
            Self::Uncommitted(_) => return false,
        }
    }

    fn is_selected(self, selected: Option<&ChangeSet>) -> bool {
        match (self, selected) {
            (Self::Commit(commit), Some(ChangeSet::Commit(oid))) => return commit.oid == *oid,
            (Self::Uncommitted(changes), Some(ChangeSet::Worktree(folder))) => {
                return changes.folder == folder;
            }
            // A file of a worktree has a diff, but the selection is the worktree
            (_, None)
            | (
                Self::Commit(_),
                Some(ChangeSet::Staged(_) | ChangeSet::Unstaged(_) | ChangeSet::Worktree(_)),
            )
            | (
                Self::Uncommitted(_),
                Some(ChangeSet::Commit(_) | ChangeSet::Staged(_) | ChangeSet::Unstaged(_)),
            ) => return false,
        }
    }

    /// What the row shows, also when its position changes.
    fn key(self) -> String {
        match self {
            Self::Commit(commit) => return commit.oid.to_string(),
            Self::Uncommitted(changes) => return changes.folder.display().to_string(),
        }
    }
}

/// A row on the screen.
struct RowView<'view> {
    is_hovered: bool,
    /// The masks of the lanes at the top of the row.
    lanes: &'view [u64],
    /// Bit k is set when the commit has the color k of the branches.
    mask: u64,
    painter: egui::Painter,
    rect: Rect,
    row: usize,
}

impl RowView<'_> {
    /// The mask of a lane at the top of the row.
    fn lane_mask(&self, lane: usize) -> u64 {
        return self.lanes.get(lane).copied().unwrap_or(0);
    }

    /// Writes a text in a column of the row.
    fn text(&self, x: f32, text: &str, font: &FontId, color: Color32) {
        self.painter.text(
            Pos2::new(x, self.rect.center().y),
            Align2::LEFT_CENTER,
            text,
            font.clone(),
            color,
        );
    }
}

/// What all the rows share: the positions, the fonts and the colors.
struct Scene<'view> {
    /// The width of the branch column.
    branches_w: f32,
    font: FontId,
    /// The width of the graph column.
    graph_w: f32,
    /// The rows of the last commits of the worktrees.
    heads: &'view [usize],
    hover_fill: Color32,
    /// The branches of the linked worktrees: their labels get an icon.
    linked_branches: HashSet<&'view str>,
    /// The line of a time mark.
    mark_stroke: Stroke,
    /// For each row below a time mark, the text of the mark.
    marks: BTreeMap<usize, String>,
    panel_fill: Color32,
    /// The columns of labels go on a layer over the rows.
    popup: egui::Painter,
    popup_fill: Color32,
    popup_stroke: Stroke,
    selected_fill: Color32,
    text_color: Color32,
    uncommitted: &'view [UncommittedRow<'view>],
    /// The lane of the line that starts at each uncommitted row.
    uncommitted_lanes: Vec<Option<usize>>,
    weak_color: Color32,
}

impl<'view> Scene<'view> {
    /// Draws the node of a commit, with a ring when it is the last commit of a worktree.
    fn draw_commit_node(&self, view: &RowView<'_>, graph: &Row, commit: &CommitRow) {
        let (painter, node) = (self.graph_painter(view), self.node(view, graph));
        let color = self.mask_color(view.mask);
        let (fill, stroke) = match commit.parents.as_slice() {
            [] | [_] => (color, Stroke::NONE),
            // A merge is a hollow circle
            [..] => (self.panel_fill, Stroke::new(1.8, color)),
        };
        painter.circle(node, NODE_R, fill, stroke);
        if self.heads.contains(&view.row) {
            painter.circle_stroke(node, NODE_R + 3.0, Stroke::new(1.5, color));
        }
    }

    fn draw_commit_row(&self, view: &RowView<'_>, graph: &Row, commit: &CommitRow) {
        let (branches, tags) = split_refs(&commit.refs);
        // Before the graph: the lanes go over the line
        self.draw_mark(view);
        self.draw_labels(view, &view.painter, view.rect.left(), &branches);
        self.draw_lanes(view, graph);
        self.draw_commit_node(view, graph, commit);
        self.draw_texts(view, commit, &tags);
    }

    /// Draws the first label and a counter, or all the labels in a column when the mouse is on
    /// the row.
    fn draw_labels(&self, view: &RowView<'_>, painter: &egui::Painter, x: f32, refs: &[&RefLabel]) {
        let middle = view.rect.center().y;
        if refs.len() > 1 && view.is_hovered {
            self.draw_popup(x, middle, refs, self.mask_color(view.mask));
            return;
        }
        let first = match refs.first() {
            None => return,
            Some(first) => first,
        };
        let visuals = &painter.ctx().global_style().visuals;
        let (fill, color) = ref_colors(visuals, first.kind, self.mask_color(view.mask));
        let mut chip = Chip {
            color,
            fill,
            left: x,
            middle,
            width: ref_w(painter, first, &self.linked_branches),
        };
        chip.draw(painter, &ref_text(first, &self.linked_branches));
        match count_text(refs) {
            None => {}
            Some(count) => {
                chip.left += chip.width + CHIP_GAP;
                chip.width = text_w(painter, &count);
                chip.draw(painter, &count);
            }
        }
    }

    /// Draws the lanes of a row. The lanes after [`MAX_LANES`] are cut: they must not cover the texts.
    fn draw_lanes(&self, view: &RowView<'_>, graph: &Row) {
        let painter = self.graph_painter(view);
        let top = |lane: usize| return Pos2::new(self.lane_x(view, lane), view.rect.top());
        let bottom = |lane: usize| return Pos2::new(self.lane_x(view, lane), view.rect.bottom());
        let node = self.node(view, graph);

        let passing = graph
            .passing
            .iter()
            .map(|&lane| return self.lane_segment(view, lane, top(lane), bottom(lane)));
        let from_top = graph
            .has_top
            .then_some(graph.lane)
            .into_iter()
            .chain(graph.incoming.iter().copied())
            .map(|lane| return self.lane_segment(view, lane, top(lane), node));
        let outgoing = graph
            .outgoing
            .iter()
            .map(|&lane| return self.node_segment(view, node, bottom(lane)));
        let mut segments: Vec<Segment> = passing.chain(from_top).chain(outgoing).collect();
        // The gray lines go below the colored ones: they must not cut them
        segments.sort_by_key(|segment| return !segment.is_gray);
        for segment in &segments {
            s_curve(&painter, segment);
        }
    }

    /// Draws the time mark at the top of a row: a line, and its text below it on the right.
    fn draw_mark(&self, view: &RowView<'_>) {
        match self.marks.get(&view.row) {
            None => {}
            Some(text) => {
                // In the row: the next row covers what goes below it
                let line_y = view.rect.top() + 0.5;
                view.painter
                    .hline(view.rect.x_range(), line_y, self.mark_stroke);
                view.painter.text(
                    Pos2::new(view.rect.right() - CHIP_PAD, line_y + 2.0),
                    Align2::RIGHT_TOP,
                    text,
                    FontId::proportional(MARK_FONT),
                    self.weak_color,
                );
            }
        }
    }

    /// Draws all the labels in a column from `x`, on a popup over the next rows. The first label
    /// is at the height `middle`. `color` is the one of their commit.
    fn draw_popup(&self, x: f32, middle: f32, refs: &[&RefLabel], color: Color32) {
        let visuals = &self.popup.ctx().global_style().visuals;
        let width = widest_w(&self.popup, refs, &self.linked_branches);
        let height = px(refs.len()) * (CHIP_H + CHIP_GAP) - CHIP_GAP;
        let back = Rect::from_min_size(
            Pos2::new(x - POPUP_PAD, middle - CHIP_H / 2.0 - POPUP_PAD),
            Vec2::new(width + 2.0 * POPUP_PAD, height + 2.0 * POPUP_PAD),
        );
        self.popup.rect(
            back,
            CornerRadius::same(6),
            self.popup_fill,
            self.popup_stroke,
            StrokeKind::Outside,
        );
        for (position, label) in refs.iter().enumerate() {
            let (fill, text_color) = ref_colors(visuals, label.kind, color);
            let chip = Chip {
                color: text_color,
                fill,
                left: x,
                middle: middle + px(position) * (CHIP_H + CHIP_GAP),
                width,
            };
            chip.draw(&self.popup, &ref_text(label, &self.linked_branches));
        }
    }

    /// Draws the tags, the summary, and the start of the description.
    fn draw_texts(&self, view: &RowView<'_>, commit: &CommitRow, tags: &[&RefLabel]) {
        let right = view.rect.right() - MARK_W - COL_GAP;
        let tags_x = view.rect.left() + self.branches_w + self.graph_w;

        let message = view
            .painter
            .with_clip_rect(Rect::from_x_y_ranges(tags_x..=right, view.rect.y_range()));
        self.draw_labels(view, &message, tags_x, tags);
        let tags_w = match tags {
            [] => 0.0,
            [..] => group_w(&message, tags, &self.linked_branches) + COL_GAP,
        };
        let left = tags_x + tags_w;
        let (text_color, weak_color) = (self.text_color, self.weak_color);
        let mut job = LayoutJob::single_section(
            commit.summary.clone(),
            TextFormat::simple(self.font.clone(), text_color),
        );
        job.append(
            &first_words(&commit.description),
            COL_GAP,
            TextFormat::simple(self.font.clone(), weak_color),
        );
        job.wrap = TextWrapping::truncate_at_width((right - left).max(0.0));
        let galley = message.layout_job(job);
        let top = view.rect.center().y - galley.size().y / 2.0;
        message.galley(Pos2::new(left, top), galley, text_color);
    }

    /// Draws the row of a worktree with changes that are not committed: its name, a hollow node and
    /// the number of the files.
    fn draw_uncommitted_row(
        &self,
        view: &RowView<'_>,
        graph: &Row,
        uncommitted: &UncommittedRow<'_>,
    ) {
        let visuals = &view.painter.ctx().global_style().visuals;
        let text = uncommitted_name(uncommitted);
        let name = Chip {
            color: theme::ink(visuals, uncommitted.color),
            fill: theme::tint(visuals, uncommitted.color),
            left: view.rect.left(),
            middle: view.rect.center().y,
            width: text_w(&view.painter, &text).min(BRANCH_LABEL_W),
        };
        name.draw(&view.painter, &text);
        self.draw_lanes(view, graph);
        let node = self.node(view, graph);
        let painter = self.graph_painter(view);
        painter.circle_filled(node, NODE_R, self.panel_fill);
        painter.extend(dashes(&circle(node), Stroke::new(1.8, uncommitted.color)));
        view.text(
            view.rect.left() + self.branches_w + self.graph_w,
            &uncommitted_text(uncommitted.count),
            &self.font,
            self.text_color,
        );
    }

    /// The painter of the graph column.
    fn graph_painter(&self, view: &RowView<'_>) -> egui::Painter {
        let left = view.rect.left() + self.branches_w;
        return view.painter.with_clip_rect(Rect::from_x_y_ranges(
            left..=left + self.graph_w,
            view.rect.y_range(),
        ));
    }

    /// A line that comes from the top of the row in a lane.
    fn lane_segment(&self, view: &RowView<'_>, lane: usize, start: Pos2, end: Pos2) -> Segment {
        match self.uncommitted_color(view.row, lane) {
            None => return self.mask_segment(view.lane_mask(lane), start, end),
            Some(color) => {
                return Segment {
                    color,
                    end,
                    is_dashed: true,
                    is_gray: false,
                    start,
                };
            }
        }
    }

    /// The middle of a lane.
    fn lane_x(&self, view: &RowView<'_>, lane: usize) -> f32 {
        return view.rect.left() + self.branches_w + px(lane) * LANE_W + LANE_W / 2.0;
    }

    /// The first color of a mask, or gray when the mask is empty: the main branch.
    fn mask_color(&self, mask: u64) -> Color32 {
        if mask == 0 {
            return self.weak_color;
        }
        return branch_color(usize::try_from(mask.trailing_zeros()).unwrap_or(0));
    }

    fn mask_segment(&self, mask: u64, start: Pos2, end: Pos2) -> Segment {
        return Segment {
            color: self.mask_color(mask),
            end,
            is_dashed: false,
            is_gray: mask == 0,
            start,
        };
    }

    fn new(
        ui: &egui::Ui,
        snap: &'view RepoSnapshot,
        heads: &'view [usize],
        uncommitted: &'view [UncommittedRow<'view>],
    ) -> Self {
        let visuals = ui.visuals();
        let linked_branches: HashSet<&str> = snap
            .worktrees
            .iter()
            // The first one is the main worktree
            .skip(1)
            .filter(|worktree| return worktree.head.is_some())
            .filter_map(|worktree| return worktree.branch.as_deref())
            .collect();
        // As wide as the widest group: the graph does not move when the user scrolls
        let widest = snap
            .commits
            .iter()
            .map(|commit| {
                let (branches, _) = split_refs(&commit.refs);
                return group_w(ui.painter(), &branches, &linked_branches);
            })
            .chain(uncommitted.iter().map(|row| {
                return text_w(ui.painter(), &uncommitted_name(row)).min(BRANCH_LABEL_W);
            }))
            .fold(0.0, f32::max);
        return Self {
            branches_w: widest + COL_GAP,
            font: FontId::proportional(13.0),
            graph_w: px(snap.graph.max_lanes.min(MAX_LANES)) * LANE_W + COL_GAP,
            heads,
            hover_fill: visuals.widgets.hovered.weak_bg_fill,
            linked_branches,
            mark_stroke: visuals.widgets.noninteractive.bg_stroke,
            marks: time_marks::marks(
                snap.commits.iter().map(|commit| return commit.time),
                Timestamp::now().as_second(),
            )
            .into_iter()
            .map(|(row, text)| return (row.saturating_add(uncommitted.len()), text))
            .collect(),
            panel_fill: visuals.panel_fill,
            popup: ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                ui.scope_id().with("ref_column"),
            )),
            popup_fill: visuals.window_fill,
            popup_stroke: visuals.window_stroke,
            selected_fill: visuals.selection.bg_fill.gamma_multiply(0.5),
            text_color: visuals.text_color(),
            uncommitted,
            uncommitted_lanes: snap
                .graph
                .rows
                .iter()
                .take(uncommitted.len())
                .map(|row| return row.outgoing.first().copied())
                .collect(),
            weak_color: visuals.weak_text_color(),
        };
    }

    /// The place of the node of the row.
    fn node(&self, view: &RowView<'_>, graph: &Row) -> Pos2 {
        return Pos2::new(self.lane_x(view, graph.lane), view.rect.center().y);
    }

    /// A line that goes from the node of the row to a parent.
    fn node_segment(&self, view: &RowView<'_>, start: Pos2, end: Pos2) -> Segment {
        match self.uncommitted.get(view.row) {
            None => return self.mask_segment(view.mask, start, end),
            Some(uncommitted) => {
                return Segment {
                    color: uncommitted.color,
                    end,
                    is_dashed: true,
                    is_gray: false,
                    start,
                };
            }
        }
    }

    /// The color of the uncommitted changes whose line is in this lane at the top of the row.
    fn uncommitted_color(&self, row: usize, lane: usize) -> Option<Color32> {
        return self
            .uncommitted
            .iter()
            .zip(&self.uncommitted_lanes)
            .enumerate()
            .find(|(start, (uncommitted, line_lane))| {
                return **line_lane == Some(lane) && *start < row && row <= uncommitted.line_end;
            })
            .map(|(_, (uncommitted, _))| return uncommitted.color);
    }
}

/// A line of the graph in a row.
struct Segment {
    color: Color32,
    end: Pos2,
    is_dashed: bool,
    /// No selected item contains the commits of the line.
    is_gray: bool,
    start: Pos2,
}

/// The color k of the branches, less bright than the text: the graph stays calm.
pub(crate) fn branch_color(slot: usize) -> Color32 {
    return palette(&BRANCH_COLORS, slot).gamma_multiply(BRANCH_COLOR_STRENGTH);
}

/// The color of a branch, from its name: a branch keeps its color between two loads.
pub(crate) fn color_slot(name: &str) -> usize {
    // FNV-1a: the same name gives the same number on each computer
    let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        return (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    });
    let count = u64::try_from(BRANCH_COLORS.len()).unwrap_or(1);
    return usize::try_from(hash.checked_rem(count).unwrap_or(0)).unwrap_or(0);
}

/// Scrolls the least to show a `row` of a list of rows of height `row_h`. Call it in `show_rows`,
/// before the first row that it draws: `rows.0` is this first row, and `rows.1` the row to show.
pub(crate) fn reveal_row(ui: &egui::Ui, (first, row): (usize, usize), row_h: f32) {
    // The left of the visible part: the horizontal scroll stays
    let top = ui.cursor().top() - px(first) * row_h + px(row) * row_h;
    let rect = Rect::from_min_size(Pos2::new(ui.clip_rect().left(), top), Vec2::new(1.0, row_h));
    ui.scroll_to_rect(rect, None);
}

/// The commit of a selection. The changes of a worktree have none.
pub(crate) const fn selected_commit(change_set: &ChangeSet) -> Option<Oid> {
    match change_set {
        ChangeSet::Commit(oid) => return Some(*oid),
        ChangeSet::Staged(_) | ChangeSet::Unstaged(_) | ChangeSet::Worktree(_) => return None,
    }
}

pub(crate) fn show(ui: &mut egui::Ui, snap: &RepoSnapshot, state: ViewState<'_>) {
    if snap.commits.is_empty() {
        ui.centered_and_justified(|center| return center.label("No commits"));
        return;
    }
    let ViewState {
        action,
        heads,
        lane_masks,
        marked,
        masks,
        reveal,
        scroll_to,
        selected,
        switch,
        uncommitted,
    } = state;
    let scene = Scene::new(ui, snap, heads, uncommitted);
    // The marks move when no event comes
    ui.ctx().request_repaint_after(MARK_UPDATE);

    let mut area = egui::ScrollArea::both().auto_shrink([false, false]);
    match scroll_to.take() {
        None => {}
        Some(row) => {
            let target = (px(row) * ROW_H - ui.available_height() / 3.0).max(0.0);
            area = area.vertical_scroll_offset(target);
        }
    }

    // No space between rows: the graph lines must connect
    // (and show_rows uses this spacing to calculate the visible rows)
    ui.spacing_mut().item_spacing.y = 0.0;
    area.show_rows(ui, ROW_H, snap.graph.rows.len(), |list, range| {
        match reveal.take() {
            None => {}
            Some(row) => reveal_row(list, (range.start, row), ROW_H),
        }
        let width = list.available_width().max(800.0);
        for row in range {
            let (kind, graph) = match (row_kind(snap, uncommitted, row), snap.graph.rows.get(row)) {
                (Some(kind), Some(graph)) => (kind, graph),
                (None, _) | (_, None) => continue,
            };
            let (_, rect) = list.allocate_space(Vec2::new(width, ROW_H));
            // The id of the commit, not of the row: an open menu stays on its commit after a load
            let id = list.scope_id().with(("row", kind.key()));
            let area_response = list.interact(rect, id, Sense::click_and_drag());
            let response = area_response.on_hover_cursor(egui::CursorIcon::PointingHand);
            // A commit dropped on a branch goes on it
            match &kind {
                RowKind::Commit(commit) => {
                    let mut commits = acted_on(commit.oid, marked);
                    commits.reverse();
                    drag::start(&response, snap, DragKind::Commits(commits));
                }
                RowKind::Uncommitted(_) => {}
            }
            if !list.is_rect_visible(rect) {
                continue;
            }
            let painter = list.painter_at(rect);
            let is_marked = kind.is_selected(selected.as_ref()) || kind.is_marked(marked);
            let fill = match (is_marked, response.hovered()) {
                (true, _) => scene.selected_fill,
                (false, true) => scene.hover_fill,
                (false, false) => Color32::TRANSPARENT,
            };
            painter.rect_filled(rect, CornerRadius::ZERO, fill);
            if response.clicked() {
                let modifiers = list.input(|input| return input.modifiers);
                click(snap, kind, modifiers, (selected, marked));
            }
            match (&kind, response.interact_pointer_pos()) {
                (RowKind::Commit(commit), Some(clicked_at)) if response.double_clicked() => {
                    let (branches, _) = split_refs(&commit.refs);
                    // Under the pointer, all the labels have the width of the widest one
                    let label_w = widest_w(&painter, &branches, &scene.linked_branches);
                    *switch = branch_at(&branches, label_w, clicked_at.x - rect.left())
                        .or_else(|| return switch.take());
                }
                (RowKind::Commit(_) | RowKind::Uncommitted(_), _) => {}
            }

            *action = row_menu(&response, snap, kind, (selected, marked))
                .or_else(|| return action.take());
            let mask = masks.get(row).copied().unwrap_or(0);
            let view = RowView {
                is_hovered: response.hovered(),
                lanes: lane_masks.get(row).map_or_default(Vec::as_slice),
                mask,
                painter,
                rect,
                row,
            };
            match kind {
                RowKind::Commit(commit) => scene.draw_commit_row(&view, graph, commit),
                RowKind::Uncommitted(changes) => scene.draw_uncommitted_row(&view, graph, changes),
            }
        }
    });
}

/// The commits of an action on a row: the marked ones when it is one of them.
fn acted_on(oid: Oid, marked: &[Oid]) -> Vec<Oid> {
    if marked.contains(&oid) {
        return marked.to_vec();
    }
    return vec![oid];
}

/// The full name of the branch whose label is at this distance from the left of the row: the first
/// label. `width` is the width of this label.
fn branch_at(branches: &[&RefLabel], width: f32, x: f32) -> Option<String> {
    let first = branches.first().or_none()?;
    if !(0.0..=width).contains(&x) {
        return None;
    }
    match first.kind {
        RefKind::LocalBranch => return Some(format!("refs/heads/{}", first.name)),
        RefKind::RemoteBranch => return Some(format!("refs/remotes/{}", first.name)),
        RefKind::Tag => return None,
    }
}

/// The outline of a node.
fn circle(center: Pos2) -> Vec<Pos2> {
    const SIDES: u8 = 24;
    return (0..=SIDES)
        .map(|side| {
            let angle = TAU * f32::from(side) / f32::from(SIDES);
            return Pos2::new(
                center.x + NODE_R * angle.cos(),
                center.y + NODE_R * angle.sin(),
            );
        })
        .collect();
}

/// Selects the row of a click. With Ctrl or Shift, a commit joins the selected one.
fn click(
    snap: &RepoSnapshot,
    kind: RowKind<'_>,
    modifiers: egui::Modifiers,
    (selected, marked): (&mut Option<ChangeSet>, &mut Vec<Oid>),
) {
    match kind {
        RowKind::Commit(commit) if modifiers.command || modifiers.shift => {
            let before = selected.as_ref().and_then(selected_commit);
            let (marks, shown) =
                commit_menu::mark(snap, (marked.as_slice(), before), commit.oid, modifiers);
            *selected = Some(ChangeSet::Commit(shown));
            *marked = marks;
        }
        RowKind::Commit(_) | RowKind::Uncommitted(_) => {
            *selected = Some(kind.change_set());
            marked.clear();
        }
    }
}

/// The text of the counter label: the number of labels after the first one.
fn count_text(refs: &[&RefLabel]) -> Option<String> {
    match refs {
        [] | [_] => return None,
        [_, others @ ..] => return Some(format!("+{}", others.len())),
    }
}

fn dashes(path: &[Pos2], stroke: Stroke) -> Vec<egui::Shape> {
    return egui::Shape::dashed_line(path, stroke, DASH, DASH_GAP);
}

/// The start of a text, on one line.
fn first_words(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().take(DESCRIPTION_WORDS).collect();
    return words.join(" ");
}

/// The width of a group: the first label, and the counter label if there are more.
fn group_w(painter: &egui::Painter, refs: &[&RefLabel], linked_branches: &HashSet<&str>) -> f32 {
    let counter = count_text(refs).map_or(0.0, |count| return CHIP_GAP + text_w(painter, &count));
    let first = refs.first().map_or(0.0, |label| {
        return ref_w(painter, label, linked_branches);
    });
    return first + counter;
}

/// The highest width of a label of this kind.
const fn label_w(kind: RefKind) -> f32 {
    match kind {
        RefKind::LocalBranch | RefKind::RemoteBranch => return BRANCH_LABEL_W,
        RefKind::Tag => return TAG_LABEL_W,
    }
}

/// The color at a position: the palette starts again after its last color.
fn palette(colors: &[Color32], position: usize) -> Color32 {
    return position
        .checked_rem(colors.len())
        .and_then(|index| return colors.get(index))
        .copied()
        .unwrap_or(Color32::GRAY);
}

/// A number of rows or of columns, for a calculation in pixels. The maximum is 65 535: a history
/// has 20 000 rows at most.
fn px(count: usize) -> f32 {
    return f32::from(u16::try_from(count).unwrap_or(u16::MAX));
}

/// The background and text colors of a ref label. `color` is the one of its commit. The local branches stand
/// out: the remote branches and the tags are gray.
fn ref_colors(visuals: &egui::Visuals, kind: RefKind, color: Color32) -> (Color32, Color32) {
    match kind {
        RefKind::LocalBranch => return (theme::tint(visuals, color), theme::ink(visuals, color)),
        RefKind::RemoteBranch | RefKind::Tag => {
            return (
                visuals.widgets.inactive.weak_bg_fill,
                visuals.weak_text_color(),
            );
        }
    }
}

/// The text of a label: its icon, then the name. A local branch has an icon only when a linked worktree
/// has it: `linked_branches` gives the names of these branches.
fn ref_text(label: &RefLabel, linked_branches: &HashSet<&str>) -> String {
    let icon = match label.kind {
        RefKind::LocalBranch if linked_branches.contains(label.name.as_str()) => {
            icons::LINKED_WORKTREE
        }
        RefKind::LocalBranch => return label.name.clone(),
        RefKind::RemoteBranch => icons::REMOTE_BRANCH,
        RefKind::Tag => icons::TAG,
    };
    return format!("{icon} {}", label.name);
}

/// The width of a label: the one of its text, up to a limit.
fn ref_w(painter: &egui::Painter, label: &RefLabel, linked_branches: &HashSet<&str>) -> f32 {
    return text_w(painter, &ref_text(label, linked_branches)).min(label_w(label.kind));
}

/// What a row shows: the uncommitted changes are before the commits.
fn row_kind<'view>(
    snap: &'view RepoSnapshot,
    uncommitted: &'view [UncommittedRow<'view>],
    row: usize,
) -> Option<RowKind<'view>> {
    match row.checked_sub(uncommitted.len()) {
        None => return uncommitted.get(row).map(RowKind::Uncommitted),
        Some(position) => return snap.commits.get(position).map(RowKind::Commit),
    }
}

/// The menu of a commit. It acts on the selection: a different commit becomes the selection.
fn row_menu(
    response: &egui::Response,
    snap: &RepoSnapshot,
    kind: RowKind<'_>,
    (selected, marked): (&mut Option<ChangeSet>, &mut Vec<Oid>),
) -> Option<CommitAction> {
    let commit = match kind {
        RowKind::Commit(commit) => commit,
        RowKind::Uncommitted(_) => return None,
    };
    if response.secondary_clicked() && !marked.contains(&commit.oid) {
        *selected = Some(kind.change_set());
        marked.clear();
    }
    let mut action = None;
    response.context_menu(|menu| {
        action = commit_menu::show(menu, snap, &acted_on(commit.oid, marked));
    });
    return action;
}

fn s_curve(painter: &egui::Painter, segment: &Segment) {
    let (start, end) = (segment.start, segment.end);
    let stroke = Stroke::new(1.6, segment.color);
    if (start.x - end.x).abs() < 0.5 {
        if segment.is_dashed {
            painter.extend(dashes(&[start, end], stroke));
            return;
        }
        painter.line_segment([start, end], stroke);
        return;
    }
    let middle = start.y.midpoint(end.y);
    let curve = CubicBezierShape::from_points_stroke(
        [
            start,
            Pos2::new(start.x, middle),
            Pos2::new(end.x, middle),
            end,
        ],
        false,
        Color32::TRANSPARENT,
        stroke,
    );
    if segment.is_dashed {
        painter.extend(dashes(&curve.flatten(None), stroke));
        return;
    }
    painter.add(curve);
}

/// The branches of a commit (local first, then remote), and its tags.
fn split_refs(refs: &[RefLabel]) -> (Vec<&RefLabel>, Vec<&RefLabel>) {
    let mut branches: Vec<&RefLabel> = refs
        .iter()
        .filter(|label| return !matches!(label.kind, RefKind::Tag))
        .collect();
    branches.sort_by_key(|label| return !matches!(label.kind, RefKind::LocalBranch));
    let tags = refs
        .iter()
        .filter(|label| matches!(label.kind, RefKind::Tag))
        .collect();
    return (branches, tags);
}

/// The width of a label that shows all of `text`: the counter label.
fn text_w(painter: &egui::Painter, text: &str) -> f32 {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::proportional(CHIP_FONT),
        Color32::WHITE,
    );
    return galley.size().x + 2.0 * CHIP_PAD;
}

/// The label of a row of uncommitted changes: the name of its worktree, with the icon of a linked one.
fn uncommitted_name(row: &UncommittedRow<'_>) -> String {
    if row.is_linked {
        return format!("{} {}", icons::LINKED_WORKTREE, row.name);
    }
    return row.name.to_owned();
}

fn uncommitted_text(count: usize) -> String {
    return format!("Uncommitted changes ({count})");
}

/// The width of the widest label: the popup gives it to all the labels of a row.
fn widest_w(painter: &egui::Painter, refs: &[&RefLabel], linked_branches: &HashSet<&str>) -> f32 {
    return refs
        .iter()
        .map(|label| return ref_w(painter, label, linked_branches))
        .fold(0.0, f32::max);
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::ClippedShape;
    use gitkree_core::rewrite::{
        self,
        Edit,
    };

    use super::*;
    use crate::commit_menu::tests::{
        commit,
        oid,
        snapshot,
    };

    #[test]
    fn an_open_menu_stays_on_its_commit_after_a_load() {
        let before = laid_out(snapshot());
        let mut later = snapshot();
        later.commits.insert(0, commit(7, &[4]));
        later.items[1].tip = oid(7);
        let after = laid_out(later);
        let ctx = theme::tests::context();
        let frame = |snap: &RepoSnapshot, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..egui::RawInput::default()
            };
            let mut action = None;
            let mut output = ctx.run_ui(input, |ui| {
                show(
                    ui,
                    snap,
                    ViewState {
                        action: &mut action,
                        heads: &[],
                        lane_masks: &[],
                        marked: &mut Vec::new(),
                        masks: &[],
                        reveal: &mut None,
                        scroll_to: &mut None,
                        selected: &mut None,
                        switch: &mut None,
                        uncommitted: &[],
                    },
                );
            });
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
        let click = |pos: Pos2, button: egui::PointerButton| {
            return [true, false].map(|pressed| {
                return egui::Event::PointerButton {
                    button,
                    modifiers: egui::Modifiers::NONE,
                    pos,
                    pressed,
                };
            });
        };
        frame(&before, Vec::new());
        let row = place(&frame(&before, Vec::new()).1, "message 3").unwrap();
        frame(&before, vec![egui::Event::PointerMoved(row)]);
        for event in click(row, egui::PointerButton::Secondary) {
            frame(&before, vec![event]);
        }
        frame(&before, Vec::new());
        frame(&after, Vec::new());
        let up = place(&frame(&after, Vec::new()).1, "Move up").unwrap();
        frame(&after, vec![egui::Event::PointerMoved(up)]);
        let [press, release] = click(up, egui::PointerButton::Primary);
        frame(&after, vec![press]);
        let (action, _) = frame(&after, vec![release]);
        let expected = rewrite::Order {
            branch: "shop-cart".to_owned(),
            edit: Edit::MoveUp(oid(3)),
            tip: oid(7),
        };
        assert_eq!(action, Some(CommitAction::Run(expected)));
    }

    #[test]
    fn branch_at_gives_the_full_name_of_the_first_label() {
        let (local, remote) = (
            label("main", RefKind::LocalBranch),
            label("origin/main", RefKind::RemoteBranch),
        );
        assert_eq!(
            branch_at(&[&local, &remote], 50.0, 10.0).as_deref(),
            Some("refs/heads/main")
        );
        assert_eq!(
            branch_at(&[&remote], 50.0, 10.0).as_deref(),
            Some("refs/remotes/origin/main")
        );
        assert_eq!(branch_at(&[&local], 50.0, 51.0), None, "after the label");
        assert_eq!(branch_at(&[], 0.0, 10.0), None, "no branch");
    }

    #[test]
    fn color_slot_is_the_same_for_the_same_name() {
        assert_eq!(color_slot("feat/x"), color_slot("feat/x"));
        assert!(color_slot("feat/x") < BRANCH_COLORS.len());
        let slots: HashSet<usize> = ["a", "b", "c", "d", "e", "f"]
            .iter()
            .map(|name| return color_slot(name))
            .collect();
        assert!(slots.len() > 1, "the names do not all get the same color");
    }

    #[test]
    fn count_text_counts_the_labels_after_the_first_one() {
        let main = label("main", RefKind::LocalBranch);
        let remote = label("origin/main", RefKind::RemoteBranch);
        let other = label("origin/dev", RefKind::RemoteBranch);
        assert_eq!(count_text(&[]), None);
        assert_eq!(count_text(&[&main]), None);
        assert_eq!(count_text(&[&main, &remote, &other]).as_deref(), Some("+2"));
    }

    #[test]
    fn first_words_puts_the_start_of_a_text_on_one_line() {
        assert_eq!(first_words("- a\n\n  - b\n"), "- a - b");
        assert_eq!(first_words(&"a ".repeat(100)).len(), 79);
    }

    fn label(name: &str, kind: RefKind) -> RefLabel {
        return RefLabel {
            name: name.to_owned(),
            kind,
        };
    }

    /// The snapshot with the rows of its commits.
    fn laid_out(mut snap: RepoSnapshot) -> RepoSnapshot {
        snap.graph.rows = vec![Row::default(); snap.commits.len()];
        snap.index = snap
            .commits
            .iter()
            .enumerate()
            .map(|(row, found)| return (found.oid, row))
            .collect();
        return snap;
    }

    #[test]
    fn palette_starts_again_after_its_last_color() {
        let colors = [Color32::RED, Color32::BLUE];
        assert_eq!(palette(&colors, 1), Color32::BLUE);
        assert_eq!(palette(&colors, 2), Color32::RED);
        assert_eq!(palette(&[], 0), Color32::GRAY);
    }

    #[test]
    fn ref_text_puts_the_icon_before_the_name() {
        let worktrees = HashSet::from(["feature"]);
        let text = |name, kind| return ref_text(&label(name, kind), &worktrees);
        assert_eq!(
            text("main", RefKind::LocalBranch),
            "main",
            "not in a linked worktree"
        );
        assert_eq!(
            text("feature", RefKind::LocalBranch),
            format!("{} feature", icons::LINKED_WORKTREE)
        );
        assert_eq!(
            text("origin/main", RefKind::RemoteBranch),
            format!("{} origin/main", icons::REMOTE_BRANCH)
        );
        assert_eq!(text("v1.0", RefKind::Tag), format!("{} v1.0", icons::TAG));
    }

    #[test]
    fn split_refs_puts_local_branches_first_and_tags_apart() {
        let refs = vec![
            label("origin/main", RefKind::RemoteBranch),
            label("v1.0", RefKind::Tag),
            label("main", RefKind::LocalBranch),
        ];
        let (branches, tags) = split_refs(&refs);
        let names: Vec<&str> = branches
            .iter()
            .map(|branch| return branch.name.as_str())
            .collect();
        assert_eq!(names, ["main", "origin/main"]);
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].name, "v1.0");
    }

    #[test]
    fn widest_w_covers_the_first_label_of_the_popup() {
        let ctx = theme::tests::context();
        let mut widths = [0.0; 3];
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let (short, long) = (
                label("dev", RefKind::LocalBranch),
                label("origin/feat/search", RefKind::RemoteBranch),
            );
            let linked = HashSet::new();
            widths = [vec![&short], vec![&long], vec![&short, &long]]
                .map(|refs| return widest_w(ui.painter(), &refs, &linked));
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        let [short, long, group] = widths;
        assert!(short < long, "{short} {long}");
        assert!((group - long).abs() < 0.01, "{group} {long}");
    }
}
