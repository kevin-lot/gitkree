//! Main view: virtualized history with a hand-drawn graph. The lanes have the colors of the
//! branches: the commits of the main branch are gray.

use eframe::egui;
use eframe::egui::Align2;
use eframe::egui::Color32;
use eframe::egui::CornerRadius;
use eframe::egui::FontId;
use eframe::egui::Pos2;
use eframe::egui::Rangef;
use eframe::egui::Rect;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Vec2;
use eframe::egui::epaint::CubicBezierShape;
use eframe::egui::text::LayoutJob;
use eframe::egui::text::TextFormat;
use eframe::egui::text::TextWrapping;
use gitkree_core::positions::ColorIndex;
use gitkree_core::positions::CommitIndex;
use gitkree_core::positions::LaneIndex;
use gitkree_core::positions::RowIndex;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::Duration;

use git2::Oid;
use jiff::Timestamp;

use gitkree_core::changes::ChangeSet;
use gitkree_core::colors::COLOR_COUNT;
use gitkree_core::git;
use gitkree_core::git::CommitRow;
use gitkree_core::git::ItemKind;
use gitkree_core::git::RefKind;
use gitkree_core::git::RefLabel;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::git::WorktreeInfo;
use gitkree_core::graph;
use gitkree_core::graph::Row;
use gitkree_core::graph::edge_mask;
use gitkree_core::names::BranchName;
use gitkree_core::resolve::Progress;

use gitkree_exit::OrNone as _;

use crate::action::ProjectAction;
use crate::button;
use crate::commit_menu;
use crate::commit_menu::MenuBlocks;
use crate::drag;
use crate::drag::DragKind;
use crate::drop_zones;
use crate::icons;
use crate::search;
use crate::search::Marker;
use crate::search::Query;
use crate::search::Search;
use crate::theme;
use crate::time_marks;
use crate::zone::Zone;
use gitkree_core::paths::WorktreePath;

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
/// Near hues for the dark mode with more contrast, but strong: each color is easy to tell from the others.
const BRANCH_COLORS_DARK_CONTRAST: [Color32; COLOR_COUNT] = [
    Color32::from_rgb(0xed, 0xd2, 0x07),
    Color32::from_rgb(0x0d, 0xc9, 0x90),
    Color32::from_rgb(0xfe, 0x94, 0x98),
    Color32::from_rgb(0x06, 0xbd, 0xe8),
    Color32::from_rgb(0xd2, 0x83, 0xfe),
    Color32::from_rgb(0xf1, 0x91, 0x00),
    Color32::from_rgb(0xa2, 0xb8, 0x01),
    Color32::from_rgb(0x72, 0x9a, 0xfc),
    Color32::from_rgb(0xff, 0x6f, 0xc2),
    Color32::from_rgb(0x0d, 0xee, 0xed),
    Color32::from_rgb(0x6a, 0xf3, 0x7b),
    Color32::from_rgb(0xff, 0xb3, 0xfa),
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
/// The strong colors of the light mode with more contrast.
const BRANCH_COLORS_LIGHT_CONTRAST: [Color32; COLOR_COUNT] = [
    Color32::from_rgb(0x59, 0x3e, 0x03),
    Color32::from_rgb(0x01, 0x59, 0x37),
    Color32::from_rgb(0x7f, 0x02, 0x3c),
    Color32::from_rgb(0x03, 0x4f, 0x79),
    Color32::from_rgb(0x4d, 0x13, 0xa2),
    Color32::from_rgb(0x83, 0x3b, 0x01),
    Color32::from_rgb(0x46, 0x51, 0x02),
    Color32::from_rgb(0x13, 0x2d, 0xac),
    Color32::from_rgb(0x90, 0x02, 0x6f),
    Color32::from_rgb(0x04, 0x4d, 0x53),
    Color32::from_rgb(0x9e, 0x00, 0x08),
    Color32::from_rgb(0x74, 0x00, 0x8c),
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
/// The opacity of the texts of a commit that the search does not find.
const DIMMED: f32 = 0.35;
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
/// The texts that the search does not read.
const NO_MARK: Marker<'static> = Marker {
    color: Color32::TRANSPARENT,
    query: None,
};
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

/// What the graph calculates one time for each load: a frame does not read all the commits.
pub(crate) struct Calculated {
    /// The commits of the last search.
    found: Option<Found>,
    /// The history of the last branch under the pointer in the sidebar.
    history: Option<History>,
    /// The commits that have a branch or a tag.
    labelled: Vec<CommitIndex>,
    /// For each row, the masks of the lanes at its top.
    lane_masks: Vec<Vec<u64>>,
    /// For each row, bit k is set when the commit has the color k of the branches. The commits of the
    /// main branch have none: they are gray. The bit [`ACTIVE`] is apart.
    masks: Vec<u64>,
    menu: MenuBlocks,
    /// See [`time_marks::oldest_times`].
    oldest_times: Vec<i64>,
    /// Whether a remote has these commits.
    pushed: HashMap<Oid, bool>,
}

impl Calculated {
    /// Whether a remote has the commit.
    pub(crate) fn is_pushed(
        &mut self,
        snap: &RepoSnapshot,
        oid: Oid,
    ) -> bool {
        return *self.pushed.entry(oid).or_insert_with(|| {
            return snap
                .items_with(oid)
                .iter()
                .any(|item| return item.kind == ItemKind::RemoteBranch);
        });
    }

    pub(crate) fn new(
        snap: &RepoSnapshot,
        masks: Vec<u64>,
    ) -> Self {
        return Self {
            found: None,
            history: None,
            labelled: snap
                .commits
                .iter()
                .enumerate()
                .filter(|(_, commit)| return !commit.refs.is_empty())
                .map(|(position, _)| return CommitIndex::new(position))
                .collect(),
            lane_masks: graph::lane_masks(&snap.graph.rows, &masks, ACTIVE),
            masks,
            menu: MenuBlocks::default(),
            oldest_times: time_marks::oldest_times(snap.commits.iter().map(|commit| return commit.time)),
            pushed: HashMap::new(),
        };
    }

    /// The commits that have the text. Another frame with the same text does not read them again.
    fn find(
        &mut self,
        snap: &RepoSnapshot,
        query: &Query,
    ) -> Rc<[CommitIndex]> {
        let commits = match self.found.take() {
            Some(known) if known.query == *query => known.commits,
            Some(known) if query.extends(&known.query) => Rc::from(query.find_in(snap, &known.commits)),
            None | Some(_) => Rc::from(query.find(snap)),
        };
        self.found = Some(Found {
            commits: Rc::clone(&commits),
            query: query.clone(),
        });
        return commits;
    }

    /// The commits that `tip` reaches, in their order. Another frame with the same tip does not read them again.
    fn history(
        &mut self,
        snap: &RepoSnapshot,
        tip: Oid,
    ) -> Rc<[CommitIndex]> {
        let commits = match self.history.take() {
            Some(known) if known.tip == tip => known.commits,
            None | Some(_) => {
                let masks = git::reach_masks(&snap.commits, &snap.index, &[Some(tip)]);
                masks
                    .iter()
                    .enumerate()
                    .filter(|(_, mask)| return **mask & 1 != 0)
                    .map(|(position, _)| return CommitIndex::new(position))
                    .collect()
            }
        };
        self.history = Some(History {
            commits: Rc::clone(&commits),
            tip,
        });
        return commits;
    }

    /// The masks of the lanes at the top of a row.
    fn lanes(
        &self,
        row: RowIndex,
    ) -> &[u64] {
        return self.lane_masks.get(row.get()).map_or_default(Vec::as_slice);
    }

    fn mask(
        &self,
        row: RowIndex,
    ) -> u64 {
        return self.masks.get(row.get()).copied().unwrap_or(0);
    }
}

/// The row of a worktree with changes that are not committed.
pub(crate) struct UncommittedRow<'view> {
    pub color: Color32,
    /// The number of the files.
    pub count: usize,
    pub folder: &'view WorktreePath,
    /// The row where the line to the last commit ends.
    pub line_end: RowIndex,
    /// The name of the worktree, as in the sidebar.
    pub name: &'view str,
    pub progress: Option<&'view Progress>,
}

pub(crate) struct ViewState<'view> {
    /// What the user asks for: the menu of the commits, or the drop of a commit on a button.
    pub action: &'view mut Option<ProjectAction>,
    pub calculated: &'view mut Calculated,
    /// The commits that the user selected together, the last one first. Empty for one commit.
    pub marked: &'view mut Vec<Oid>,
    /// The last commit of the branch or of the worktree under the pointer in the sidebar: the texts of its history
    /// stay lit.
    pub pointed: Option<Oid>,
    /// The row to bring into the view with the least scroll: the keyboard moves the selection.
    pub reveal: &'view mut Option<RowIndex>,
    pub scroll_to: &'view mut Option<RowIndex>,
    /// The search that is open.
    pub search: &'view mut Option<Search>,
    pub selected: &'view mut Option<ChangeSet>,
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
            Self::Uncommitted(changes) => return ChangeSet::Worktree(changes.folder.clone()),
        }
    }

    fn is_marked(
        self,
        marked: &[Oid],
    ) -> bool {
        match self {
            Self::Commit(commit) => return marked.contains(&commit.oid),
            Self::Uncommitted(_) => return false,
        }
    }

    fn is_selected(
        self,
        selected: Option<&ChangeSet>,
    ) -> bool {
        match (self, selected) {
            (Self::Commit(commit), Some(ChangeSet::Commit(oid))) => return commit.oid == *oid,
            (Self::Uncommitted(changes), Some(ChangeSet::Worktree(folder))) => {
                return changes.folder == folder;
            }
            // A file of a worktree has a diff, but the selection is the worktree
            (_, None)
            | (
                Self::Commit(_),
                Some(ChangeSet::Commits(_) | ChangeSet::Staged(_) | ChangeSet::Unstaged(_) | ChangeSet::Worktree(_)),
            )
            | (
                Self::Uncommitted(_),
                Some(ChangeSet::Commit(_) | ChangeSet::Commits(_) | ChangeSet::Staged(_) | ChangeSet::Unstaged(_)),
            ) => return false,
        }
    }

    /// What the row shows, also when its position changes.
    fn key(self) -> String {
        match self {
            Self::Commit(commit) => return commit.oid.to_string(),
            Self::Uncommitted(changes) => return changes.folder.to_string(),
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
    fn draw(
        &self,
        painter: &egui::Painter,
        text: &str,
        marker: &Marker<'_>,
    ) {
        let mut format = TextFormat::simple(
            FontId::proportional(CHIP_FONT),
            self.color,
        );
        if self.is_underlined {
            format.underline = Stroke::new(1.0, self.color);
        }
        let mut job = marker.job(text, &format);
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
            Pos2::new(
                self.left + CHIP_PAD,
                self.middle - galley.size().y / 2.0,
            ),
            galley,
            self.color,
        );
    }
}

/// The commits that have the text of a search.
struct Found {
    commits: Rc<[CommitIndex]>,
    query: Query,
}

/// The commits that a last commit reaches, as `git log <branch>`.
struct History {
    commits: Rc<[CommitIndex]>,
    tip: Oid,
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
    row: RowIndex,
    /// The painter of the texts: they are pale out of the search or of the history of the branch under the pointer.
    texts: egui::Painter,
}

impl RowView<'_> {
    /// The mask of a lane at the top of the row.
    fn lane_mask(
        &self,
        lane: LaneIndex,
    ) -> u64 {
        return self.lanes.get(lane.get()).copied().unwrap_or(0);
    }

    /// Writes a text in a column of the row.
    fn text(
        &self,
        x: f32,
        text: &str,
        font: &FontId,
        color: Color32,
    ) {
        self.texts.text(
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
    marker: Marker<'view>,
    /// For each row below a time mark, the text of the mark.
    marks: BTreeMap<RowIndex, String>,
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
    uncommitted_lanes: Vec<Option<LaneIndex>>,
    visuals: egui::Visuals,
    weak_color: Color32,
}

impl<'view> Scene<'view> {
    fn chip(
        &self,
        painter: &egui::Painter,
        label: &RefLabel,
        color: Color32,
    ) -> Chip {
        let visuals = &painter.ctx().global_style().visuals;
        return Chip {
            color: ref_color(visuals, label.kind, color),
            is_framed: label.kind == RefKind::LocalBranch && self.active_branches.contains(label.name.short()),
            is_underlined: label.kind == RefKind::Tag,
            left: 0.0,
            middle: 0.0,
            width: ref_w(painter, label),
        };
    }

    /// Draws the node of a commit.
    fn draw_commit_node(
        &self,
        view: &RowView<'_>,
        graph: &Row,
        commit: &CommitRow,
    ) {
        let (painter, node) = (
            self.graph_painter(view),
            self.node(view, graph),
        );
        let color = self.mask_color(view.mask);
        let (fill, stroke) = match commit.parents.as_slice() {
            [] | [_] => (color, Stroke::NONE),
            // A merge is a hollow circle
            [..] => (self.panel_fill, Stroke::new(1.8, color)),
        };
        painter.circle(node, node_r(view.mask), fill, stroke);
    }

    fn draw_commit_row(
        &self,
        view: &RowView<'_>,
        graph: &Row,
        commit: &CommitRow,
    ) {
        let SplitRefs { branches, tags } = split_refs(&commit.refs, &self.active_branches);
        // Before the graph: the lanes go over the line
        self.draw_mark(view);
        self.draw_labels(
            view,
            &view.texts,
            view.rect.left(),
            &branches,
        );
        self.draw_lanes(view, graph);
        self.draw_commit_node(view, graph, commit);
        self.draw_texts(view, commit, &tags);
    }

    /// Draws the first label and a counter, or all the labels in a column when the mouse is on
    /// the row.
    fn draw_labels(
        &self,
        view: &RowView<'_>,
        painter: &egui::Painter,
        x: f32,
        refs: &[&RefLabel],
    ) {
        let middle = view.rect.center().y;
        if refs.len() > 1 && view.is_hovered {
            self.draw_popup(
                x,
                middle,
                refs,
                self.mask_color(view.mask),
            );
            return;
        }
        let first = match refs.first() {
            None => return,
            Some(first) => first,
        };
        let mut chip = Chip {
            left: x,
            middle,
            ..self.chip(
                painter,
                first,
                self.mask_color(view.mask),
            )
        };
        chip.draw(
            painter,
            first.name.short(),
            &self.marker,
        );
        match count_text(refs) {
            None => {}
            Some(count) => {
                chip.is_framed = false;
                chip.is_underlined = false;
                chip.left += chip.width;
                chip.width = text_w(painter, &count);
                chip.draw(painter, &count, &NO_MARK);
            }
        }
    }

    /// Draws the lanes of a row. The lanes after [`MAX_LANES`] are cut: they must not cover the texts.
    fn draw_lanes(
        &self,
        view: &RowView<'_>,
        graph: &Row,
    ) {
        let painter = self.graph_painter(view);
        let top = |lane: LaneIndex| return Pos2::new(self.lane_x(view, lane), view.rect.top());
        let bottom = |lane: LaneIndex| {
            return Pos2::new(
                self.lane_x(view, lane),
                view.rect.bottom(),
            );
        };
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

    /// Draws the time mark at the top of a row: a line, and its text below it on the right. The line is between two
    /// commits: the first one has no line.
    fn draw_mark(
        &self,
        view: &RowView<'_>,
    ) {
        match self.marks.get(&view.row) {
            None => {}
            Some(text) => {
                // In the row: the next row covers what goes below it
                let line_y = view.rect.top() + 0.5;
                if view.row.get() > self.uncommitted.len() {
                    view.painter.hline(
                        view.rect.x_range(),
                        line_y,
                        self.mark_stroke,
                    );
                }
                view.painter.text(
                    Pos2::new(
                        view.rect.right() - CHIP_PAD,
                        line_y + 2.0,
                    ),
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
    fn draw_popup(
        &self,
        x: f32,
        middle: f32,
        refs: &[&RefLabel],
        color: Color32,
    ) {
        let width = widest_w(&self.popup, refs);
        let height = px(refs.len()) * (CHIP_H + CHIP_GAP) - CHIP_GAP;
        let back = Rect::from_min_size(
            Pos2::new(
                x - POPUP_PAD,
                middle - CHIP_H / 2.0 - POPUP_PAD,
            ),
            Vec2::new(
                width + 2.0 * POPUP_PAD,
                height + 2.0 * POPUP_PAD,
            ),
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
            chip.draw(
                &self.popup,
                label.name.short(),
                &self.marker,
            );
        }
    }

    /// Draws the summary and the start of the description, then the tags on the right.
    fn draw_texts(
        &self,
        view: &RowView<'_>,
        commit: &CommitRow,
        tags: &[&RefLabel],
    ) {
        let end = view.rect.right() - MARK_W;
        let left = view.rect.left() + self.branches_w + self.graph_w;
        let columns = view.texts.with_clip_rect(Rect::from_x_y_ranges(
            left..=end,
            view.rect.y_range(),
        ));
        // The column under the pointer can be wider than the first tag
        let tags_x = match (tags, view.is_hovered) {
            ([_, _, ..], true) => end - widest_w(&columns, tags),
            ([..], _) => end - group_w(&columns, tags),
        };
        self.draw_labels(view, &columns, tags_x, tags);
        let right = end - group_w(&columns, tags) - COL_GAP;
        let (text_color, weak_color) = (self.text_color, self.weak_color);
        let mut job = LayoutJob::default();
        let format = |color: Color32| return TextFormat::simple(self.font.clone(), color);
        self.marker.append(
            &mut job,
            &commit.summary,
            0.0,
            &format(text_color),
        );
        let description = first_words(&commit.description);
        self.marker.append(
            &mut job,
            &description,
            COL_GAP,
            &format(weak_color),
        );
        job.wrap = TextWrapping::truncate_at_width((right - left).max(0.0));
        let galley = columns.layout_job(job);
        let top = view.rect.center().y - galley.size().y / 2.0;
        columns.galley(Pos2::new(left, top), galley, text_color);
    }

    /// Draws the titles of the columns in `view`. `row` is the place of a row: a horizontal scroll moves it.
    fn draw_titles(
        &self,
        painter: &egui::Painter,
        view: Rect,
        row: Rangef,
    ) {
        let texts = painter.with_clip_rect(view.intersect(painter.clip_rect()));
        let graph = row.min + self.branches_w;
        let end = row.max - MARK_W;
        let age = row.max - button::ICON_W - theme::SMALL;
        let mut titles = vec![
            (
                row.min + CHIP_PAD,
                Align2::LEFT_CENTER,
                TITLE_BRANCH,
            ),
            (graph, Align2::LEFT_CENTER, TITLE_GRAPH),
            (
                graph + self.graph_w,
                Align2::LEFT_CENTER,
                TITLE_MESSAGE,
            ),
            (age, Align2::RIGHT_CENTER, TITLE_AGE),
        ];
        if self.tags_w > COL_GAP {
            titles.push((
                end - CHIP_PAD,
                Align2::RIGHT_CENTER,
                TITLE_TAG,
            ));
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
        painter.extend(dashes(
            &circle(node),
            Stroke::new(1.8, uncommitted.color),
        ));
        view.text(
            view.rect.left() + self.branches_w + self.graph_w,
            &uncommitted_text(uncommitted),
            &self.font,
            self.text_color,
        );
    }

    /// The painter of the graph column.
    fn graph_painter(
        &self,
        view: &RowView<'_>,
    ) -> egui::Painter {
        let left = view.rect.left() + self.branches_w;
        return view.painter.with_clip_rect(Rect::from_x_y_ranges(
            left..=left + self.graph_w,
            view.rect.y_range(),
        ));
    }

    /// Draws the titles of the columns. The buttons of a dragged commit, or the search, take their place. It gives
    /// what a drop on a button asks for.
    fn header(
        &self,
        ui: &mut egui::Ui,
        snap: &RepoSnapshot,
        view: Rect,
        row: Rangef,
        search: &mut Option<Search>,
        count: &str,
    ) -> Option<ProjectAction> {
        let line = view.bottom() - 0.5;
        ui.painter().hline(view.x_range(), line, self.mark_stroke);
        let place = Rect::from_min_size(
            view.min,
            Vec2::new(view.width(), theme::ROW_H),
        );
        match drop_zones::commit_offers(ui.ctx(), snap) {
            None => {}
            Some(offers) => return drop_zones::show_line(ui, place, offers),
        }
        match search {
            None => {
                let titles = place.with_max_x(place.right() - button::ICON_W - theme::SMALL);
                self.draw_titles(ui.painter(), titles, row);
                *search = search_button(ui, place).then(Search::new);
            }
            Some(open) => {
                if open.show(ui, place, count) {
                    *search = None;
                }
            }
        }
        return None;
    }

    /// A line that comes from the top of the row in a lane.
    fn lane_segment(
        &self,
        view: &RowView<'_>,
        lane: LaneIndex,
        start: Pos2,
        end: Pos2,
    ) -> Segment {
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
    fn lane_x(
        &self,
        view: &RowView<'_>,
        lane: LaneIndex,
    ) -> f32 {
        return view.rect.left() + self.branches_w + px(lane.get()) * LANE_W + LANE_W / 2.0;
    }

    /// The first color of a mask, or gray when the mask is empty: the main branch.
    fn mask_color(
        &self,
        mask: u64,
    ) -> Color32 {
        let color = mask & !ACTIVE;
        if color == 0 {
            return self.weak_color;
        }
        let slot = usize::try_from(color.trailing_zeros()).unwrap_or(0);
        return branch_color(&self.visuals, ColorIndex::new(slot));
    }

    fn mask_segment(
        &self,
        mask: u64,
        start: Pos2,
        end: Pos2,
    ) -> Segment {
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
        calculated: &Calculated,
        uncommitted: &'view [UncommittedRow<'view>],
        query: Option<&'view Query>,
    ) -> Self {
        let visuals = ui.visuals();
        let active_branches: HashSet<&str> = snap
            .worktrees
            .iter()
            .filter(|worktree| return worktree.head.is_some())
            .filter_map(WorktreeInfo::held_branch)
            .map(BranchName::as_str)
            .collect();
        // As wide as the widest group: the graph does not move when the user scrolls
        let (widest, tags_w) = calculated
            .labelled
            .iter()
            .filter_map(|commit| return snap.commits.get(commit.get()))
            .map(|commit| {
                let SplitRefs { branches, tags } = split_refs(&commit.refs, &active_branches);
                return (
                    group_w(ui.painter(), &branches),
                    group_w(ui.painter(), &tags),
                );
            })
            .fold(
                (0.0_f32, 0.0_f32),
                |(widest, tags_w), (branches, tags)| {
                    return (widest.max(branches), tags_w.max(tags));
                },
            );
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
                &calculated.oldest_times,
                Timestamp::now().as_second(),
            )
            .into_iter()
            .map(|(commit, text)| {
                let row = commit.get().saturating_add(uncommitted.len());
                return (RowIndex::new(row), text);
            })
            .collect(),
            marker: Marker::new(visuals, query),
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
    fn node(
        &self,
        view: &RowView<'_>,
        graph: &Row,
    ) -> Pos2 {
        return Pos2::new(
            self.lane_x(view, graph.lane),
            view.rect.center().y,
        );
    }

    /// A line that goes from the node of the row to a parent.
    fn node_segment(
        &self,
        view: &RowView<'_>,
        mask: u64,
        start: Pos2,
        end: Pos2,
    ) -> Segment {
        match self.uncommitted.get(view.row.get()) {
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

    /// The background of a row. The selection comes before the pointer.
    const fn row_fill(
        &self,
        is_marked: bool,
        is_hovered: bool,
    ) -> Color32 {
        match (is_marked, is_hovered) {
            (true, _) => return self.selected_fill,
            (false, true) => return self.hover_fill,
            (false, false) => return Color32::TRANSPARENT,
        }
    }

    /// The color of the uncommitted changes whose line is in this lane at the top of the row.
    fn uncommitted_color(
        &self,
        row: RowIndex,
        lane: LaneIndex,
    ) -> Option<Color32> {
        return self
            .uncommitted
            .iter()
            .zip(&self.uncommitted_lanes)
            .enumerate()
            .find(|(start, (uncommitted, line_lane))| {
                return **line_lane == Some(lane) && *start < row.get() && row <= uncommitted.line_end;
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
pub(crate) fn branch_color(
    visuals: &egui::Visuals,
    color: ColorIndex,
) -> Color32 {
    let colors = match (
        visuals.dark_mode,
        theme::has_contrast(visuals),
    ) {
        (false, false) => &BRANCH_COLORS_LIGHT,
        (false, true) => &BRANCH_COLORS_LIGHT_CONTRAST,
        (true, false) => &BRANCH_COLORS_DARK,
        (true, true) => &BRANCH_COLORS_DARK_CONTRAST,
    };
    return palette(colors, color);
}

/// Scrolls the least to show a `row` of a list of rows of height `row_h`. Call it in `show_rows`,
/// before the row `first`, the first one that it draws.
pub(crate) fn reveal_row(
    ui: &egui::Ui,
    first: usize,
    row: usize,
    row_h: f32,
) {
    // The left of the visible part: the horizontal scroll stays
    let top = ui.cursor().top() - px(first) * row_h + px(row) * row_h;
    let rect = Rect::from_min_size(
        Pos2::new(ui.clip_rect().left(), top),
        Vec2::new(1.0, row_h),
    );
    ui.scroll_to_rect(rect, None);
}

/// The commit of a selection. The changes of a worktree have none.
pub(crate) const fn selected_commit(change_set: &ChangeSet) -> Option<Oid> {
    match change_set {
        ChangeSet::Commit(oid) => return Some(*oid),
        ChangeSet::Commits(_) | ChangeSet::Staged(_) | ChangeSet::Unstaged(_) | ChangeSet::Worktree(_) => return None,
    }
}

pub(crate) fn show(
    ui: &mut egui::Ui,
    snap: &RepoSnapshot,
    state: ViewState<'_>,
) {
    if snap.commits.is_empty() {
        ui.centered_and_justified(|center| return center.label("No commits"));
        return;
    }
    let ViewState {
        action,
        calculated,
        marked,
        pointed,
        reveal,
        scroll_to,
        search,
        selected,
        uncommitted,
    } = state;
    let query = search.as_ref().and_then(Search::query);
    let found = query.as_ref().map(|asked| return calculated.find(snap, asked));
    let commits = found.as_deref();
    // The branch under the pointer comes before the search: the user looks at it now
    let history = pointed.map(|tip| return calculated.history(snap, tip));
    let lit = history.as_deref().or(commits);
    match search_row(
        ui.ctx(),
        snap,
        search,
        commits,
        selected.as_ref(),
    ) {
        None => {}
        Some(row) => {
            *selected = row_kind(snap, uncommitted, row).map(RowKind::change_set);
            marked.clear();
            *reveal = Some(row);
        }
    }
    let scene = Scene::new(
        ui,
        snap,
        calculated,
        uncommitted,
        query.as_ref(),
    );
    // The marks move when no event comes
    ui.ctx().request_repaint_after(MARK_UPDATE);

    // No space between rows: the graph lines must connect
    // (and show_rows uses this spacing to calculate the visible rows)
    ui.spacing_mut().item_spacing.y = 0.0;
    // Before the scroll area: the titles stay when the rows move
    let titles_size = Vec2::new(ui.available_width(), TITLE_H);
    let (_, titles_rect) = ui.allocate_space(titles_size);
    let area = scroll_area(ui, scroll_to.take());
    let shown = area.show_rows(
        ui,
        ROW_H,
        snap.graph.rows.len(),
        |list, range| {
            match reveal.take() {
                None => {}
                Some(row) => reveal_row(list, range.start, row.get(), ROW_H),
            }
            // As wide as the view: the ages are at its right end
            let least = scene.branches_w + scene.graph_w + MESSAGE_MIN_W + scene.tags_w + MARK_W;
            let width = list.available_width().max(least);
            for row in range.map(RowIndex::new) {
                let (kind, graph) = match (
                    row_kind(snap, uncommitted, row),
                    snap.graph.rows.get(row.get()),
                ) {
                    (Some(kind), Some(graph)) => (kind, graph),
                    (None, _) | (_, None) => continue,
                };
                let (_, rect) = list.allocate_space(Vec2::new(width, ROW_H));
                let response = row_zone(list, rect, snap, kind, marked);
                if !list.is_rect_visible(rect) {
                    continue;
                }
                let painter = list.painter_at(rect);
                let is_marked = kind.is_selected(selected.as_ref()) || kind.is_marked(marked);
                let fill = scene.row_fill(is_marked, response.hovered());
                painter.rect_filled(rect, CornerRadius::ZERO, fill);
                if response.clicked() {
                    let modifiers = list.input(|input| return input.modifiers);
                    click(snap, kind, modifiers, selected, marked);
                }
                *action = row_menu(
                    &response,
                    snap,
                    &mut calculated.menu,
                    kind,
                    selected,
                    marked,
                )
                .or_else(|| return action.take());
                let texts = texts_painter(
                    &painter,
                    is_dimmed(lit, row, uncommitted.len()),
                );
                let view = RowView {
                    is_hovered: response.hovered(),
                    lanes: calculated.lanes(row),
                    mask: calculated.mask(row),
                    painter,
                    rect,
                    row,
                    texts,
                };
                match kind {
                    RowKind::Commit(commit) => scene.draw_commit_row(&view, graph, commit),
                    RowKind::Uncommitted(changes) => scene.draw_uncommitted_row(&view, graph, changes),
                }
            }
            return width;
        },
    );
    let left = shown.inner_rect.left() - shown.state.unclamped_offset().x;
    let row = Rangef::new(left, left + shown.inner);
    let count = search_count(snap, commits, selected.as_ref());
    *action = scene
        .header(
            ui,
            snap,
            titles_rect,
            row,
            search,
            &count,
        )
        .or_else(|| return action.take());
}

/// The commits of an action on a row: the marked ones when it is one of them.
fn acted_on(
    oid: Oid,
    marked: &[Oid],
) -> Vec<Oid> {
    if marked.contains(&oid) {
        return marked.to_vec();
    }
    return vec![oid];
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
            let marks = commit_menu::mark(
                snap,
                marked,
                before,
                commit.oid,
                modifiers,
            );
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

/// The position of the selected commit.
fn current_commit(
    snap: &RepoSnapshot,
    selected: Option<&ChangeSet>,
) -> Option<CommitIndex> {
    let oid = selected.and_then(selected_commit).or_none()?;
    return snap.index.get(&oid).copied();
}

fn dashes(
    path: &[Pos2],
    stroke: Stroke,
) -> Vec<egui::Shape> {
    return egui::Shape::dashed_line(path, stroke, DASH, DASH_GAP);
}

/// The start of a text, on one line.
fn first_words(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().take(DESCRIPTION_WORDS).collect();
    return words.join(" ");
}

/// The width of a group: the first label, and the counter label if there are more.
fn group_w(
    painter: &egui::Painter,
    refs: &[&RefLabel],
) -> f32 {
    let counter = count_text(refs).map_or(0.0, |count| {
        return text_w(painter, &count);
    });
    let first = refs.first().map_or(0.0, |label| {
        return ref_w(painter, label);
    });
    return first + counter;
}

/// Tells if the texts of a row are pale: the commits of the search or of the branch under the pointer stay lit.
/// `before` is the number of the rows before the commits: they are pale too.
fn is_dimmed(
    lit: Option<&[CommitIndex]>,
    row: RowIndex,
    before: usize,
) -> bool {
    return lit.is_some_and(|commits| {
        return row.get().checked_sub(before).is_none_or(|position| {
            return commits.binary_search(&CommitIndex::new(position)).is_err();
        });
    });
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
fn palette(
    colors: &[Color32],
    position: ColorIndex,
) -> Color32 {
    return position
        .get()
        .checked_rem(colors.len())
        .and_then(|index| return colors.get(index))
        .copied()
        .unwrap_or(Color32::GRAY);
}

/// A number of rows or of columns, for a calculation in pixels. An `f32` has no conversion from a `u32`: the two
/// halves go one after the other.
fn px(count: usize) -> f32 {
    let half = |part: usize| return f32::from(u16::try_from(part).unwrap_or(u16::MAX));
    return half(count >> 16).mul_add(65_536.0, half(count & 0xFFFF));
}

/// The color of a label. `color` is the one of its commit. The tags have the color of the messages.
fn ref_color(
    visuals: &egui::Visuals,
    kind: RefKind,
    color: Color32,
) -> Color32 {
    match kind {
        RefKind::LocalBranch | RefKind::RemoteBranch => return color,
        RefKind::Tag => return visuals.text_color(),
    }
}

/// The width of a label: the one of its text, up to a limit.
fn ref_w(
    painter: &egui::Painter,
    label: &RefLabel,
) -> f32 {
    return text_w(painter, label.name.short()).min(label_w(label.kind));
}

/// What a row shows: the uncommitted changes are before the commits.
fn row_kind<'view>(
    snap: &'view RepoSnapshot,
    uncommitted: &'view [UncommittedRow<'view>],
    row: RowIndex,
) -> Option<RowKind<'view>> {
    match row.get().checked_sub(uncommitted.len()) {
        None => return uncommitted.get(row.get()).map(RowKind::Uncommitted),
        Some(position) => return snap.commits.get(position).map(RowKind::Commit),
    }
}

/// The menu of a commit. It acts on the selection: a different commit becomes the selection.
fn row_menu(
    response: &egui::Response,
    snap: &RepoSnapshot,
    menu: &mut MenuBlocks,
    kind: RowKind<'_>,
    selected: &mut Option<ChangeSet>,
    marked: &mut Vec<Oid>,
) -> Option<ProjectAction> {
    let commit = match kind {
        RowKind::Commit(commit) => commit,
        RowKind::Uncommitted(_) => return None,
    };
    if response.secondary_clicked() && !marked.contains(&commit.oid) {
        *selected = Some(kind.change_set());
        marked.clear();
    }
    let commits = acted_on(commit.oid, marked);
    if response.secondary_clicked() && !menu.has_menu(snap, &commits) {
        return None;
    }
    let mut action = None;
    response.context_menu(|ui| {
        action = commit_menu::show(ui, snap, menu, &commits);
    });
    return action;
}

/// Covers a row: a click selects it, and a drag takes its commit, or the marked ones with it.
fn row_zone(
    ui: &egui::Ui,
    rect: Rect,
    snap: &RepoSnapshot,
    kind: RowKind<'_>,
    marked: &[Oid],
) -> egui::Response {
    let commit = match kind {
        RowKind::Commit(commit) => Some(commit.oid),
        RowKind::Uncommitted(_) => None,
    };
    let zone = Zone {
        click: Some(()),
        is_movable: commit.is_some(),
    };
    // The id of the commit, not of the row: an open menu stays on its commit after a load
    let id = ui.scope_id().with(("row", kind.key()));
    let touched = zone.interact(ui, rect, id);
    match commit {
        None => {}
        Some(oid) => {
            let mut commits = acted_on(oid, marked);
            commits.reverse();
            drag::start(
                &touched,
                snap,
                DragKind::Commits(commits),
            );
        }
    }
    return touched.response;
}

fn s_curve(
    painter: &egui::Painter,
    segment: &Segment,
) {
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

/// The area of the rows, scrolled to a row when something asks for it.
fn scroll_area(
    ui: &egui::Ui,
    scroll_to: Option<RowIndex>,
) -> egui::ScrollArea {
    let area = egui::ScrollArea::both().auto_shrink([false, false]);
    match scroll_to {
        None => return area,
        Some(row) => {
            let target = (px(row.get()) * ROW_H - ui.available_height() / 3.0).max(0.0);
            return area.vertical_scroll_offset(target);
        }
    }
}

/// Draws the button of the search at the right end of the titles, and tells if the user clicks it.
fn search_button(
    ui: &mut egui::Ui,
    place: Rect,
) -> bool {
    let rect = place.with_min_x(place.right() - button::ICON_W);
    let mut end = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    return button::icon(&mut end, icons::SEARCH, false)
        .on_hover_text(search::HINT)
        .clicked();
}

/// The place of the selected commit in the ones of the search.
fn search_count(
    snap: &RepoSnapshot,
    found: Option<&[CommitIndex]>,
    selected: Option<&ChangeSet>,
) -> String {
    return found.map_or_default(|commits| {
        return search::count(
            commits,
            current_commit(snap, selected),
            snap.commits.len(),
        );
    });
}

/// The row that the search selects in this frame.
fn search_row(
    ctx: &egui::Context,
    snap: &RepoSnapshot,
    search: &mut Option<Search>,
    found: Option<&[CommitIndex]>,
    selected: Option<&ChangeSet>,
) -> Option<RowIndex> {
    let current = current_commit(snap, selected);
    let next = search
        .as_mut()
        .or_none()?
        .follow(ctx, found.unwrap_or_default(), current)
        .or_none()?;
    let commit = snap.commits.get(next.get()).or_none()?;
    return snap.graph_row(commit.oid);
}

/// Puts the branches of the worktrees first: the row shows only one label. Then come the other local branches,
/// and the ones of the remotes.
fn split_refs<'refs>(
    refs: &'refs [RefLabel],
    active_branches: &HashSet<&str>,
) -> SplitRefs<'refs> {
    let mut branches: Vec<&RefLabel> = refs
        .iter()
        .filter(|label| return !matches!(label.kind, RefKind::Tag))
        .collect();
    branches.sort_by_key(|label| {
        let is_local = label.kind == RefKind::LocalBranch;
        let is_active = is_local && active_branches.contains(label.name.short());
        return (!is_active, !is_local);
    });
    let tags = refs.iter().filter(|label| matches!(label.kind, RefKind::Tag)).collect();
    return SplitRefs { branches, tags };
}

/// The width of a label that shows all of `text`: the counter label.
fn text_w(
    painter: &egui::Painter,
    text: &str,
) -> f32 {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::proportional(CHIP_FONT),
        Color32::WHITE,
    );
    return galley.size().x + 2.0 * CHIP_PAD;
}

/// The painter of the texts of a row.
fn texts_painter(
    painter: &egui::Painter,
    is_dimmed: bool,
) -> egui::Painter {
    let mut texts = painter.clone();
    if is_dimmed {
        texts.multiply_opacity(DIMMED);
    }
    return texts;
}

fn uncommitted_text(row: &UncommittedRow<'_>) -> String {
    return row.progress.map_or_else(
        || return format!("Uncommitted changes ({})", row.count),
        |progress| {
            let name = progress.operation.title();
            return progress.place().map_or_else(
                || return format!("{name} in progress"),
                |[number, total]| return format!("{name} in progress ({number} / {total})"),
            );
        },
    );
}

/// The width of the widest label: the popup gives it to all the labels of a row.
fn widest_w(
    painter: &egui::Painter,
    refs: &[&RefLabel],
) -> f32 {
    return refs
        .iter()
        .map(|label| return ref_w(painter, label))
        .fold(0.0, f32::max);
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use gitkree_core::positions::CommitIndex;
    use gitkree_core::rewrite;
    use gitkree_core::rewrite::Edit;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::commit;
    use crate::commit_menu::tests::item_key;
    use crate::commit_menu::tests::oid;
    use crate::commit_menu::tests::ref_name;
    use crate::commit_menu::tests::snapshot;
    use crate::dialog::Topic;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::paint;
    use crate::screen::show as show_window;
    use crate::theme::Choice;
    use crate::theme::tests::ThemeCase;

    /// The height of the window.
    const HEIGHT: f32 = 400.0;

    struct View {
        selected: Option<ChangeSet>,
        snap: RepoSnapshot,
    }

    #[test]
    fn a_commit_without_an_action_opens_no_menu() {
        let is_open_after = |message: &str| {
            let mut window = window(laid_out(snapshot()), 600.0);
            let row = window.center(message);
            window.press_button(row, egui::PointerButton::Secondary);
            let selected = &window.state().data.selected;
            assert!(
                selected.is_some(),
                "the click selects the commit"
            );
            return egui::Popup::is_any_open(&window.ctx);
        };
        assert!(is_open_after("message 3"));
        assert!(
            !is_open_after("message 6"),
            "a merge at the end of shop"
        );
    }

    #[test]
    fn a_line_of_an_age_is_only_between_two_commits() {
        let lines = |first_time: i64| {
            let mut snap = snapshot();
            snap.commits[0].time = first_time;
            let window = window(laid_out(snap), 600.0);
            assert!(
                window
                    .painted()
                    .iter()
                    .any(|found| return found.text.ends_with("years ago"))
            );
            let shapes = &window.output().shapes;
            return shapes
                .iter()
                .filter(|clipped| {
                    return matches!(&clipped.shape, egui::Shape::LineSegment { points: [start, end], .. }
                        if (start.y - end.y).abs() < 0.1 && end.x - start.x > 100.0);
                })
                .count();
        };
        // The line of the titles is always there
        assert_eq!(lines(0), 1, "all the commits are old");
        let now = Timestamp::now().as_second();
        assert_eq!(lines(now), 2, "the first commit is new");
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
        let mut window = window(load(6), 600.0);
        window.press_button(
            window.center("message 2"),
            egui::PointerButton::Secondary,
        );
        assert!(
            window.has_text("Revert…"),
            "main at once"
        );
        assert!(
            !window.has_text("Move up…"),
            "in the submenu"
        );
        // The branch is in the menu and in no label of the graph
        let title = window.center("shop-cart");
        window.move_to(title);
        let up = window.center("Move up…");
        assert!(up.x > title.x, "on the right");
        window.move_to(up);
        // `main` has one action less: the row of the submenu goes up
        window.state_mut().data.snap = load(2);
        window.run();
        let moved = window.center("Move up…");
        assert!(moved.y < up.y, "the row went up");
        assert_eq!(window.state_mut().answers(), []);
        window.click_at(moved);
        let actions = window.state_mut().answers();
        assert!(
            matches!(
                actions.as_slice(),
                [ProjectAction::Open(Topic::Rewrite(order))] if order.branch == branch_name("shop-cart")
            ),
            "{actions:?}"
        );
        assert!(
            !egui::Popup::is_any_open(&window.ctx),
            "the menu closes"
        );
    }

    #[test]
    fn an_open_menu_stays_on_its_commit_after_a_load() {
        let mut later = snapshot();
        later.commits.insert(0, commit(7, &[4]));
        later.items[1].tip = oid(7);
        let mut window = window(laid_out(snapshot()), 600.0);
        window.press_button(
            window.center("message 3"),
            egui::PointerButton::Secondary,
        );
        window.state_mut().data.snap = laid_out(later);
        window.run();
        window.click_text("Move up");
        let expected = rewrite::Order {
            branch: branch_name("shop-cart"),
            edit: Edit::MoveUp(oid(3)),
            tip: oid(7),
        };
        let actions = window.state_mut().answers();
        assert_eq!(
            actions,
            [ProjectAction::Rewrite(expected)]
        );
    }

    #[test]
    fn branch_colors_are_readable_in_each_theme() {
        for ThemeCase { choice, least, visuals } in theme::tests::each_theme() {
            for slot in 0..COLOR_COUNT {
                let color = branch_color(&visuals, ColorIndex::new(slot));
                let found = theme::tests::contrast(color, visuals.panel_fill);
                assert!(
                    found >= least,
                    "{choice:?} {slot} {found}"
                );
            }
        }
    }

    #[test]
    fn branch_colors_are_stronger_with_more_contrast() {
        let strength = |choice: Choice| {
            let theme = theme::tests::each_theme()
                .into_iter()
                .find(|theme| return theme.choice == choice)
                .unwrap();
            // The distance of a color from gray
            let total: u32 = (0..COLOR_COUNT)
                .map(|slot| {
                    let color = branch_color(&theme.visuals, ColorIndex::new(slot));
                    let [red, green, blue, _] = color.to_array();
                    let most = red.max(green).max(blue);
                    return u32::from(most.abs_diff(red.min(green).min(blue)));
                })
                .sum();
            return total;
        };
        assert!(strength(Choice::DarkContrast) > strength(Choice::Dark));
        assert!(strength(Choice::LightContrast) > strength(Choice::Light));
    }

    #[test]
    fn count_text_counts_the_labels_after_the_first_one() {
        let main = label("refs/heads/main", RefKind::LocalBranch);
        let remote = label(
            "refs/remotes/origin/main",
            RefKind::RemoteBranch,
        );
        let other = label(
            "refs/remotes/origin/dev",
            RefKind::RemoteBranch,
        );
        assert_eq!(count_text(&[]), None);
        assert_eq!(count_text(&[&main]), None);
        assert_eq!(
            count_text(&[&main, &remote, &other]).as_deref(),
            Some("+2")
        );
    }

    #[test]
    fn drag_of_a_commit_puts_the_buttons_in_place_of_the_titles() {
        let mut window = window(laid_out(snapshot()), 600.0);
        let still = window.rect("message 6");
        let title = window.rect(TITLE_BRANCH);
        let drag = |shown: &mut Harness<'_, Tested<View, ProjectAction>>, commits: Vec<Oid>| {
            let payload = drag::Dragged {
                holders: Vec::new(),
                kind: DragKind::Commits(commits),
                project: shown.state().data.snap.path.clone(),
            };
            egui::DragAndDrop::set_payload(&shown.ctx, payload);
            shown.run();
        };
        let labels = ["new branch", "new worktree", "new tag"];
        let oid = window.state().data.snap.commits[0].oid;
        drag(&mut window, vec![oid]);
        assert!(!window.has_text(TITLE_BRANCH));
        let [branch, worktree, tag] = labels.map(|label| return window.rect(label));
        assert!(
            branch.right() < worktree.left(),
            "{branch} {worktree}"
        );
        assert!(
            worktree.right() < tag.left(),
            "{worktree} {tag}"
        );
        assert!(
            tag.right() < 400.0,
            "as wide as the texts"
        );
        assert!((branch.center().y - title.center().y).abs() < 1.0);
        let moved = window.rect("message 6");
        assert_eq!(
            moved, still,
            "the rows stay at their place"
        );
        window.set_size(Vec2::new(240.0, HEIGHT));
        window.run();
        let [first, second, last] = labels.map(|label| return window.rect(label));
        assert!((first.center().y - second.center().y).abs() < 1.0);
        assert!(
            last.top() > first.bottom(),
            "no space: on the next line"
        );
        assert!((last.left() - first.left()).abs() < 1.0);
        window.set_size(Vec2::new(600.0, HEIGHT));
        drag(&mut window, vec![oid, oid]);
        assert!(
            window.has_text(TITLE_BRANCH),
            "no button"
        );
    }

    #[test]
    fn first_words_puts_the_start_of_a_text_on_one_line() {
        assert_eq!(first_words("- a\n\n  - b\n"), "- a - b");
        assert_eq!(first_words(&"a ".repeat(100)).len(), 79);
    }

    #[test]
    fn history_has_the_commits_that_a_tip_reaches() {
        let snap = snapshot();
        let mut calculated = Calculated::new(&snap, vec![0; snap.commits.len()]);
        // 4 → 3 → 2 → 1, and 6 is a merge of 2 and 5
        let history = calculated.history(&snap, oid(4));
        assert_eq!(
            history.iter().map(|commit| return commit.get()).collect::<Vec<usize>>(),
            [2, 3, 4, 5]
        );
        assert!(
            is_dimmed(Some(&history), RowIndex::new(1), 0),
            "5 is not in its history"
        );
        assert!(!is_dimmed(
            Some(&history),
            RowIndex::new(2),
            0
        ));
        assert!(
            is_dimmed(Some(&history), RowIndex::new(0), 1),
            "the uncommitted changes are pale"
        );
        assert!(!is_dimmed(None, RowIndex::new(0), 1));
    }

    #[test]
    fn is_pushed_tells_if_a_remote_branch_has_the_commit() {
        let snap = commit_menu::tests::snapshot();
        let mut calculated = Calculated::new(&snap, Vec::new());
        let of = |id: u8| return calculated.is_pushed(&snap, commit_menu::tests::oid(id));
        assert_eq!([2, 4, 2].map(of), [true, false, true]);
    }

    fn label(
        full: &str,
        kind: RefKind,
    ) -> RefLabel {
        return RefLabel {
            name: ref_name(full),
            kind,
        };
    }

    #[test]
    fn labels_have_a_frame_for_the_branches_of_the_worktrees_only() {
        let mut snap = laid_out(snapshot());
        snap.commits[0].refs = vec![label(
            "refs/heads/shop",
            RefKind::LocalBranch,
        )];
        snap.commits[1].refs = vec![label(
            "refs/heads/fix/typo",
            RefKind::LocalBranch,
        )];
        snap.commits[4].refs = vec![label(
            "refs/remotes/origin/shop",
            RefKind::RemoteBranch,
        )];
        let window = window(snap, 600.0);
        let framed: Vec<f32> = window
            .output()
            .shapes
            .iter()
            .filter(|clipped| {
                return matches!(&clipped.shape, egui::Shape::Rect(found) if found.stroke.width > 0.0);
            })
            .map(|clipped| return clipped.shape.visual_bounding_rect().center().y)
            .collect();
        assert_eq!(framed.len(), 1, "{framed:?}");
        assert!((framed[0] - window.center("shop").y).abs() < 2.0);
    }

    /// The snapshot with the rows of its commits.
    fn laid_out(mut snap: RepoSnapshot) -> RepoSnapshot {
        snap.graph.rows = vec![Row::default(); snap.commits.len()];
        snap.index = snap
            .commits
            .iter()
            .enumerate()
            .map(|(row, found)| return (found.oid, CommitIndex::new(row)))
            .collect();
        return snap;
    }

    #[test]
    fn messages_are_aligned_and_the_age_is_in_a_narrow_view() {
        let mut snap = laid_out(snapshot());
        snap.commits[1].refs = vec![label("refs/tags/v1.0.0", RefKind::Tag)];
        let width = 420.0;
        let window = window(snap, width);
        let (message, tag) = (
            window.rect("message 5"),
            window.rect("v1.0.0"),
        );
        assert!((message.left() - window.rect("message 6").left()).abs() < 1.0);
        assert!(
            tag.left() > message.right(),
            "the tag is after the message"
        );
        let texts = window.painted();
        let age = texts
            .iter()
            .find(|found| return found.text.ends_with(" ago"))
            .map(|found| return found.rect)
            .unwrap();
        assert!(age.right() <= width, "{age}");
        assert!(
            tag.right() < age.left() + 1.0,
            "{tag} {age}"
        );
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
        let texts = window(snap, 200.0).painted();
        let is_whole = texts
            .iter()
            .any(|found| return found.text == "message 5" && !found.is_cut);
        assert!(
            is_whole,
            "the tags do not take the place of the message"
        );
    }

    #[test]
    fn palette_starts_again_after_its_last_color() {
        let colors = [Color32::RED, Color32::BLUE];
        assert_eq!(
            palette(&colors, ColorIndex::new(1)),
            Color32::BLUE
        );
        assert_eq!(
            palette(&colors, ColorIndex::new(2)),
            Color32::RED
        );
        assert_eq!(
            palette(&[], ColorIndex::new(0)),
            Color32::GRAY
        );
    }

    #[test]
    fn px_gives_the_position_of_a_row_in_a_long_history() {
        for (count, expected) in [
            (0, 0.0),
            (0xFFFF, 65_535.0),
            (0x0001_0000, 65_536.0),
            (1_000_000, 1_000_000.0_f32),
        ] {
            assert!(
                (px(count) - expected).abs() < 0.5,
                "{count}"
            );
        }
    }

    #[test]
    fn split_refs_puts_active_then_local_branches_first_and_tags_apart() {
        let refs = vec![
            label(
                "refs/remotes/origin/main",
                RefKind::RemoteBranch,
            ),
            label("refs/tags/v1.0", RefKind::Tag),
            label("refs/heads/dev", RefKind::LocalBranch),
            label("refs/heads/main", RefKind::LocalBranch),
        ];
        let SplitRefs { branches, tags } = split_refs(&refs, &HashSet::from(["main"]));
        let names: Vec<&str> = branches.iter().map(|branch| return branch.name.short()).collect();
        assert_eq!(names, ["main", "dev", "origin/main"]);
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].name, ref_name("refs/tags/v1.0"));
    }

    #[test]
    fn titles_are_over_their_columns() {
        let mut snap = laid_out(snapshot());
        let without_tag = window(laid_out(snapshot()), 600.0);
        assert!(
            !without_tag.has_text(TITLE_TAG),
            "no tag"
        );
        snap.commits[1].refs = vec![label("refs/tags/v1.0.0", RefKind::Tag)];
        let window = window(snap, 600.0);
        let rect = |text: &str| return window.rect(text);
        let (title, message) = (rect(TITLE_MESSAGE), rect("message 6"));
        assert!((title.left() - message.left()).abs() < 2.0);
        assert!(
            title.bottom() <= message.top(),
            "{title} {message}"
        );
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
        let window = paint(WINDOW, [0.0; 3], |ui, widths| {
            let (short, long) = (
                label("refs/heads/dev", RefKind::LocalBranch),
                label(
                    "refs/remotes/origin/feat/search",
                    RefKind::RemoteBranch,
                ),
            );
            *widths = [
                vec![&short],
                vec![&long],
                vec![&short, &long],
            ]
            .map(|refs| return widest_w(ui.painter(), &refs));
        });
        let [short, long, group] = window.state().data;
        assert!(short < long, "{short} {long}");
        assert!(
            (group - long).abs() < 0.01,
            "{group} {long}"
        );
    }

    /// The graph in a view of this width.
    fn window(
        snap: RepoSnapshot,
        width: f32,
    ) -> Harness<'static, Tested<View, ProjectAction>> {
        let view = View { selected: None, snap };
        return show_window(
            Vec2::new(width, HEIGHT),
            view,
            |ui, shown| {
                let mut action = None;
                show(
                    ui,
                    &shown.snap,
                    ViewState {
                        action: &mut action,
                        calculated: &mut Calculated::new(&shown.snap, Vec::new()),
                        marked: &mut Vec::new(),
                        pointed: None,
                        reveal: &mut None,
                        scroll_to: &mut None,
                        search: &mut None,
                        selected: &mut shown.selected,
                        uncommitted: &[],
                    },
                );
                return action;
            },
        );
    }
}
