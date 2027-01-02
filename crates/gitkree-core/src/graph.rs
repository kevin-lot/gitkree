//! Calculates the lanes (columns) of the commit graph. The main branch stays in lane 0.
//! The UI only reads them: they are calculated one time for each load.

use std::collections::HashSet;
use std::hash::BuildHasher;
use std::iter;
use std::slice;

use git2::Oid;

use crate::positions::LaneIndex;
use crate::positions::RowIndex;

/// The lane of the main branch.
const MAIN_LANE: LaneIndex = LaneIndex::new(0);

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub max_lanes: usize,
    pub rows: Vec<Row>,
}

/// A commit of the history, and its parents.
#[derive(Clone, Copy, Debug)]
pub struct Node<'commit> {
    pub oid: Oid,
    pub parents: &'commit [Oid],
}

#[derive(Clone, Debug, Default)]
pub struct Row {
    /// A line comes from the top into the lane of the node (a child waits for it).
    pub has_top: bool,
    /// Other lanes that go from the top to the node (end of a merged branch).
    pub incoming: Vec<LaneIndex>,
    /// Lane of the commit node.
    pub lane: LaneIndex,
    /// Lanes of the edges that go down to the parents.
    pub outgoing: Vec<LaneIndex>,
    /// Lanes that cross the row and do not touch the node.
    pub passing: Vec<LaneIndex>,
}

/// What the bottom of a lane waits for.
#[derive(Clone, Copy)]
struct Waiting {
    /// The edge of a different commit can join the lane.
    is_shared: bool,
    parent: Oid,
}

/// The mask of the edge from a commit to its parent number `rank`: only the first one keeps the bits of
/// `first_parent`.
#[must_use = "it only calculates a value"]
pub const fn edge_mask(
    mask: u64,
    rank: usize,
    first_parent: u64,
) -> u64 {
    if rank == 0 {
        return mask;
    }
    return mask & !first_parent;
}

/// Gives, for each row, the masks of the lanes at its top. An edge has the mask of its child, or of
/// the lane that it joins: the line of the main branch, whose mask is empty, keeps its color.
#[must_use = "it only calculates a value"]
pub fn lane_masks(
    rows: &[Row],
    masks: &[u64],
    first_parent: u64,
) -> Vec<Vec<u64>> {
    // None: no line is in the lane
    let mut lanes: Vec<Option<u64>> = Vec::new();
    let mut tops = Vec::with_capacity(rows.len());
    for (position, row) in rows.iter().enumerate() {
        tops.push(lanes.iter().map(|lane| return lane.unwrap_or(0)).collect());
        for &ended in iter::once(&row.lane).chain(&row.incoming) {
            match lanes.get_mut(ended.get()) {
                None => {}
                Some(lane) => {
                    *lane = None;
                }
            }
        }
        let mask = masks.get(position).copied().unwrap_or(0);
        for (rank, &started) in row.outgoing.iter().enumerate() {
            if lanes.len() <= started.get() {
                lanes.resize(started.get().saturating_add(1), None);
            }
            match lanes.get_mut(started.get()) {
                None => {}
                Some(lane) => {
                    let edge = edge_mask(mask, rank, first_parent);
                    *lane.get_or_insert(edge) |= edge & first_parent;
                }
            }
        }
        while matches!(lanes.last(), Some(None)) {
            lanes.pop();
        }
    }
    return tops;
}

/// Gives a row for each of the `uncommitted` changes, then a row for each commit.
/// Only the commits of `main` are in lane 0. An empty `main` keeps no lane.
pub fn layout<'commit, I, S>(
    uncommitted: &[Oid],
    main: &HashSet<Oid, S>,
    commits: I,
) -> Layout
where
    I: Iterator<Item = Node<'commit>>,
    S: BuildHasher,
{
    // The first lane that a branch other than the main branch can take
    let first_free = LaneIndex::new(usize::from(!main.is_empty()));
    let mut lanes: Vec<Option<Waiting>> = vec![None; first_free.get()];
    let mut rows = Vec::new();
    let mut max_lanes = 0;

    let all_rows = uncommitted
        .iter()
        .map(|head| return (None, slice::from_ref(head)))
        .chain(commits.map(|commit| return (Some(commit.oid), commit.parents)));
    for (oid, parents) in all_rows {
        let matching = lanes_where(&lanes, |waiting| {
            return waiting.is_some_and(|found| return oid == Some(found.parent));
        });
        let is_main = oid.is_some_and(|found| return main.contains(&found));
        let (lane, has_top) = match (is_main, matching.first()) {
            (true, _) => (MAIN_LANE, matching.contains(&MAIN_LANE)),
            (false, None) => (free_slot(&mut lanes, first_free), false),
            (false, Some(&first)) => (first, true),
        };
        let incoming: Vec<LaneIndex> = matching.iter().copied().filter(|&other| return other != lane).collect();
        set_lane(&mut lanes, lane, None);
        for &merged in &incoming {
            set_lane(&mut lanes, merged, None);
        }

        let passing = lanes_where(&lanes, |waiting| {
            return waiting.is_some();
        });
        let outgoing: Vec<LaneIndex> = parents
            .iter()
            .enumerate()
            .map(|(rank, &parent)| {
                let waiting = Waiting {
                    is_shared: oid.is_some(),
                    parent,
                };
                // The main branch goes straight down, also when another lane waits for its parent
                if is_main && rank == 0 && main.contains(&parent) {
                    set_lane(&mut lanes, MAIN_LANE, Some(waiting));
                    return MAIN_LANE;
                }
                return parent_lane(
                    &mut lanes,
                    lane,
                    rank == 0,
                    waiting,
                    first_free,
                );
            })
            .collect();

        let widest = iter::once(lane)
            .chain(incoming.iter().copied())
            .chain(outgoing.iter().copied())
            .chain(passing.iter().copied())
            .max()
            .unwrap_or_default();
        max_lanes = max_lanes.max(widest.get().saturating_add(1));

        rows.push(Row {
            has_top,
            incoming,
            lane,
            outgoing,
            passing,
        });

        while lanes.len() > first_free.get() && matches!(lanes.last(), Some(None)) {
            lanes.pop();
        }
    }

    return Layout { max_lanes, rows };
}

/// The row where the line from `start` to its first parent ends: the row of the parent. Gives the
/// number of rows when the line has no end.
#[must_use = "it only calculates a value"]
pub fn line_end(
    rows: &[Row],
    start: RowIndex,
) -> RowIndex {
    let lane = match rows.get(start.get()).and_then(|row| return row.outgoing.first()) {
        None => return start,
        Some(&lane) => lane,
    };
    let end = rows
        .iter()
        .enumerate()
        .skip(start.get().saturating_add(1))
        .find(|(_, row)| return row.lane == lane || row.incoming.contains(&lane))
        .map_or(rows.len(), |(position, _)| {
            return position;
        });
    return RowIndex::new(end);
}

/// The first empty lane from `first_free`, or a new lane.
fn free_slot(
    lanes: &mut Vec<Option<Waiting>>,
    first_free: LaneIndex,
) -> LaneIndex {
    let empty = lanes
        .iter()
        .enumerate()
        .skip(first_free.get())
        .find(|(_, waiting)| return waiting.is_none())
        .map(|(slot, _)| return LaneIndex::new(slot));
    match empty {
        None => {
            let slot = LaneIndex::new(lanes.len());
            lanes.push(None);
            return slot;
        }
        Some(slot) => return slot,
    }
}

/// The positions of the lanes that match `keep`.
fn lanes_where<F>(
    lanes: &[Option<Waiting>],
    keep: F,
) -> Vec<LaneIndex>
where
    F: Fn(Option<Waiting>) -> bool,
{
    return lanes
        .iter()
        .enumerate()
        .filter(|(_, waiting)| return keep(**waiting))
        .map(|(position, _)| return LaneIndex::new(position))
        .collect();
}

/// Gives the lane that goes down to a parent. `lane` is the lane of the commit. A new lane starts at
/// `first_free` or after.
fn parent_lane(
    lanes: &mut Vec<Option<Waiting>>,
    lane: LaneIndex,
    is_first: bool,
    next: Waiting,
    first_free: LaneIndex,
) -> LaneIndex {
    // Another lane waits for the parent: join that lane
    match lanes.iter().position(|waiting| {
        return waiting.is_some_and(|found| return found.is_shared && found.parent == next.parent);
    }) {
        None => {}
        Some(existing) => return LaneIndex::new(existing),
    }
    // First parent: the branch continues straight down
    if is_first && lanes.get(lane.get()).is_some_and(Option::is_none) {
        set_lane(lanes, lane, Some(next));
        return lane;
    }
    let slot = free_slot(lanes, first_free);
    set_lane(lanes, slot, Some(next));
    return slot;
}

fn set_lane(
    lanes: &mut [Option<Waiting>],
    lane: LaneIndex,
    waiting: Option<Waiting>,
) {
    match lanes.get_mut(lane.get()) {
        None => {}
        Some(slot) => {
            *slot = waiting;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lane_masks_add_the_bit_of_the_first_parent_to_a_joined_lane() {
        // The commits of the lanes 0 and 1 have the same parent: the second line joins the lane 0
        let start = |lane: usize| {
            return Row {
                lane: LaneIndex::new(lane),
                outgoing: lanes([0]),
                ..Row::default()
            };
        };
        let rows = [start(0), start(1), Row::default()];
        let tops = lane_masks(&rows, &[0b001, 0b110, 0], 0b100);
        assert_eq!(tops[1], [0b001]);
        assert_eq!(tops[2], [0b101], "the color stays");
    }

    #[test]
    fn lane_masks_keep_a_bit_for_the_first_parent_only() {
        // A merge in lane 0: its second parent is in lane 1
        let rows = [
            Row {
                outgoing: lanes([0, 1]),
                ..Row::default()
            },
            Row::default(),
        ];
        let tops = lane_masks(&rows, &[0b11, 0], 0b10);
        assert_eq!(tops[1], [0b11, 0b01]);
    }

    #[test]
    fn lane_masks_keep_all_the_lanes() {
        // The view cuts the lanes, but it draws a part of the curves that come from the last ones
        let rows = [
            Row {
                outgoing: lanes([0, 99]),
                ..Row::default()
            },
            Row {
                incoming: lanes([99]),
                ..Row::default()
            },
        ];
        let tops = lane_masks(&rows, &[0b1, 0b1], 0);
        assert_eq!(tops[1].get(99), Some(&0b1));
    }

    #[test]
    fn lane_masks_keep_the_main_line_gray_when_a_branch_joins_it() {
        // The branch has a commit on the parent of the tip of main
        let (tip, branch, parent) = (oid(1), oid(2), oid(3));
        let data = [
            (tip, vec![parent]),
            (branch, vec![parent]),
            (parent, vec![]),
        ];
        let graph = layout(
            &[],
            &HashSet::from([tip, parent]),
            data.iter().map(|(id, parents)| return Node { oid: *id, parents }),
        );
        assert_eq!(
            graph.rows[1].outgoing,
            lanes([0]),
            "the branch joins the main lane"
        );
        let tops = lane_masks(&graph.rows, &[0, 0b1, 0], 0);
        assert_eq!(tops[2], [0], "the main lane stays gray");
    }

    #[test]
    fn lane_masks_keep_the_mask_of_the_first_edge_of_a_lane() {
        // 1 and 2 are two branches on 3, and 3 is on 4
        let (first, second, fork, root) = (oid(1), oid(2), oid(3), oid(4));
        let data = [
            (first, vec![fork]),
            (second, vec![fork]),
            (fork, vec![root]),
            (root, vec![]),
        ];
        let graph = layout(
            &[],
            &HashSet::new(),
            data.iter().map(|(id, parents)| return Node { oid: *id, parents }),
        );
        let tops = lane_masks(
            &graph.rows,
            &[0b01, 0b10, 0b11, 0b11],
            0,
        );
        // The second branch joins lane 0 at its row: the lane keeps the mask of the first branch, down
        // to the fork, whose line has its own mask
        assert_eq!(
            tops,
            [
                vec![],
                vec![0b01],
                vec![0b01],
                vec![0b11]
            ]
        );
    }

    #[test]
    fn lane_masks_of_a_passing_lane_do_not_come_from_the_commit_of_the_row() {
        let (first, second, first_root, second_root) = (oid(1), oid(2), oid(3), oid(4));
        let data = [
            (first, vec![first_root]),
            (second, vec![second_root]),
            (first_root, vec![]),
            (second_root, vec![]),
        ];
        let graph = layout(
            &[],
            &HashSet::new(),
            data.iter().map(|(id, parents)| return Node { oid: *id, parents }),
        );
        let tops = lane_masks(&graph.rows, &[0b1, 0, 0b1, 0], 0);
        assert_eq!(graph.rows[1].passing, lanes([0]));
        // The lane of the second branch has an empty mask: it is gray
        assert_eq!(
            tops,
            [
                vec![],
                vec![0b1],
                vec![0b1, 0],
                vec![0, 0]
            ]
        );
    }

    fn lanes<const N: usize>(positions: [usize; N]) -> Vec<LaneIndex> {
        return positions.map(LaneIndex::new).to_vec();
    }

    #[test]
    fn line_end_is_the_row_of_the_last_commit() {
        // Two worktrees have changes on the same commit, and a branch starts from it
        let (branch, head) = (oid(1), oid(2));
        let data = [(branch, vec![head]), (head, vec![])];
        let graph = layout(
            &[head, head, oid(3)],
            &HashSet::new(),
            data.iter().map(|(id, parents)| return Node { oid: *id, parents }),
        );
        let found: Vec<_> = graph.rows.iter().map(|row| return row.lane).collect();
        // No edge joins the lanes of the changes
        assert_eq!(found, lanes([0, 1, 2, 3, 0]));
        assert_eq!(graph.rows[3].outgoing, lanes([3]));
        assert_eq!(graph.rows[4].incoming, lanes([1, 3]));
        let end = |row: usize| return line_end(&graph.rows, RowIndex::new(row)).get();
        assert_eq!([0, 1].map(end), [4, 4]);
        assert_eq!(end(2), 5, "the commit is not loaded");
    }

    #[test]
    fn linear_history_stays_in_one_lane() {
        let (newest, middle, oldest) = (oid(1), oid(2), oid(3));
        let data = [
            (newest, vec![middle]),
            (middle, vec![oldest]),
            (oldest, vec![]),
        ];
        let graph = layout(
            &[],
            &HashSet::new(),
            data.iter().map(|(id, parents)| return Node { oid: *id, parents }),
        );
        assert_eq!(graph.max_lanes, 1);
        assert!(graph.rows.iter().all(|row| return row.lane == MAIN_LANE));
    }

    #[test]
    fn main_branch_stays_in_lane_0() {
        // A feature branch is newer than main, and main has a merge of another side
        let (feature, tip, merge, side, base, root) = (
            oid(1),
            oid(2),
            oid(3),
            oid(4),
            oid(5),
            oid(6),
        );
        let data = [
            (feature, vec![tip]),
            (tip, vec![merge]),
            (merge, vec![base, side]),
            (side, vec![base]),
            (base, vec![root]),
            (root, vec![]),
        ];
        let main = HashSet::from([tip, merge, base, root]);
        let graph = layout(
            &[feature],
            &main,
            data.iter().map(|(id, parents)| return Node { oid: *id, parents }),
        );
        let found: Vec<_> = graph.rows.iter().map(|row| return row.lane).collect();
        // The changes of the feature, the feature and the side are not in lane 0
        assert_eq!(found, lanes([1, 1, 0, 0, 1, 0, 0]));
        assert_eq!(
            graph.rows[2].incoming,
            lanes([1]),
            "the feature joins main at its tip"
        );
        assert!(
            !graph.rows[2].has_top,
            "nothing is above the tip of main"
        );
        assert!(graph.rows[3].has_top);
        // As before, the side joins lane 0, which waits for the base
        assert_eq!(graph.rows[4].outgoing, lanes([0]));
        assert_eq!(graph.max_lanes, 2);
    }

    #[test]
    fn main_branch_stays_straight_when_a_branch_waits_for_its_parent() {
        // The branch is newer than main and starts from the parent of the tip of main
        let (branch, tip, parent) = (oid(1), oid(2), oid(3));
        let data = [
            (branch, vec![parent]),
            (tip, vec![parent]),
            (parent, vec![]),
        ];
        let main = HashSet::from([tip, parent]);
        let graph = layout(
            &[],
            &main,
            data.iter().map(|(id, parents)| return Node { oid: *id, parents }),
        );
        let found: Vec<_> = graph.rows.iter().map(|row| return row.lane).collect();
        assert_eq!(found, lanes([1, 0, 0]));
        assert_eq!(graph.rows[1].outgoing, lanes([0]));
        assert_eq!(graph.rows[2].incoming, lanes([1]));
    }

    #[test]
    fn merge_opens_and_closes_a_lane() {
        // The root is the parent of the two sides
        let (merge, first, second, root) = (oid(1), oid(2), oid(3), oid(4));
        let data = [
            (merge, vec![first, second]),
            (first, vec![root]),
            (second, vec![root]),
            (root, vec![]),
        ];
        let graph = layout(
            &[],
            &HashSet::new(),
            data.iter().map(|(id, parents)| return Node { oid: *id, parents }),
        );
        assert_eq!(graph.max_lanes, 2);
        assert_eq!(graph.rows[0].outgoing, lanes([0, 1]));
        assert_eq!(graph.rows[2].lane, LaneIndex::new(1));
        // The second side joins lane 0, which waits for the root
        assert_eq!(graph.rows[2].outgoing, lanes([0]));
        assert_eq!(graph.rows[3].lane, MAIN_LANE);
    }

    fn oid(byte: u8) -> Oid {
        return Oid::from_bytes(&[byte; 20]).unwrap();
    }
}
