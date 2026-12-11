//! Main view: virtualized history with a hand-drawn graph
//! and the worktree strip: one column for each selected worktree.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
    epaint::CubicBezierShape,
};
use git2::Oid;

use gitree_core::git::{RefKind, RefLabel, RepoSnapshot};

pub const ROW_H: f32 = 30.0;
const LANE_W: f32 = 18.0;
const WT_COL_W: f32 = 14.0;
const NODE_R: f32 = 5.0;
/// The space between the columns of a row.
const COL_GAP: f32 = 16.0;
/// The maximum width of the branch column. A wider label is clipped on the left.
const BRANCHES_MAX_W: f32 = 260.0;
/// The offset of each card behind a stack of branch labels.
const STACK_OFFSET: f32 = 3.0;
/// The number of cards that a stack shows behind its top label.
const STACK_CARDS: usize = 2;
const BADGE_FONT: f32 = 10.0;
const BADGE_H: f32 = 14.0;
const BADGE_PAD: f32 = 4.0;
const BADGE_BG: Color32 = Color32::from_rgb(0xd0, 0x4a, 0x4a);
/// The padding around the labels of a column.
const POPUP_PAD: f32 = 6.0;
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

/// Worktree colors (left strip, HEAD rings)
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

/// The text of the badge of a stack: the number of labels behind the top label.
fn badge_text(refs: &[&RefLabel]) -> Option<String> {
    match refs.len() {
        0 | 1 => None,
        n => Some(format!("+{}", n - 1)),
    }
}

/// The width of a badge.
fn badge_w(painter: &egui::Painter, text: &str) -> f32 {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::proportional(BADGE_FONT),
        Color32::WHITE,
    );
    (galley.size().x + 2.0 * BADGE_PAD).max(BADGE_H)
}

/// The width of a stack of labels: the cards, the top label and the half of the badge that goes
/// out on the right.
fn stack_w(painter: &egui::Painter, refs: &[&RefLabel]) -> f32 {
    let cards = (refs.len() - 1).min(STACK_CARDS);
    let badge = badge_text(refs).map_or(0.0, |t| badge_w(painter, &t) / 2.0);
    chip_w(painter, &refs[0].name) + cards as f32 * STACK_OFFSET + badge
}

/// Draws the labels as one stack that starts at `x`: the cards behind, the top label, and a
/// badge "+N" on its top right corner.
fn draw_stack(painter: &egui::Painter, x: f32, cy: f32, refs: &[&RefLabel], alpha: f32) {
    let w = chip_w(painter, &refs[0].name);
    let cards = (refs.len() - 1).min(STACK_CARDS);
    let top_x = x + cards as f32 * STACK_OFFSET;
    // The cards behind the label, from the back to the front
    for k in (1..=cards).rev() {
        let off = k as f32 * STACK_OFFSET;
        let r = Rect::from_min_size(
            Pos2::new(top_x - off, cy - CHIP_H / 2.0 - off),
            Vec2::new(w, CHIP_H),
        );
        let (card_bg, _) = ref_colors(&refs[k].kind);
        painter.rect_filled(
            r,
            CornerRadius::same(4),
            card_bg.gamma_multiply(0.6 * alpha),
        );
    }
    let (bg, fg) = ref_colors(&refs[0].kind);
    chip(
        painter,
        top_x,
        cy,
        &refs[0].name,
        bg.gamma_multiply(alpha),
        fg.gamma_multiply(alpha),
    );
    if let Some(text) = badge_text(refs) {
        let center = Pos2::new(top_x + w, cy - CHIP_H / 2.0 + 2.0);
        let r = Rect::from_center_size(center, Vec2::new(badge_w(painter, &text), BADGE_H));
        painter.rect_filled(r, CornerRadius::same(7), BADGE_BG.gamma_multiply(alpha));
        painter.text(
            center,
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(BADGE_FONT),
            Color32::WHITE.gamma_multiply(alpha),
        );
    }
}

/// Where a column of labels goes: its left edge, or its right edge.
enum Anchor {
    Left(f32),
    Right(f32),
}

/// Draws all the labels in a column, on a popup over the next rows. The first label is at `cy`.
fn draw_column(
    painter: &egui::Painter,
    anchor: Anchor,
    cy: f32,
    refs: &[&RefLabel],
    fill: Color32,
    stroke: Stroke,
) {
    let widths: Vec<f32> = refs.iter().map(|r| chip_w(painter, &r.name)).collect();
    let w = widths.iter().copied().fold(0.0, f32::max);
    let h = refs.len() as f32 * (CHIP_H + CHIP_GAP) - CHIP_GAP;
    let left = match anchor {
        Anchor::Left(x) => x,
        Anchor::Right(x) => x - w,
    };
    let back = Rect::from_min_size(
        Pos2::new(left - POPUP_PAD, cy - CHIP_H / 2.0 - POPUP_PAD),
        Vec2::new(w + 2.0 * POPUP_PAD, h + 2.0 * POPUP_PAD),
    );
    painter.rect(
        back,
        CornerRadius::same(6),
        fill,
        stroke,
        StrokeKind::Outside,
    );
    for (k, (r, rw)) in refs.iter().zip(&widths).enumerate() {
        let x = match anchor {
            Anchor::Left(x) => x,
            Anchor::Right(x) => x - rw,
        };
        let (bg, fg) = ref_colors(&r.kind);
        chip(
            painter,
            x,
            cy + k as f32 * (CHIP_H + CHIP_GAP),
            &r.name,
            bg,
            fg,
        );
    }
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
    // The branch column is as wide as the widest stack, so that the graph does not move when the
    // user scrolls.
    let branches_col_w = {
        let painter = ui.painter();
        let widest = snap
            .commits
            .iter()
            .filter(|c| !c.refs.is_empty())
            .map(|c| split_refs(&c.refs).0)
            .filter(|b| !b.is_empty())
            .map(|b| stack_w(painter, &b))
            .fold(0.0, f32::max);
        widest.min(BRANCHES_MAX_W) + COL_GAP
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

            // --- Branch labels (local and remote), on the left of the graph: one stack, or all
            // of them side by side when the mouse is on the row
            let branches_x0 = rect.left() + wt_strip_w;
            let gx = branches_x0 + branches_col_w;
            let branches_right = gx - COL_GAP;
            let (branches, tags) = split_refs(&c.refs);
            if branches.len() > 1 && resp.hovered() {
                let anchor = Anchor::Right(branches_right);
                draw_column(&popup, anchor, cy, &branches, popup_fill, popup_stroke);
            } else if !branches.is_empty() {
                let stack_painter = painter.with_clip_rect(Rect::from_x_y_ranges(
                    branches_x0..=branches_right,
                    top..=bottom,
                ));
                let x = branches_right - stack_w(&stack_painter, &branches);
                draw_stack(&stack_painter, x, cy, &branches, alpha);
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

            // Tags, on the right of the graph, before the message: one stack, or all of them in a
            // column when the mouse is on the row
            let mut tx = text_x0;
            let msg_painter =
                painter.with_clip_rect(Rect::from_x_y_ranges(text_x0..=msg_right, top..=bottom));
            if tags.len() > 1 && resp.hovered() {
                draw_column(
                    &popup,
                    Anchor::Left(tx),
                    cy,
                    &tags,
                    popup_fill,
                    popup_stroke,
                );
            } else if !tags.is_empty() {
                draw_stack(&msg_painter, tx, cy, &tags, alpha);
            }
            if !tags.is_empty() {
                tx += stack_w(&msg_painter, &tags) + COL_GAP;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn r(name: &str, kind: RefKind) -> RefLabel {
        RefLabel {
            name: name.to_owned(),
            kind,
        }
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

    #[test]
    fn badge_text_counts_the_labels_behind_the_top_one() {
        let main = r("main", RefKind::LocalBranch);
        let remote = r("origin/main", RefKind::RemoteBranch);
        let other = r("origin/dev", RefKind::RemoteBranch);
        assert_eq!(badge_text(&[]), None);
        assert_eq!(badge_text(&[&main]), None);
        assert_eq!(badge_text(&[&main, &remote, &other]).as_deref(), Some("+2"));
    }
}
