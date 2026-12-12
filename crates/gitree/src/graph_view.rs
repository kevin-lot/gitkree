//! Main view: virtualized history with a hand-drawn graph
//! and the strip of the checked items: one column for each checked branch or worktree.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
    epaint::CubicBezierShape,
    text::{LayoutJob, TextWrapping},
};
use std::collections::HashSet;

use git2::Oid;

use gitree_core::git::{RefKind, RefLabel, RepoSnapshot};

use crate::icons;

pub const ROW_H: f32 = 30.0;
/// Worktree colors (left strip, HEAD rings)
pub const WT_COLORS: [Color32; 6] = [
    Color32::from_rgb(0xff, 0xd1, 0x66),
    Color32::from_rgb(0x06, 0xd6, 0xa0),
    Color32::from_rgb(0xef, 0x47, 0x6f),
    Color32::from_rgb(0x11, 0x8a, 0xb2),
    Color32::from_rgb(0xc7, 0x7d, 0xff),
    Color32::from_rgb(0xff, 0x8c, 0x42),
];
/// The width of each branch label. A longer name ends with "…".
const BRANCH_LABEL_W: f32 = 180.0;
const CHIP_FONT: f32 = 12.0;
const CHIP_GAP: f32 = 6.0;
const CHIP_H: f32 = 20.0;
const CHIP_PAD: f32 = 6.0;
/// The space between the columns of a row.
const COL_GAP: f32 = 16.0;
const LANE_COLORS: [Color32; 8] = [
    Color32::from_rgb(0x4e, 0x9a, 0xf1),
    Color32::from_rgb(0xe5, 0x8e, 0x3a),
    Color32::from_rgb(0x5c, 0xb8, 0x5c),
    Color32::from_rgb(0xd9, 0x5c, 0x8f),
    Color32::from_rgb(0x9b, 0x7b, 0xe0),
    Color32::from_rgb(0x3b, 0xb8, 0xb0),
    Color32::from_rgb(0xd4, 0xb1, 0x3f),
    Color32::from_rgb(0xc9, 0x6a, 0x5a),
];
const LANE_W: f32 = 18.0;
const NODE_R: f32 = 5.0;
/// The padding around the labels of a column.
const POPUP_PAD: f32 = 6.0;
/// The width of each tag label. A longer name ends with "…".
const TAG_LABEL_W: f32 = 100.0;
const WT_COL_W: f32 = 14.0;

/// A column of the strip: a checked branch or worktree.
pub struct Column {
    pub color: Color32,
    /// The row of the commit that the item points to
    pub head: Option<usize>,
}

pub struct ViewState<'a> {
    /// One column for each checked item, in the order of the list
    pub columns: &'a [Column],
    /// For each commit, bit k is set when column k contains the commit
    pub masks: &'a [u64],
    pub scroll_to: &'a mut Option<usize>,
    pub selected_commit: &'a mut Option<Oid>,
}

/// The local date and time of a commit. Empty when the time is out of range.
pub fn date(ts: i64) -> String {
    jiff::Timestamp::from_second(ts)
        .map(|t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

pub fn lane_color(l: usize) -> Color32 {
    LANE_COLORS[l % LANE_COLORS.len()]
}

pub fn show(ui: &mut egui::Ui, snap: &RepoSnapshot, st: ViewState<'_>) {
    let n = snap.commits.len();
    if n == 0 {
        ui.centered_and_justified(|ui| ui.label("No commits"));
        return;
    }

    let wt_strip_w = st.columns.len() as f32 * WT_COL_W + COL_GAP;
    // The local branches that a worktree has: their labels get the worktree icon
    let wt_branches: HashSet<&str> = snap
        .worktrees
        .iter()
        .filter(|w| w.head.is_some())
        .filter_map(|w| w.branch.as_deref())
        .collect();
    let graph_w = (snap.graph.max_lanes.min(40) as f32) * LANE_W + COL_GAP;
    // The branch column is as wide as the widest group, so that the graph does not move when the
    // user scrolls.
    let branches_col_w = {
        let painter = ui.painter();
        let widest = snap
            .commits
            .iter()
            .filter(|c| !c.refs.is_empty())
            .map(|c| split_refs(&c.refs).0)
            .filter(|b| !b.is_empty())
            .map(|b| group_w(painter, &b))
            .fold(0.0, f32::max);
        widest + COL_GAP
    };

    let mut area = egui::ScrollArea::both().auto_shrink([false, false]);
    if let Some(i) = st.scroll_to.take() {
        let target = (i as f32 * ROW_H - ui.available_height() / 3.0).max(0.0);
        area = area.vertical_scroll_offset(target);
    }

    let text_color = ui.visuals().text_color();
    let weak_color = ui.visuals().weak_text_color();
    let hover_bg = ui.visuals().widgets.hovered.weak_bg_fill;
    let sel_bg = ui.visuals().selection.bg_fill.gamma_multiply(0.5);
    let font = FontId::proportional(14.0);
    // The columns of labels go on a layer over the rows
    let popup = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        ui.scope_id().with("ref_column"),
    ));
    let popup_fill = ui.visuals().window_fill;
    let popup_stroke = ui.visuals().window_stroke;
    let mono = FontId::monospace(13.0);

    // No space between rows: the graph lines must connect
    // (and show_rows uses this spacing to calculate the visible rows)
    ui.spacing_mut().item_spacing.y = 0.0;
    area.show_rows(ui, ROW_H, n, |ui, range| {
        let full_w = ui.available_width().max(800.0);
        for i in range {
            let c = &snap.commits[i];
            let g = &snap.graph.rows[i];
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(full_w, ROW_H), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let painter = ui.painter_at(rect);

            let selected = *st.selected_commit == Some(c.oid);
            if selected {
                painter.rect_filled(rect, CornerRadius::ZERO, sel_bg);
            } else if resp.hovered() {
                painter.rect_filled(rect, CornerRadius::ZERO, hover_bg);
            }
            if resp.clicked() {
                *st.selected_commit = Some(c.oid);
            }

            // The commits that no checked worktree contains are gray: all of them when no worktree is
            // checked
            let mask = st.masks.get(i).copied().unwrap_or(0);
            let dimmed = mask == 0;
            let alpha = if dimmed { 0.3 } else { 1.0 };
            let (top, bottom, cy) = (rect.top(), rect.bottom(), rect.center().y);

            // --- Strip: one column for each checked item
            let mut x = rect.left();
            for (k, col) in st.columns.iter().enumerate() {
                let color = col.color;
                let cx = x + WT_COL_W / 2.0;
                if mask & (1 << k) != 0 {
                    let is_head = col.head == Some(i);
                    let y0 = if is_head { cy } else { top };
                    painter.line_segment(
                        [Pos2::new(cx, y0), Pos2::new(cx, bottom)],
                        Stroke::new(3.0, color.gamma_multiply(0.8)),
                    );
                    if is_head {
                        painter.circle_filled(Pos2::new(cx, cy), 4.0, color);
                    }
                }
                x += WT_COL_W;
            }

            // --- Branch labels (local and remote), aligned on the left of their column: the first one
            // and a counter, or all of them in a column when the mouse is on the row
            let branches_x0 = rect.left() + wt_strip_w;
            let gx = branches_x0 + branches_col_w;
            let (branches, tags) = split_refs(&c.refs);
            if !branches.is_empty() {
                let x = branches_x0;
                if branches.len() > 1 && resp.hovered() {
                    draw_column(
                        &popup,
                        x,
                        cy,
                        &branches,
                        popup_fill,
                        popup_stroke,
                        &wt_branches,
                    );
                } else {
                    draw_group(&painter, x, cy, &branches, alpha, &wt_branches);
                }
            }

            // --- Graph
            let lx = |l: usize| gx + l as f32 * LANE_W + LANE_W / 2.0;
            for &l in &g.passing {
                s_curve(
                    &painter,
                    Pos2::new(lx(l), top),
                    Pos2::new(lx(l), bottom),
                    lane_color(l).gamma_multiply(alpha),
                );
            }
            let node = Pos2::new(lx(g.lane), cy);
            if g.has_top {
                s_curve(
                    &painter,
                    Pos2::new(lx(g.lane), top),
                    node,
                    lane_color(g.lane).gamma_multiply(alpha),
                );
            }
            for &l in &g.incoming {
                s_curve(
                    &painter,
                    Pos2::new(lx(l), top),
                    node,
                    lane_color(l).gamma_multiply(alpha),
                );
            }
            for &l in &g.outgoing {
                s_curve(
                    &painter,
                    node,
                    Pos2::new(lx(l), bottom),
                    lane_color(l).gamma_multiply(alpha),
                );
            }
            let ncol = lane_color(g.lane).gamma_multiply(alpha);
            if c.parents.len() > 1 {
                painter.circle_filled(node, NODE_R, ui.visuals().panel_fill);
                painter.circle_stroke(node, NODE_R, Stroke::new(1.8, ncol));
            } else {
                painter.circle_filled(node, NODE_R, ncol);
            }
            for col in st.columns.iter().filter(|col| col.head == Some(i)) {
                painter.circle_stroke(node, NODE_R + 3.0, Stroke::new(1.5, col.color));
            }

            // --- Text columns
            let date_w = 150.0;
            let author_w = 170.0;
            let sha_w = 90.0;
            let right = rect.right();
            let text_x0 = gx + graph_w;
            let msg_right = right - date_w - author_w - sha_w - COL_GAP;
            let tc = text_color.gamma_multiply(alpha);
            let wc = weak_color.gamma_multiply(alpha);

            // Tags, on the right of the graph, before the message: the first one and a counter,
            // or all of them in a column when the mouse is on the row
            let mut tx = text_x0;
            let msg_painter =
                painter.with_clip_rect(Rect::from_x_y_ranges(text_x0..=msg_right, top..=bottom));
            if tags.len() > 1 && resp.hovered() {
                draw_column(
                    &popup,
                    tx,
                    cy,
                    &tags,
                    popup_fill,
                    popup_stroke,
                    &wt_branches,
                );
            } else if !tags.is_empty() {
                draw_group(&msg_painter, tx, cy, &tags, alpha, &wt_branches);
            }
            if !tags.is_empty() {
                tx += group_w(&msg_painter, &tags) + COL_GAP;
            }
            msg_painter.text(
                Pos2::new(tx, cy),
                Align2::LEFT_CENTER,
                &c.summary,
                font.clone(),
                tc,
            );

            let ax = right - date_w - author_w - sha_w;
            painter
                .with_clip_rect(Rect::from_x_y_ranges(
                    ax..=ax + author_w - COL_GAP,
                    top..=bottom,
                ))
                .text(
                    Pos2::new(ax, cy),
                    Align2::LEFT_CENTER,
                    &c.author,
                    font.clone(),
                    wc,
                );
            painter.text(
                Pos2::new(right - date_w - sha_w, cy),
                Align2::LEFT_CENTER,
                date(c.time),
                font.clone(),
                wc,
            );
            painter.text(
                Pos2::new(right - sha_w, cy),
                Align2::LEFT_CENTER,
                &c.short,
                mono.clone(),
                wc,
            );
        }
    });
}

pub fn wt_color(i: usize) -> Color32 {
    WT_COLORS[i % WT_COLORS.len()]
}

/// Draws a label of width `w` at `x`. A text that is too long ends with "…".
fn chip(painter: &egui::Painter, x: f32, cy: f32, w: f32, text: &str, bg: Color32, fg: Color32) {
    let mut job =
        LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(CHIP_FONT), fg);
    job.wrap = TextWrapping::truncate_at_width(w - 2.0 * CHIP_PAD);
    let galley = painter.layout_job(job);
    let r = Rect::from_min_size(Pos2::new(x, cy - CHIP_H / 2.0), Vec2::new(w, CHIP_H));
    painter.rect_filled(r, CornerRadius::same(4), bg);
    painter.galley(
        Pos2::new(x + CHIP_PAD, cy - galley.size().y / 2.0),
        galley,
        fg,
    );
}

/// The text of the counter label: the number of labels after the first one.
fn count_text(refs: &[&RefLabel]) -> Option<String> {
    match refs.len() {
        0 | 1 => None,
        n => Some(format!("+{}", n - 1)),
    }
}

/// Draws all the labels in a column from `x`, on a popup over the next rows. The first label is
/// at `cy`.
fn draw_column(
    painter: &egui::Painter,
    x: f32,
    cy: f32,
    refs: &[&RefLabel],
    fill: Color32,
    stroke: Stroke,
    worktree_branches: &HashSet<&str>,
) {
    let lw = label_w(&refs[0].kind);
    let h = refs.len() as f32 * (CHIP_H + CHIP_GAP) - CHIP_GAP;
    let back = Rect::from_min_size(
        Pos2::new(x - POPUP_PAD, cy - CHIP_H / 2.0 - POPUP_PAD),
        Vec2::new(lw + 2.0 * POPUP_PAD, h + 2.0 * POPUP_PAD),
    );
    painter.rect(
        back,
        CornerRadius::same(6),
        fill,
        stroke,
        StrokeKind::Outside,
    );
    for (k, r) in refs.iter().enumerate() {
        let (bg, fg) = ref_colors(painter, &r.kind);
        let y = cy + k as f32 * (CHIP_H + CHIP_GAP);
        chip(painter, x, y, lw, &ref_text(r, worktree_branches), bg, fg);
    }
}

/// Draws the first label at `x`, then the counter label "+N" on its right.
fn draw_group(
    painter: &egui::Painter,
    x: f32,
    cy: f32,
    refs: &[&RefLabel],
    alpha: f32,
    worktree_branches: &HashSet<&str>,
) {
    let (bg, fg) = ref_colors(painter, &refs[0].kind);
    let (bg, fg) = (bg.gamma_multiply(alpha), fg.gamma_multiply(alpha));
    let lw = label_w(&refs[0].kind);
    let text = ref_text(refs[0], worktree_branches);
    chip(painter, x, cy, lw, &text, bg, fg);
    if let Some(text) = count_text(refs) {
        let w = text_w(painter, &text);
        chip(painter, x + lw + CHIP_GAP, cy, w, &text, bg, fg);
    }
}

/// The width of a group: the first label, and the counter label if there are more.
fn group_w(painter: &egui::Painter, refs: &[&RefLabel]) -> f32 {
    label_w(&refs[0].kind) + count_text(refs).map_or(0.0, |t| CHIP_GAP + text_w(painter, &t))
}

/// The width of a label of this kind.
fn label_w(kind: &RefKind) -> f32 {
    match kind {
        RefKind::LocalBranch | RefKind::RemoteBranch => BRANCH_LABEL_W,
        RefKind::Tag => TAG_LABEL_W,
    }
}

/// The background and text colors of a ref label. The tags are discreet: a background near the
/// panel color, and a muted text.
fn ref_colors(painter: &egui::Painter, kind: &RefKind) -> (Color32, Color32) {
    let dark = painter.ctx().global_style().visuals.dark_mode;
    match kind {
        RefKind::LocalBranch => (Color32::from_rgb(0x2d, 0x5a, 0x8c), Color32::WHITE),
        RefKind::RemoteBranch => (Color32::from_rgb(0x44, 0x48, 0x50), Color32::LIGHT_GRAY),
        RefKind::Tag if dark => (
            Color32::from_rgb(0x36, 0x33, 0x2c),
            Color32::from_rgb(0xc9, 0xbc, 0x9c),
        ),
        RefKind::Tag => (
            Color32::from_rgb(0xf2, 0xee, 0xe4),
            Color32::from_rgb(0x6e, 0x60, 0x44),
        ),
    }
}

/// The text of a label: the icon of its kind, then the name. A local branch that a worktree has
/// gets the worktree icon. `worktree_branches` gives the names of these branches.
fn ref_text(r: &RefLabel, worktree_branches: &HashSet<&str>) -> String {
    let icon = match r.kind {
        RefKind::LocalBranch if worktree_branches.contains(r.name.as_str()) => icons::WORKTREE,
        RefKind::LocalBranch => icons::LOCAL_BRANCH,
        RefKind::RemoteBranch => icons::REMOTE_BRANCH,
        RefKind::Tag => icons::TAG,
    };
    format!("{icon} {}", r.name)
}

fn s_curve(painter: &egui::Painter, a: Pos2, b: Pos2, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    if (a.x - b.x).abs() < 0.5 {
        painter.line_segment([a, b], stroke);
        return;
    }
    let mid = (a.y + b.y) / 2.0;
    painter.add(CubicBezierShape::from_points_stroke(
        [a, Pos2::new(a.x, mid), Pos2::new(b.x, mid), b],
        false,
        Color32::TRANSPARENT,
        stroke,
    ));
}

/// The branches of a commit (local first, then remote), and its tags.
fn split_refs(refs: &[RefLabel]) -> (Vec<&RefLabel>, Vec<&RefLabel>) {
    let mut branches: Vec<&RefLabel> = refs
        .iter()
        .filter(|r| !matches!(r.kind, RefKind::Tag))
        .collect();
    branches.sort_by_key(|r| !matches!(r.kind, RefKind::LocalBranch));
    let tags = refs
        .iter()
        .filter(|r| matches!(r.kind, RefKind::Tag))
        .collect();
    (branches, tags)
}

/// The width of a label that shows all of `text`: the counter label.
fn text_w(painter: &egui::Painter, text: &str) -> f32 {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::proportional(CHIP_FONT),
        Color32::WHITE,
    );
    galley.size().x + 2.0 * CHIP_PAD
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_text_counts_the_labels_after_the_first_one() {
        let main = r("main", RefKind::LocalBranch);
        let remote = r("origin/main", RefKind::RemoteBranch);
        let other = r("origin/dev", RefKind::RemoteBranch);
        assert_eq!(count_text(&[]), None);
        assert_eq!(count_text(&[&main]), None);
        assert_eq!(count_text(&[&main, &remote, &other]).as_deref(), Some("+2"));
    }

    #[test]
    fn date_has_minutes_and_is_empty_out_of_range() {
        assert_eq!(date(0).len(), "1970-01-01 00:00".len());
        assert_eq!(date(i64::MAX), "");
    }

    fn r(name: &str, kind: RefKind) -> RefLabel {
        RefLabel {
            name: name.to_owned(),
            kind,
        }
    }

    #[test]
    fn ref_text_puts_the_icon_of_the_kind_before_the_name() {
        let wt: HashSet<&str> = ["feature"].into_iter().collect();
        let text = |name, kind| ref_text(&r(name, kind), &wt);
        assert_eq!(
            text("main", RefKind::LocalBranch),
            format!("{} main", icons::LOCAL_BRANCH)
        );
        assert_eq!(
            text("feature", RefKind::LocalBranch),
            format!("{} feature", icons::WORKTREE)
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
            r("origin/main", RefKind::RemoteBranch),
            r("v1.0", RefKind::Tag),
            r("main", RefKind::LocalBranch),
        ];
        let (branches, tags) = split_refs(&refs);
        let names: Vec<&str> = branches.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["main", "origin/main"]);
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].name, "v1.0");
    }
}
