//! Calculates the "lanes" (columns) of the commit graph.
//!
//! Input: the last commits of the worktrees with uncommitted changes, then the commits in
//! topological order (children before parents).
//! Output: for each row, the lane of the commit and the segments to draw.
//! Calculated one time for each load. The UI only reads it.

use std::iter;
use std::slice;

use git2::Oid;

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub max_lanes: usize,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, Default)]
pub struct Row {
    /// A line comes from the top into the lane of the node (a child waits for it).
    pub has_top: bool,
    /// Other lanes that go from the top to the node (end of a merged branch).
    pub incoming: Vec<usize>,
    /// Lane of the commit node.
    pub lane: usize,
    /// Lanes of the edges that go down to the parents.
    pub outgoing: Vec<usize>,
    /// Lanes that cross the row and do not touch the node.
    pub passing: Vec<usize>,
}

/// What the bottom of a lane waits for.
#[derive(Clone, Copy)]
struct Waiting {
    /// The edge of a different commit can join the lane.
    is_shared: bool,
    parent: Oid,
}

/// Gives, for each row, the masks of the lanes at its top: the union of the masks of the commits
/// that the lane comes from.
///
/// `masks` has one mask for each row. The lane of an edge to a parent has the mask of the child.
#[must_use]
pub fn lane_masks(rows: &[Row], masks: &[u64]) -> Vec<Vec<u64>> {
    let mut lanes: Vec<u64> = Vec::new();
    let mut tops = Vec::with_capacity(rows.len());
    for (position, row) in rows.iter().enumerate() {
        tops.push(lanes.clone());
        for &ended in iter::once(&row.lane).chain(&row.incoming) {
            match lanes.get_mut(ended) {
                None => {}
                Some(lane) => {
                    *lane = 0;
                }
            }
        }
        let mask = masks.get(position).copied().unwrap_or(0);
        for &started in &row.outgoing {
            if lanes.len() <= started {
                lanes.resize(started.saturating_add(1), 0);
            }
            match lanes.get_mut(started) {
                None => {}
                Some(lane) => {
                    *lane |= mask;
                }
            }
        }
        while matches!(lanes.last(), Some(0)) {
            lanes.pop();
        }
    }
    return tops;
}

/// Gives a row for each of the `uncommitted` changes, then a row for each commit. `uncommitted` has the
/// last commit of each worktree with changes: no edge of the history joins its lane.
pub fn layout<'commit, I>(uncommitted: &[Oid], commits: I) -> Layout
where
    I: Iterator<Item = (Oid, &'commit [Oid])>,
{
    let mut lanes: Vec<Option<Waiting>> = Vec::new();
    let mut rows = Vec::new();
    let mut max_lanes = 0;

    let all_rows = uncommitted
        .iter()
        .map(|head| return (None, slice::from_ref(head)))
        .chain(commits.map(|(oid, parents)| return (Some(oid), parents)));
    for (oid, parents) in all_rows {
        let matching = lanes_where(&lanes, |waiting| {
            return waiting.is_some_and(|found| return oid == Some(found.parent));
        });
        let (lane, has_top) = match matching.first() {
            None => (free_slot(&mut lanes), false),
            Some(&first) => (first, true),
        };
        let incoming: Vec<usize> = matching.iter().skip(1).copied().collect();
        set_lane(&mut lanes, lane, None);
        for &merged in &incoming {
            set_lane(&mut lanes, merged, None);
        }

        let passing = lanes_where(&lanes, |waiting| return waiting.is_some());
        let outgoing: Vec<usize> = parents
            .iter()
            .enumerate()
            .map(|(rank, &parent)| {
                let waiting = Waiting {
                    is_shared: oid.is_some(),
                    parent,
                };
                return parent_lane(&mut lanes, lane, rank == 0, waiting);
            })
            .collect();

        let widest = iter::once(lane)
            .chain(incoming.iter().copied())
            .chain(outgoing.iter().copied())
            .chain(passing.iter().copied())
            .max()
            .unwrap_or(0);
        max_lanes = max_lanes.max(widest.saturating_add(1));

        rows.push(Row {
            has_top,
            incoming,
            lane,
            outgoing,
            passing,
        });

        while matches!(lanes.last(), Some(None)) {
            lanes.pop();
        }
    }

    return Layout { max_lanes, rows };
}

/// The row where the line from `start` to its first parent ends: the row of the parent. Gives the
/// number of rows when the line has no end.
#[must_use]
pub fn line_end(rows: &[Row], start: usize) -> usize {
    let lane = match rows.get(start).and_then(|row| return row.outgoing.first()) {
        None => return start,
        Some(&lane) => lane,
    };
    return rows
        .iter()
        .enumerate()
        .skip(start.saturating_add(1))
        .find(|(_, row)| return row.lane == lane || row.incoming.contains(&lane))
        .map_or(rows.len(), |(position, _)| return position);
}

fn free_slot(lanes: &mut Vec<Option<Waiting>>) -> usize {
    match lanes.iter().position(Option::is_none) {
        None => {
            let slot = lanes.len();
            lanes.push(None);
            return slot;
        }
        Some(slot) => return slot,
    }
}

/// The positions of the lanes that match `keep`.
fn lanes_where<F>(lanes: &[Option<Waiting>], keep: F) -> Vec<usize>
where
    F: Fn(Option<Waiting>) -> bool,
{
    return lanes
        .iter()
        .enumerate()
        .filter(|(_, waiting)| return keep(**waiting))
        .map(|(position, _)| return position)
        .collect();
}

/// Gives the lane that goes down to a parent. `lane` is the lane of the commit.
fn parent_lane(
    lanes: &mut Vec<Option<Waiting>>,
    lane: usize,
    is_first: bool,
    next: Waiting,
) -> usize {
    // Another lane waits for the parent: join that lane
    match lanes.iter().position(|waiting| {
        return waiting.is_some_and(|found| return found.is_shared && found.parent == next.parent);
    }) {
        None => {}
        Some(existing) => return existing,
    }
    // First parent: the branch continues straight down
    if is_first && lanes.get(lane).is_some_and(Option::is_none) {
        set_lane(lanes, lane, Some(next));
        return lane;
    }
    let slot = free_slot(lanes);
    set_lane(lanes, slot, Some(next));
    return slot;
}

fn set_lane(lanes: &mut [Option<Waiting>], lane: usize, waiting: Option<Waiting>) {
    match lanes.get_mut(lane) {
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
    fn lane_masks_follow_the_children_of_each_edge() {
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
            data.iter()
                .map(|(id, parents)| return (*id, parents.as_slice())),
        );
        let tops = lane_masks(&graph.rows, &[0b01, 0b10, 0b11, 0b11]);
        // The second branch joins lane 0 at its row: the lane has the two masks only below it
        assert_eq!(tops, [vec![], vec![0b01], vec![0b11], vec![0b11]]);
    }

    #[test]
    fn lane_masks_keep_all_the_lanes() {
        // The view cuts the lanes, but it draws a part of the curves that come from the last ones
        let rows = [
            Row {
                outgoing: vec![0, 99],
                ..Row::default()
            },
            Row {
                incoming: vec![99],
                ..Row::default()
            },
        ];
        let tops = lane_masks(&rows, &[0b1, 0b1]);
        assert_eq!(tops[1].get(99), Some(&0b1));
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
            data.iter()
                .map(|(id, parents)| return (*id, parents.as_slice())),
        );
        let tops = lane_masks(&graph.rows, &[0b1, 0, 0b1, 0]);
        assert_eq!(graph.rows[1].passing, [0]);
        // The lane of the second branch has no mask: it is not in the list
        assert_eq!(tops, [vec![], vec![0b1], vec![0b1], vec![]]);
    }

    #[test]
    fn line_end_is_the_row_of_the_last_commit() {
        // Two worktrees have changes on the same commit, and a branch starts from it
        let (branch, head) = (oid(1), oid(2));
        let data = [(branch, vec![head]), (head, vec![])];
        let graph = layout(
            &[head, head, oid(3)],
            data.iter()
                .map(|(id, parents)| return (*id, parents.as_slice())),
        );
        let lanes: Vec<_> = graph.rows.iter().map(|row| return row.lane).collect();
        // No edge joins the lanes of the changes
        assert_eq!(lanes, [0, 1, 2, 3, 0]);
        assert_eq!(graph.rows[3].outgoing, [3]);
        assert_eq!(graph.rows[4].incoming, [1, 3]);
        assert_eq!([0, 1].map(|row| return line_end(&graph.rows, row)), [4, 4]);
        assert_eq!(line_end(&graph.rows, 2), 5, "the commit is not loaded");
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
            data.iter()
                .map(|(id, parents)| return (*id, parents.as_slice())),
        );
        assert_eq!(graph.max_lanes, 1);
        assert!(graph.rows.iter().all(|row| return row.lane == 0));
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
            data.iter()
                .map(|(id, parents)| return (*id, parents.as_slice())),
        );
        assert_eq!(graph.max_lanes, 2);
        assert_eq!(graph.rows[0].outgoing, vec![0, 1]);
        assert_eq!(graph.rows[2].lane, 1);
        // The second side joins lane 0, which waits for the root
        assert_eq!(graph.rows[2].outgoing, vec![0]);
        assert_eq!(graph.rows[3].lane, 0);
    }

    fn oid(byte: u8) -> Oid {
        return Oid::from_bytes(&[byte; 20]).unwrap();
    }
}
