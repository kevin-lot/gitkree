//! Main view: virtualized history with a hand-drawn graph
//! and the worktree strip: one column for each selected worktree.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2,
    epaint::CubicBezierShape,
};
use git2::Oid;

use gitree_core::git::{RefKind, RepoSnapshot};

pub const ROW_H: f32 = 30.0;
const LANE_W: f32 = 18.0;
const WT_COL_W: f32 = 14.0;
const NODE_R: f32 = 5.0;
/// The space between the columns of a row.
const COL_GAP: f32 = 16.0;
/// The maximum width of the ref column. Wider labels are clipped on the left.
const REFS_MAX_W: f32 = 260.0;
const CHIP_FONT: f32 = 12.0;
const CHIP_H: f32 = 20.0;
const CHIP_PAD: f32 = 6.0;
const CHIP_GAP: f32 = 6.0;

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

/// Worktree colors (left strip, HEAD badges)
pub const WT_COLORS: [Color32; 6] = [
    Color32::from_rgb(0xff, 0xd1, 0x66),
    Color32::from_rgb(0x06, 0xd6, 0xa0),
    Color32::from_rgb(0xef, 0x47, 0x6f),
    Color32::from_rgb(0x11, 0x8a, 0xb2),
    Color32::from_rgb(0xc7, 0x7d, 0xff),
    Color32::from_rgb(0xff, 0x8c, 0x42),
];

pub fn lane_color(l: usize) -> Color32 {
    LANE_COLORS[l % LANE_COLORS.len()]
}

pub fn wt_color(i: usize) -> Color32 {
    WT_COLORS[i % WT_COLORS.len()]
}

pub struct ViewState<'a> {
    /// Indices of the checked worktrees, in display order
    pub selected_wts: &'a [usize],
    pub dim_outside_selection: bool,
    pub selected_commit: &'a mut Option<Oid>,
    pub scroll_to: &'a mut Option<usize>,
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

/// The background and text colors of a ref label.
fn ref_colors(kind: &RefKind) -> (Color32, Color32) {
    match kind {
        RefKind::LocalBranch => (Color32::from_rgb(0x2d, 0x5a, 0x8c), Color32::WHITE),
        RefKind::RemoteBranch => (Color32::from_rgb(0x44, 0x48, 0x50), Color32::LIGHT_GRAY),
        RefKind::Tag => (Color32::from_rgb(0x7a, 0x5c, 0x1e), Color32::WHITE),
    }
}

/// The width of a label: its text and the padding.
fn chip_w(painter: &egui::Painter, label: &str) -> f32 {
    let galley = painter.layout_no_wrap(
        label.to_owned(),
        FontId::proportional(CHIP_FONT),
        Color32::WHITE,
    );
    galley.size().x + 2.0 * CHIP_PAD
}

/// Draws a label at `x`, and gives its width.
fn chip(painter: &egui::Painter, x: f32, cy: f32, label: &str, bg: Color32, fg: Color32) -> f32 {
    let galley = painter.layout_no_wrap(label.to_owned(), FontId::proportional(CHIP_FONT), fg);
    let w = galley.size().x + 2.0 * CHIP_PAD;
    let r = Rect::from_min_size(Pos2::new(x, cy - CHIP_H / 2.0), Vec2::new(w, CHIP_H));
    painter.rect_filled(r, CornerRadius::same(4), bg);
    painter.galley(
        Pos2::new(x + CHIP_PAD, cy - galley.size().y / 2.0),
        galley,
        fg,
    );
    w
}

/// The total width of the ref labels of a commit, with the gaps.
fn refs_w(painter: &egui::Painter, refs: &[gitree_core::git::RefLabel]) -> f32 {
    refs.iter()
        .map(|r| chip_w(painter, &r.name) + CHIP_GAP)
        .sum()
}

fn date(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

pub fn show(ui: &mut egui::Ui, snap: &RepoSnapshot, st: ViewState<'_>) {
    let n = snap.commits.len();
    if n == 0 {
        ui.centered_and_justified(|ui| ui.label("No commits"));
        return;
    }

    let sel_mask: u64 = st.selected_wts.iter().fold(0, |m, &i| m | (1 << i));
    let wt_strip_w = st.selected_wts.len() as f32 * WT_COL_W + COL_GAP;
    let graph_w = (snap.graph.max_lanes.min(40) as f32) * LANE_W + COL_GAP;
    // The ref column is as wide as the widest labels of a commit, so that the graph does not move
    // when the user scrolls.
    let refs_col_w = {
        let painter = ui.painter();
        let widest = snap
            .commits
            .iter()
            .filter(|c| !c.refs.is_empty())
            .map(|c| refs_w(painter, &c.refs))
            .fold(0.0, f32::max);
        widest.min(REFS_MAX_W) + COL_GAP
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

            let dimmed = st.dim_outside_selection && sel_mask != 0 && c.wt_mask & sel_mask == 0;
            let alpha = if dimmed { 0.3 } else { 1.0 };
            let (top, bottom, cy) = (rect.top(), rect.bottom(), rect.center().y);

            // --- Worktree strip: one column for each selected worktree
            let mut x = rect.left();
            for &wi in st.selected_wts {
                let color = wt_color(wi);
                let cx = x + WT_COL_W / 2.0;
                if c.wt_mask & (1 << wi) != 0 {
                    let is_head = c.heads_of.contains(&wi);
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

            // --- Ref labels: branches (local and remote) and tags, right-aligned on the graph
            let refs_x0 = rect.left() + wt_strip_w;
            let gx = refs_x0 + refs_col_w;
            let refs_right = gx - COL_GAP;
            if !c.refs.is_empty() {
                let refs_painter = painter
                    .with_clip_rect(Rect::from_x_y_ranges(refs_x0..=refs_right, top..=bottom));
                let mut rx = refs_right - refs_w(&refs_painter, &c.refs) + CHIP_GAP;
                for r in &c.refs {
                    let (bg, fg) = ref_colors(&r.kind);
                    rx += chip(
                        &refs_painter,
                        rx,
                        cy,
                        &r.name,
                        bg.gamma_multiply(alpha),
                        fg.gamma_multiply(alpha),
                    ) + CHIP_GAP;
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
            for &wi in &c.heads_of {
                if sel_mask & (1 << wi) != 0 {
                    painter.circle_stroke(node, NODE_R + 3.0, Stroke::new(1.5, wt_color(wi)));
                }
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

            // Worktree labels (HEAD), before the message
            let mut tx = text_x0;
            let msg_painter =
                painter.with_clip_rect(Rect::from_x_y_ranges(text_x0..=msg_right, top..=bottom));
            for &wi in &c.heads_of {
                let wt = &snap.worktrees[wi];
                tx += chip(
                    &msg_painter,
                    tx,
                    cy,
                    &wt.name,
                    wt_color(wi).gamma_multiply(alpha),
                    Color32::BLACK,
                ) + CHIP_GAP;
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
