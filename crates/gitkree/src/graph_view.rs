//! Main view: virtualized history with a hand-drawn graph. The lanes have the colors of the
//! branches: the commits of the main branch are gray.

use eframe::egui::{
    self,
    Align2,
    Color32,
    CornerRadius,
    FontId,
    Pos2,
    Rangef,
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
use gitkree_core::colors::COLOR_COUNT;
use gitkree_core::git::{
    CommitRow,
    RefKind,
    RefLabel,
    RepoSnapshot,
};
use gitkree_core::graph::{
    Row,
    edge_mask,
};
use gitkree_core::names::{
    BranchName,
    RefName,
};

use gitkree_exit::OrNone as _;

use crate::commit_menu::{
    self,
    CommitAction,
};
use crate::dialog::Topic;
use crate::drag::{
    self,
    DragKind,
};
use crate::{
    drop_zones,
    theme,
    time_marks,
};

/// The bit of a mask for the commits of a branch that a worktree has. The bits of the colors are before it.
pub(crate) const ACTIVE: u64 = 1 << 63;

/// The colors of the branches in the dark mode (sidebar, lanes, labels). They are soft: the graph stays calm.
const BRANCH_COLORS_DARK: [Color32; COLOR_COUNT] = [
    Color32::from_rgb(0xcd, 0xb0, 0x5f),
    Color32::from_rgb(0x5c, 0xb0, 0x93),
    Color32::from_rgb(0xcf, 0x72, 0x84),
    Color32::from_rgb(0x5a, 0x9c, 0xbd),
    Color32::from_rgb(0xa9, 0x8b, 0xd6),
    Color32::from_rgb(0xd1, 0x8c, 0x5c),
    Color32::from_rgb(0x93, 0xad, 0x58),
    Color32::from_rgb(0x80, 0x93, 0xd6),
    Color32::from_rgb(0xcc, 0x86, 0xb2),
    Color32::from_rgb(0x6b, 0xb7, 0xbf),
    Color32::from_rgb(0xab, 0x8a, 0x6a),
    Color32::from_rgb(0xb9, 0x6f, 0xb4),
];
/// The same colors, darker: they are readable on a light page.
const BRANCH_COLORS_LIGHT: [Color32; COLOR_COUNT] = [
    Color32::from_rgb(0x6e, 0x5a, 0x25),
    Color32::from_rgb(0x2a, 0x67, 0x51),
    Color32::from_rgb(0x94, 0x42, 0x51),
    Color32::from_rgb(0x2b, 0x62, 0x7d),
    Color32::from_rgb(0x69, 0x50, 0x90),
    Color32::from_rgb(0x85, 0x50, 0x2a),
    Color32::from_rgb(0x51, 0x63, 0x26),
    Color32::from_rgb(0x4a, 0x5a, 0x93),
    Color32::from_rgb(0x83, 0x4a, 0x6e),
    Color32::from_rgb(0x2e, 0x64, 0x6a),
    Color32::from_rgb(0x73, 0x57, 0x3c),
    Color32::from_rgb(0x88, 0x42, 0x83),
];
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
/// The width of the line of a branch that a worktree has, and of the other ones.
const LINE_ACTIVE_W: f32 = 3.0;
const LINE_W: f32 = 1.5;
/// The size of the text of a time mark.
const MARK_FONT: f32 = 11.0;
/// The time between two updates of the time marks.
const MARK_UPDATE: Duration = Duration::from_secs(60);
/// The width of the column of the time marks.
const MARK_W: f32 = 90.0;
/// The most lanes that the graph column shows.
const MAX_LANES: usize = 40;
/// The least width of the messages. In a narrower view, the graph scrolls to the right.
const MESSAGE_MIN_W: f32 = 120.0;
const NODE_ACTIVE_R: f32 = 5.0;
const NODE_R: f32 = 4.0;
/// The padding around the labels of a column.
const POPUP_PAD: f32 = 6.0;
const ROW_H: f32 = 30.0;
/// The width of each tag label. A longer name ends with "…".
const TAG_LABEL_W: f32 = 100.0;
/// The titles of the columns.
const TITLE_AGE: &str = "age";
const TITLE_BRANCH: &str = "branch";
const TITLE_GRAPH: &str = "graph";
/// The height of the row of the titles, with its line: the line of the first row of the details is at the same height.
const TITLE_H: f32 = theme::HEADER_H;
const TITLE_MESSAGE: &str = "message";
const TITLE_TAG: &str = "tag";

/// The row of a worktree with changes that are not committed.
pub(crate) struct UncommittedRow<'view> {
    pub color: Color32,
    /// The number of the files.
    pub count: usize,
    pub folder: &'view Path,
    /// The row where the line to the last commit ends.
    pub line_end: usize,
    /// The name of the worktree, as in the sidebar.
    pub name: &'view str,
}

pub(crate) struct ViewState<'view> {
    /// What the user chooses in the menu of the commits.
    pub action: &'view mut Option<CommitAction>,
    /// The dialog that the drop of a commit on a button opens.
    pub dropped: &'view mut Option<Topic>,
    /// For each row, the masks of the lanes at its top.
    pub lane_masks: &'view [Vec<u64>],
    /// The commits that the user selected together, the last one first. Empty for one commit.
    pub marked: &'view mut Vec<Oid>,
    /// For each row, bit k is set when the commit has the color k of the branches. The commits of the
    /// main branch have none: they are gray. The bit [`ACTIVE`] is apart.
    pub masks: &'view [u64],
    /// The row to bring into the view with the least scroll: the keyboard moves the selection.
    pub reveal: &'view mut Option<usize>,
    pub scroll_to: &'view mut Option<usize>,
    pub selected: &'view mut Option<ChangeSet>,
    /// The full name of the branch that the user double-clicks.
    pub switch: &'view mut Option<RefName>,
    /// The first rows of the graph.
    pub uncommitted: &'view [UncommittedRow<'view>],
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
                Some(
                    ChangeSet::Commits(_)
                    | ChangeSet::Staged(_)
                    | ChangeSet::Unstaged(_)
                    | ChangeSet::Worktree(_),
                ),
            )
            | (
                Self::Uncommitted(_),
                Some(
                    ChangeSet::Commit(_)
                    | ChangeSet::Commits(_)
                    | ChangeSet::Staged(_)
                    | ChangeSet::Unstaged(_),
                ),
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

/// A label: a text, with a frame for a branch that a worktree has, and a line below a tag.
struct Chip {
    color: Color32,
    is_framed: bool,
    is_underlined: bool,
    left: f32,
    /// The height of the middle of the label.
    middle: f32,
    width: f32,
}

impl Chip {
    /// Draws the label. A text that is too long ends with "…".
    fn draw(&self, painter: &egui::Painter, text: &str) {
        let mut format = TextFormat::simple(FontId::proportional(CHIP_FONT), self.color);
        if self.is_underlined {
            format.underline = Stroke::new(1.0, self.color);
        }
        let mut job = LayoutJob::single_section(text.to_owned(), format);
        job.break_on_newline = false;
        job.wrap = TextWrapping::truncate_at_width(self.width - 2.0 * CHIP_PAD);
        let galley = painter.layout_job(job);
        let rect = Rect::from_min_size(
            Pos2::new(self.left, self.middle - CHIP_H / 2.0),
            Vec2::new(self.width, CHIP_H),
        );
        if self.is_framed {
            painter.rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0, self.color),
                StrokeKind::Inside,
            );
        }
        painter.galley(
            Pos2::new(self.left + CHIP_PAD, self.middle - galley.size().y / 2.0),
            galley,
            self.color,
        );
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
    /// The branches of the worktrees: their labels get a frame.
    active_branches: HashSet<&'view str>,
    /// The width of the branch column.
    branches_w: f32,
    font: FontId,
    /// The width of the graph column.
    graph_w: f32,
    hover_fill: Color32,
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
    /// The width of the widest group of tags, with the space before it.
    tags_w: f32,
    text_color: Color32,
    uncommitted: &'view [UncommittedRow<'view>],
    /// The lane of the line that starts at each uncommitted row.
    uncommitted_lanes: Vec<Option<usize>>,
    visuals: egui::Visuals,
    weak_color: Color32,
}

impl<'view> Scene<'view> {
    fn chip(&self, painter: &egui::Painter, label: &RefLabel, color: Color32) -> Chip {
        let visuals = &painter.ctx().global_style().visuals;
        return Chip {
            color: ref_color(visuals, label.kind, color),
            is_framed: label.kind == RefKind::LocalBranch
                && self.active_branches.contains(label.name.short()),
            is_underlined: label.kind == RefKind::Tag,
            left: 0.0,
            middle: 0.0,
            width: ref_w(painter, label),
        };
    }

    /// Draws the node of a commit.
    fn draw_commit_node(&self, view: &RowView<'_>, graph: &Row, commit: &CommitRow) {
        let (painter, node) = (self.graph_painter(view), self.node(view, graph));
        let color = self.mask_color(view.mask);
        let (fill, stroke) = match commit.parents.as_slice() {
            [] | [_] => (color, Stroke::NONE),
            // A merge is a hollow circle
            [..] => (self.panel_fill, Stroke::new(1.8, color)),
        };
        painter.circle(node, node_r(view.mask), fill, stroke);
    }

    fn draw_commit_row(&self, view: &RowView<'_>, graph: &Row, commit: &CommitRow) {
        let SplitRefs { branches, tags } = split_refs(&commit.refs, &self.active_branches);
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
        let mut chip = Chip {
            left: x,
            middle,
            ..self.chip(painter, first, self.mask_color(view.mask))
        };
        chip.draw(painter, first.name.short());
        match count_text(refs) {
            None => {}
            Some(count) => {
                chip.is_framed = false;
                chip.is_underlined = false;
                chip.left += chip.width;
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
        let outgoing = graph.outgoing.iter().enumerate().map(|(rank, &lane)| {
            let mask = edge_mask(view.mask, rank, ACTIVE);
            return self.node_segment(view, mask, node, bottom(lane));
        });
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
        let width = widest_w(&self.popup, refs);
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
            let chip = Chip {
                left: x,
                middle: middle + px(position) * (CHIP_H + CHIP_GAP),
                ..self.chip(&self.popup, label, color)
            };
            chip.draw(&self.popup, label.name.short());
        }
    }

    /// Draws the summary and the start of the description, then the tags on the right.
    fn draw_texts(&self, view: &RowView<'_>, commit: &CommitRow, tags: &[&RefLabel]) {
        let end = view.rect.right() - MARK_W;
        let left = view.rect.left() + self.branches_w + self.graph_w;
        let columns = view
            .painter
            .with_clip_rect(Rect::from_x_y_ranges(left..=end, view.rect.y_range()));
        // The column under the pointer can be wider than the first tag
        let tags_x = match (tags, view.is_hovered) {
            ([_, _, ..], true) => end - widest_w(&columns, tags),
            ([..], _) => end - group_w(&columns, tags),
        };
        self.draw_labels(view, &columns, tags_x, tags);
        let right = end - group_w(&columns, tags) - COL_GAP;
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
        let galley = columns.layout_job(job);
        let top = view.rect.center().y - galley.size().y / 2.0;
        columns.galley(Pos2::new(left, top), galley, text_color);
    }

    /// Draws the titles of the columns in `view`. `row` is the place of a row: a horizontal scroll moves it.
    fn draw_titles(&self, painter: &egui::Painter, view: Rect, row: Rangef) {
        let texts = painter.with_clip_rect(view.intersect(painter.clip_rect()));
        let graph = row.min + self.branches_w;
        let end = row.max - MARK_W;
        let mut titles = vec![
            (row.min + CHIP_PAD, Align2::LEFT_CENTER, TITLE_BRANCH),
            (graph, Align2::LEFT_CENTER, TITLE_GRAPH),
            (graph + self.graph_w, Align2::LEFT_CENTER, TITLE_MESSAGE),
            (row.max - CHIP_PAD, Align2::RIGHT_CENTER, TITLE_AGE),
        ];
        if self.tags_w > COL_GAP {
            titles.push((end - CHIP_PAD, Align2::RIGHT_CENTER, TITLE_TAG));
        }
        for (x, align, title) in titles {
            texts.text(
                Pos2::new(x, view.center().y),
                align,
                title,
                FontId::proportional(CHIP_FONT),
                self.weak_color,
            );
        }
    }

    /// Draws the row of a worktree with changes that are not committed: a hollow node and the
    /// number of the files. The dashed line goes to its branch.
    fn draw_uncommitted_row(
        &self,
        view: &RowView<'_>,
        graph: &Row,
        uncommitted: &UncommittedRow<'_>,
    ) {
        self.draw_lanes(view, graph);
        let node = self.node(view, graph);
        let painter = self.graph_painter(view);
        painter.circle_filled(node, NODE_ACTIVE_R, self.panel_fill);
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

    /// Draws the titles of the columns, or the buttons of a dragged commit in their place. It gives the dialog that a
    /// drop on a button opens.
    fn header(
        &self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        view: Rect,
        row: Rangef,
    ) -> Option<Topic> {
        let line = view.bottom() - 0.5;
        ui.painter().hline(view.x_range(), line, self.mark_stroke);
        let place = Rect::from_min_size(view.min, Vec2::new(view.width(), theme::ROW_H));
        match drop_zones::commit_zones(ui.ctx(), snap) {
            None => {
                self.draw_titles(ui.painter(), place, row);
                return None;
            }
            Some(zones) => return drop_zones::show_line(ui, place, zones),
        }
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
                    width: LINE_W,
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
        let color = mask & !ACTIVE;
        if color == 0 {
            return self.weak_color;
        }
        let slot = usize::try_from(color.trailing_zeros()).unwrap_or(0);
        return branch_color(&self.visuals, slot);
    }

    fn mask_segment(&self, mask: u64, start: Pos2, end: Pos2) -> Segment {
        return Segment {
            color: self.mask_color(mask),
            end,
            is_dashed: false,
            is_gray: mask & !ACTIVE == 0,
            start,
            width: line_w(mask),
        };
    }

    fn new(
        ui: &egui::Ui,
        snap: &'view RepoSnapshot,
        uncommitted: &'view [UncommittedRow<'view>],
    ) -> Self {
        let visuals = ui.visuals();
        let active_branches: HashSet<&str> = snap
            .worktrees
            .iter()
            .filter(|worktree| return worktree.head.is_some())
            .filter_map(|worktree| return worktree.branch.as_ref())
            .map(BranchName::as_str)
            .collect();
        // As wide as the widest group: the graph does not move when the user scrolls
        let (widest, tags_w) = snap
            .commits
            .iter()
            .map(|commit| {
                let SplitRefs { branches, tags } = split_refs(&commit.refs, &active_branches);
                return (
                    group_w(ui.painter(), &branches),
                    group_w(ui.painter(), &tags),
                );
            })
            .fold((0.0_f32, 0.0_f32), |(widest, tags_w), (branches, tags)| {
                return (widest.max(branches), tags_w.max(tags));
            });
        // The title of a column must fit in it
        let lanes_w = px(snap.graph.max_lanes.min(MAX_LANES)) * LANE_W;
        let graph_w = lanes_w.max(text_w(ui.painter(), TITLE_GRAPH) - 2.0 * CHIP_PAD);
        return Self {
            active_branches,
            branches_w: widest.max(text_w(ui.painter(), TITLE_BRANCH)) + COL_GAP,
            font: FontId::proportional(13.0),
            graph_w: graph_w + COL_GAP,
            hover_fill: visuals.widgets.hovered.weak_bg_fill,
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
            tags_w: tags_w + COL_GAP,
            text_color: visuals.text_color(),
            uncommitted,
            uncommitted_lanes: snap
                .graph
                .rows
                .iter()
                .take(uncommitted.len())
                .map(|row| return row.outgoing.first().copied())
                .collect(),
            visuals: visuals.clone(),
            weak_color: visuals.weak_text_color(),
        };
    }

    /// The place of the node of the row.
    fn node(&self, view: &RowView<'_>, graph: &Row) -> Pos2 {
        return Pos2::new(self.lane_x(view, graph.lane), view.rect.center().y);
    }

    /// A line that goes from the node of the row to a parent.
    fn node_segment(&self, view: &RowView<'_>, mask: u64, start: Pos2, end: Pos2) -> Segment {
        match self.uncommitted.get(view.row) {
            None => return self.mask_segment(mask, start, end),
            Some(uncommitted) => {
                return Segment {
                    color: uncommitted.color,
                    end,
                    is_dashed: true,
                    is_gray: false,
                    start,
                    width: LINE_W,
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
    width: f32,
}

/// The labels of a commit.
struct SplitRefs<'refs> {
    branches: Vec<&'refs RefLabel>,
    tags: Vec<&'refs RefLabel>,
}

/// The color k of the branches.
pub(crate) fn branch_color(visuals: &egui::Visuals, slot: usize) -> Color32 {
    if visuals.dark_mode {
        return theme::contrasted(visuals, palette(&BRANCH_COLORS_DARK, slot));
    }
    return theme::contrasted(visuals, palette(&BRANCH_COLORS_LIGHT, slot));
}

/// Scrolls the least to show a `row` of a list of rows of height `row_h`. Call it in `show_rows`,
/// before the row `first`, the first one that it draws.
pub(crate) fn reveal_row(ui: &egui::Ui, first: usize, row: usize, row_h: f32) {
    // The left of the visible part: the horizontal scroll stays
    let top = ui.cursor().top() - px(first) * row_h + px(row) * row_h;
    let rect = Rect::from_min_size(Pos2::new(ui.clip_rect().left(), top), Vec2::new(1.0, row_h));
    ui.scroll_to_rect(rect, None);
}

/// The commit of a selection. The changes of a worktree have none.
pub(crate) const fn selected_commit(change_set: &ChangeSet) -> Option<Oid> {
    match change_set {
        ChangeSet::Commit(oid) => return Some(*oid),
        ChangeSet::Commits(_)
        | ChangeSet::Staged(_)
        | ChangeSet::Unstaged(_)
        | ChangeSet::Worktree(_) => return None,
    }
}

pub(crate) fn show(ui: &mut egui::Ui, snap: &RepoSnapshot, state: ViewState<'_>) {
    if snap.commits.is_empty() {
        ui.centered_and_justified(|center| return center.label("No commits"));
        return;
    }
    let ViewState {
        action,
        dropped,
        lane_masks,
        marked,
        masks,
        reveal,
        scroll_to,
        selected,
        switch,
        uncommitted,
    } = state;
    let scene = Scene::new(ui, snap, uncommitted);
    // The marks move when no event comes
    ui.ctx().request_repaint_after(MARK_UPDATE);

    // No space between rows: the graph lines must connect
    // (and show_rows uses this spacing to calculate the visible rows)
    ui.spacing_mut().item_spacing.y = 0.0;
    // Before the scroll area: the titles stay when the rows move
    let titles_size = Vec2::new(ui.available_width(), TITLE_H);
    let (_, titles_rect) = ui.allocate_space(titles_size);
    let mut area = egui::ScrollArea::both().auto_shrink([false, false]);
    match scroll_to.take() {
        None => {}
        Some(row) => {
            let target = (px(row) * ROW_H - ui.available_height() / 3.0).max(0.0);
            area = area.vertical_scroll_offset(target);
        }
    }

    let shown = area.show_rows(ui, ROW_H, snap.graph.rows.len(), |list, range| {
        match reveal.take() {
            None => {}
            Some(row) => reveal_row(list, range.start, row, ROW_H),
        }
        // As wide as the view: the ages are at its right end
        let least = scene.branches_w + scene.graph_w + MESSAGE_MIN_W + scene.tags_w + MARK_W;
        let width = list.available_width().max(least);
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
                click(snap, kind, modifiers, selected, marked);
            }
            match (&kind, response.interact_pointer_pos()) {
                (RowKind::Commit(commit), Some(clicked_at)) if response.double_clicked() => {
                    let branches = split_refs(&commit.refs, &scene.active_branches).branches;
                    // Under the pointer, all the labels have the width of the widest one
                    let label_w = widest_w(&painter, &branches);
                    *switch = branch_at(&branches, label_w, clicked_at.x - rect.left())
                        .or_else(|| return switch.take());
                }
                (RowKind::Commit(_) | RowKind::Uncommitted(_), _) => {}
            }

            *action =
                row_menu(&response, snap, kind, selected, marked).or_else(|| return action.take());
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
        return width;
    });
    let left = shown.inner_rect.left() - shown.state.unclamped_offset().x;
    let row = Rangef::new(left, left + shown.inner);
    *dropped = scene.header(ui, snap, titles_rect, row);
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
fn branch_at(branches: &[&RefLabel], width: f32, x: f32) -> Option<RefName> {
    let first = branches.first().or_none()?;
    if !(0.0..=width).contains(&x) {
        return None;
    }
    match first.kind {
        RefKind::LocalBranch | RefKind::RemoteBranch => return Some(first.name.clone()),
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
                center.x + NODE_ACTIVE_R * angle.cos(),
                center.y + NODE_ACTIVE_R * angle.sin(),
            );
        })
        .collect();
}

/// Selects the row of a click. With Ctrl or Shift, a commit joins the selected one.
fn click(
    snap: &RepoSnapshot,
    kind: RowKind<'_>,
    modifiers: egui::Modifiers,
    selected: &mut Option<ChangeSet>,
    marked: &mut Vec<Oid>,
) {
    match kind {
        RowKind::Commit(commit) if modifiers.command || modifiers.shift => {
            let before = selected.as_ref().and_then(selected_commit);
            let marks = commit_menu::mark(snap, marked, before, commit.oid, modifiers);
            *selected = Some(ChangeSet::Commit(marks.shown));
            *marked = marks.marked;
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
fn group_w(painter: &egui::Painter, refs: &[&RefLabel]) -> f32 {
    let counter = count_text(refs).map_or(0.0, |count| return text_w(painter, &count));
    let first = refs.first().map_or(0.0, |label| {
        return ref_w(painter, label);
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

/// The width of a line of the graph.
const fn line_w(mask: u64) -> f32 {
    if mask & ACTIVE == 0 {
        return LINE_W;
    }
    return LINE_ACTIVE_W;
}

/// The radius of the node of a commit.
const fn node_r(mask: u64) -> f32 {
    if mask & ACTIVE == 0 {
        return NODE_R;
    }
    return NODE_ACTIVE_R;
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

/// The color of a label. `color` is the one of its commit. The tags have the color of the messages.
fn ref_color(visuals: &egui::Visuals, kind: RefKind, color: Color32) -> Color32 {
    match kind {
        RefKind::LocalBranch | RefKind::RemoteBranch => return color,
        RefKind::Tag => return visuals.text_color(),
    }
}

/// The width of a label: the one of its text, up to a limit.
fn ref_w(painter: &egui::Painter, label: &RefLabel) -> f32 {
    return text_w(painter, label.name.short()).min(label_w(label.kind));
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
    selected: &mut Option<ChangeSet>,
    marked: &mut Vec<Oid>,
) -> Option<CommitAction> {
    let commit = match kind {
        RowKind::Commit(commit) => commit,
        RowKind::Uncommitted(_) => return None,
    };
    if response.secondary_clicked() && !marked.contains(&commit.oid) {
        *selected = Some(kind.change_set());
        marked.clear();
    }
    let commits = acted_on(commit.oid, marked);
    if response.secondary_clicked() && !commit_menu::has_menu(snap, &commits) {
        return None;
    }
    let mut action = None;
    response.context_menu(|menu| {
        action = commit_menu::show(menu, snap, &commits);
    });
    return action;
}

fn s_curve(painter: &egui::Painter, segment: &Segment) {
    let (start, end) = (segment.start, segment.end);
    let stroke = Stroke::new(segment.width, segment.color);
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

/// Puts the branches of the worktrees first: the row shows only one label. Then come the other local branches,
/// and the ones of the remotes.
fn split_refs<'refs>(refs: &'refs [RefLabel], active_branches: &HashSet<&str>) -> SplitRefs<'refs> {
    let mut branches: Vec<&RefLabel> = refs
        .iter()
        .filter(|label| return !matches!(label.kind, RefKind::Tag))
        .collect();
    branches.sort_by_key(|label| {
        let is_local = label.kind == RefKind::LocalBranch;
        let is_active = is_local && active_branches.contains(label.name.short());
        return (!is_active, !is_local);
    });
    let tags = refs
        .iter()
        .filter(|label| matches!(label.kind, RefKind::Tag))
        .collect();
    return SplitRefs { branches, tags };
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

fn uncommitted_text(count: usize) -> String {
    return format!("Uncommitted changes ({count})");
}

/// The width of the widest label: the popup gives it to all the labels of a row.
fn widest_w(painter: &egui::Painter, refs: &[&RefLabel]) -> f32 {
    return refs
        .iter()
        .map(|label| return ref_w(painter, label))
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
        branch_name,
        commit,
        item_key,
        oid,
        ref_name,
        snapshot,
    };
    use crate::theme::tests::ThemeCase;

    #[test]
    fn a_commit_without_an_action_opens_no_menu() {
        let snap = laid_out(snapshot());
        let is_open_after = |message: &str| {
            let ctx = theme::tests::context();
            let row = text_rect(&shapes_in(&ctx, &snap, 600.0), message)
                .unwrap()
                .center();
            let mut marked = Vec::new();
            let mut selected = None;
            let button = |pressed| {
                return egui::Event::PointerButton {
                    button: egui::PointerButton::Secondary,
                    modifiers: egui::Modifiers::NONE,
                    pos: row,
                    pressed,
                };
            };
            for event in [egui::Event::PointerMoved(row), button(true), button(false)] {
                let input = egui::RawInput {
                    events: vec![event],
                    ..egui::RawInput::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    show(
                        ui,
                        &snap,
                        ViewState {
                            action: &mut None,
                            dropped: &mut None,
                            lane_masks: &[],
                            marked: &mut marked,
                            masks: &[],
                            reveal: &mut None,
                            scroll_to: &mut None,
                            selected: &mut selected,
                            switch: &mut None,
                            uncommitted: &[],
                        },
                    );
                });
                // egui stops the test when nothing draws the textures
                output.textures_delta.clear();
            }
            assert!(selected.is_some(), "the click selects the commit");
            return egui::Popup::is_any_open(&ctx);
        };
        assert!(is_open_after("message 3"));
        assert!(!is_open_after("message 6"), "a merge at the end of shop");
    }

    #[test]
    fn a_submenu_stays_on_its_branch_after_a_load() {
        // 2 is in `main` and in `shop-cart`
        let load = |tip: u8| {
            let mut loaded = snapshot();
            loaded.items[2].key = item_key("refs/heads/main");
            loaded.items[2].tip = oid(tip);
            return laid_out(loaded);
        };
        let snap = load(6);
        // `main` has one action less: the row of the submenu goes up
        let after = load(2);
        let ctx = theme::tests::context();
        let frame = |shown: &RepoSnapshot, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..egui::RawInput::default()
            };
            let mut action = None;
            let mut output = ctx.run_ui(input, |ui| {
                show(
                    ui,
                    shown,
                    ViewState {
                        action: &mut action,
                        dropped: &mut None,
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
        let click = |shown: &RepoSnapshot, pos: Pos2, button: egui::PointerButton| {
            frame(shown, vec![egui::Event::PointerMoved(pos)]);
            let [pressed, released] = [true, false].map(|pressed| {
                return frame(
                    shown,
                    vec![egui::Event::PointerButton {
                        button,
                        modifiers: egui::Modifiers::NONE,
                        pos,
                        pressed,
                    }],
                );
            });
            return pressed.0.or(released.0);
        };
        frame(&snap, Vec::new());
        let row = text_rect(&frame(&snap, Vec::new()).1, "message 2").unwrap();
        click(&snap, row.center(), egui::PointerButton::Secondary);
        let menu = frame(&snap, Vec::new()).1;
        assert!(text_rect(&menu, "Revert…").is_some(), "main at once");
        assert_eq!(text_rect(&menu, "Move up…"), None, "in the submenu");
        let title = text_rect(&menu, "shop-cart").unwrap().center();
        frame(&snap, vec![egui::Event::PointerMoved(title)]);
        frame(&snap, Vec::new());
        let submenu = frame(&snap, Vec::new()).1;
        let up = text_rect(&submenu, "Move up…").unwrap().center();
        assert!(up.x > title.x, "on the right");
        frame(&snap, vec![egui::Event::PointerMoved(up)]);
        frame(&after, Vec::new());
        let loaded = frame(&after, Vec::new()).1;
        let moved = text_rect(&loaded, "Move up…").unwrap().center();
        assert!(moved.y < up.y, "the row went up");
        let action = click(&after, moved, egui::PointerButton::Primary);
        let branch = match action {
            Some(CommitAction::Open(Topic::Rewrite(order))) => Some(order.branch),
            None | Some(CommitAction::Open(_) | CommitAction::Run(_)) => None,
        };
        assert_eq!(branch, Some(branch_name("shop-cart")));
        frame(&after, Vec::new());
        assert!(!egui::Popup::is_any_open(&ctx), "the menu closes");
    }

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
                        dropped: &mut None,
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
            return text_rect(shapes, wanted).map(|rect| return rect.center());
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
            branch: branch_name("shop-cart"),
            edit: Edit::MoveUp(oid(3)),
            tip: oid(7),
        };
        assert_eq!(action, Some(CommitAction::Run(expected)));
    }

    #[test]
    fn branch_at_gives_the_full_name_of_the_first_label() {
        let (local, remote) = (
            label("refs/heads/main", RefKind::LocalBranch),
            label("refs/remotes/origin/main", RefKind::RemoteBranch),
        );
        assert_eq!(
            branch_at(&[&local, &remote], 50.0, 10.0),
            Some(ref_name("refs/heads/main"))
        );
        assert_eq!(
            branch_at(&[&remote], 50.0, 10.0),
            Some(ref_name("refs/remotes/origin/main"))
        );
        assert_eq!(branch_at(&[&local], 50.0, 51.0), None, "after the label");
        assert_eq!(branch_at(&[], 0.0, 10.0), None, "no branch");
    }

    #[test]
    fn branch_colors_are_readable_in_each_theme() {
        for ThemeCase {
            choice,
            least,
            visuals,
        } in theme::tests::each_theme()
        {
            for slot in 0..COLOR_COUNT {
                let found =
                    theme::tests::contrast(branch_color(&visuals, slot), visuals.panel_fill);
                assert!(found >= least, "{choice:?} {slot} {found}");
            }
        }
    }

    #[test]
    fn count_text_counts_the_labels_after_the_first_one() {
        let main = label("refs/heads/main", RefKind::LocalBranch);
        let remote = label("refs/remotes/origin/main", RefKind::RemoteBranch);
        let other = label("refs/remotes/origin/dev", RefKind::RemoteBranch);
        assert_eq!(count_text(&[]), None);
        assert_eq!(count_text(&[&main]), None);
        assert_eq!(count_text(&[&main, &remote, &other]).as_deref(), Some("+2"));
    }

    #[test]
    fn drag_of_a_commit_puts_the_buttons_in_place_of_the_titles() {
        let snap = laid_out(snapshot());
        let ctx = theme::tests::context();
        let still = shapes_in(&ctx, &snap, 600.0);
        let drag = |commits: Vec<Oid>| {
            egui::DragAndDrop::set_payload(
                &ctx,
                drag::Dragged {
                    holders: Vec::new(),
                    kind: DragKind::Commits(commits),
                    project: snap.path.clone(),
                },
            );
            return shapes_in(&ctx, &snap, 600.0);
        };
        let oid = snap.commits[0].oid;
        let moved = drag(vec![oid]);
        assert!(text_rect(&moved, TITLE_BRANCH).is_none());
        let place = |label: &str| return text_rect(&moved, label).unwrap();
        let [branch, worktree, tag] = ["new branch", "new worktree", "new tag"].map(place);
        assert!(branch.right() < worktree.left(), "{branch} {worktree}");
        assert!(worktree.right() < tag.left(), "{worktree} {tag}");
        assert!(tag.right() < 400.0, "as wide as the texts");
        let title = text_rect(&still, TITLE_BRANCH).unwrap();
        assert!((branch.center().y - title.center().y).abs() < 1.0);
        assert_eq!(
            text_rect(&moved, "message 6"),
            text_rect(&still, "message 6"),
            "the rows stay at their place"
        );
        let narrow = shapes_in(&ctx, &snap, 240.0);
        let [first, second, last] = ["new branch", "new worktree", "new tag"]
            .map(|label| return text_rect(&narrow, label).unwrap());
        assert!((first.center().y - second.center().y).abs() < 1.0);
        assert!(last.top() > first.bottom(), "no space: on the next line");
        assert!((last.left() - first.left()).abs() < 1.0);
        let several = drag(vec![oid, oid]);
        assert!(text_rect(&several, TITLE_BRANCH).is_some(), "no button");
    }

    #[test]
    fn first_words_puts_the_start_of_a_text_on_one_line() {
        assert_eq!(first_words("- a\n\n  - b\n"), "- a - b");
        assert_eq!(first_words(&"a ".repeat(100)).len(), 79);
    }

    fn label(full: &str, kind: RefKind) -> RefLabel {
        return RefLabel {
            name: ref_name(full),
            kind,
        };
    }

    #[test]
    fn labels_have_a_frame_for_the_branches_of_the_worktrees_only() {
        let mut snap = laid_out(snapshot());
        snap.commits[0].refs = vec![label("refs/heads/shop", RefKind::LocalBranch)];
        snap.commits[1].refs = vec![label("refs/heads/fix/typo", RefKind::LocalBranch)];
        snap.commits[4].refs = vec![label("refs/remotes/origin/shop", RefKind::RemoteBranch)];
        let framed: Vec<f32> = shapes(&snap, 600.0)
            .iter()
            .filter(|clipped| {
                return matches!(&clipped.shape, egui::Shape::Rect(found) if found.stroke.width > 0.0);
            })
            .map(|clipped| return clipped.shape.visual_bounding_rect().center().y)
            .collect();
        let shop = text_rect(&shapes(&snap, 600.0), "shop").unwrap();
        assert_eq!(framed.len(), 1, "{framed:?}");
        assert!((framed[0] - shop.center().y).abs() < 2.0);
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
    fn messages_are_aligned_and_the_age_is_in_a_narrow_view() {
        let mut snap = laid_out(snapshot());
        snap.commits[1].refs = vec![label("refs/tags/v1.0.0", RefKind::Tag)];
        let width = 420.0;
        let shown = shapes(&snap, width);
        let rect = |text: &str| return text_rect(&shown, text).unwrap();
        let (message, tag) = (rect("message 5"), rect("v1.0.0"));
        assert!((message.left() - rect("message 6").left()).abs() < 1.0);
        assert!(tag.left() > message.right(), "the tag is after the message");
        let age = shown
            .iter()
            .find(|clipped| {
                return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text().ends_with(" ago"));
            })
            .unwrap()
            .shape
            .visual_bounding_rect();
        assert!(age.right() <= width, "{age}");
        assert!(tag.right() < age.left() + 1.0, "{tag} {age}");
    }

    #[test]
    fn messages_keep_their_width_before_long_tags() {
        let mut snap = laid_out(snapshot());
        snap.commits[1].refs = [
            "refs/tags/release-2026.12.01",
            "refs/tags/release-2026.12.01-rc.1",
        ]
        .map(|name| return label(name, RefKind::Tag))
        .to_vec();
        let shown = shapes(&snap, 200.0);
        let is_whole = shown.iter().any(|clipped| {
            return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == "message 5" && !text.galley.elided);
        });
        assert!(is_whole, "the tags do not take the place of the message");
    }

    #[test]
    fn palette_starts_again_after_its_last_color() {
        let colors = [Color32::RED, Color32::BLUE];
        assert_eq!(palette(&colors, 1), Color32::BLUE);
        assert_eq!(palette(&colors, 2), Color32::RED);
        assert_eq!(palette(&[], 0), Color32::GRAY);
    }

    /// What the graph draws in a view of this width.
    fn shapes(snap: &RepoSnapshot, width: f32) -> Vec<ClippedShape> {
        return shapes_in(&theme::tests::context(), snap, width);
    }

    fn shapes_in(ctx: &egui::Context, snap: &RepoSnapshot, width: f32) -> Vec<ClippedShape> {
        let mut found = Vec::new();
        for _ in 0..2_u8 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 400.0))),
                ..egui::RawInput::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                show(
                    ui,
                    snap,
                    ViewState {
                        action: &mut None,
                        dropped: &mut None,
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
            found = output.shapes.clone();
        }
        return found;
    }

    #[test]
    fn split_refs_puts_active_then_local_branches_first_and_tags_apart() {
        let refs = vec![
            label("refs/remotes/origin/main", RefKind::RemoteBranch),
            label("refs/tags/v1.0", RefKind::Tag),
            label("refs/heads/dev", RefKind::LocalBranch),
            label("refs/heads/main", RefKind::LocalBranch),
        ];
        let SplitRefs { branches, tags } = split_refs(&refs, &HashSet::from(["main"]));
        let names: Vec<&str> = branches
            .iter()
            .map(|branch| return branch.name.short())
            .collect();
        assert_eq!(names, ["main", "dev", "origin/main"]);
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].name, ref_name("refs/tags/v1.0"));
    }

    fn text_rect(shapes: &[ClippedShape], wanted: &str) -> Option<Rect> {
        return shapes
            .iter()
            .find(|clipped| {
                return matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == wanted);
            })
            .map(|clipped| return clipped.shape.visual_bounding_rect());
    }

    #[test]
    fn titles_are_over_their_columns() {
        let mut snap = laid_out(snapshot());
        let without_tag = shapes(&snap, 600.0);
        assert!(text_rect(&without_tag, TITLE_TAG).is_none(), "no tag");
        snap.commits[1].refs = vec![label("refs/tags/v1.0.0", RefKind::Tag)];
        let shown = shapes(&snap, 600.0);
        let rect = |text: &str| return text_rect(&shown, text).unwrap();
        let (title, message) = (rect(TITLE_MESSAGE), rect("message 6"));
        assert!((title.left() - message.left()).abs() < 2.0);
        assert!(title.bottom() <= message.top(), "{title} {message}");
        assert!((rect(TITLE_TAG).right() - rect("v1.0.0").right()).abs() < 2.0);
        let left_to_right = [
            TITLE_BRANCH,
            TITLE_GRAPH,
            TITLE_MESSAGE,
            TITLE_TAG,
            TITLE_AGE,
        ];
        assert!(
            left_to_right.is_sorted_by(|one, next| return rect(one).right() < rect(next).left()),
            "no title covers another one"
        );
    }

    #[test]
    fn widest_w_covers_the_first_label_of_the_popup() {
        let ctx = theme::tests::context();
        let mut widths = [0.0; 3];
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let (short, long) = (
                label("refs/heads/dev", RefKind::LocalBranch),
                label("refs/remotes/origin/feat/search", RefKind::RemoteBranch),
            );
            widths = [vec![&short], vec![&long], vec![&short, &long]]
                .map(|refs| return widest_w(ui.painter(), &refs));
        });
        // egui stops the test when nothing draws the textures
        output.textures_delta.clear();
        let [short, long, group] = widths;
        assert!(short < long, "{short} {long}");
        assert!((group - long).abs() < 0.01, "{group} {long}");
    }
}
