//! Calculates the "lanes" (columns) of the commit graph.
//!
//! Input: the commits in topological order (children before parents).
//! Output: for each row, the lane of the commit and the segments to draw.
//! Calculated one time for each load. The UI only reads it.

use git2::Oid;

#[derive(Clone, Debug, Default)]
pub struct GraphLayout {
    pub max_lanes: usize,
    pub rows: Vec<RowGraph>,
}

#[derive(Clone, Debug, Default)]
pub struct RowGraph {
    /// A line comes from the top into the lane of the node (a child waits for it)
    pub has_top: bool,
    /// Other lanes that go from the top to the node (end of a merged branch)
    pub incoming: Vec<usize>,
    /// Lane of the commit node
    pub lane: usize,
    /// Lanes of the edges that go down to the parents
    pub outgoing: Vec<usize>,
    /// Lanes that cross the row and do not touch the node
    pub passing: Vec<usize>,
}

pub fn layout<'a>(commits: impl Iterator<Item = (Oid, &'a [Oid])>) -> GraphLayout {
    // lanes[i] = commit that the bottom of lane i waits for
    let mut lanes: Vec<Option<Oid>> = Vec::new();
    let mut rows = Vec::new();
    let mut max_lanes = 0;

    for (oid, parents) in commits {
        let matching: Vec<usize> = lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| **l == Some(oid))
            .map(|(i, _)| i)
            .collect();

        let (lane, has_top) = match matching.first() {
            None => (free_slot(&mut lanes), false),
            Some(&l) => (l, true),
        };
        let incoming: Vec<usize> = matching.iter().skip(1).copied().collect();
        lanes[lane] = None;
        for &l in &incoming {
            lanes[l] = None;
        }

        let passing: Vec<usize> = lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| l.is_some())
            .map(|(i, _)| i)
            .collect();

        let mut outgoing = Vec::with_capacity(parents.len());
        for (pi, p) in parents.iter().enumerate() {
            if let Some(existing) = lanes.iter().position(|l| *l == Some(*p)) {
                // Another lane waits for the parent: join that lane
                outgoing.push(existing);
            } else if pi == 0 && lanes[lane].is_none() {
                // First parent: the branch continues straight down
                lanes[lane] = Some(*p);
                outgoing.push(lane);
            } else {
                let slot = free_slot(&mut lanes);
                lanes[slot] = Some(*p);
                outgoing.push(slot);
            }
        }

        let widest = std::iter::once(lane)
            .chain(incoming.iter().copied())
            .chain(outgoing.iter().copied())
            .chain(passing.iter().copied())
            .max()
            .unwrap_or(0);
        max_lanes = max_lanes.max(widest + 1);

        rows.push(RowGraph {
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

    GraphLayout { max_lanes, rows }
}

fn free_slot(lanes: &mut Vec<Option<Oid>>) -> usize {
    match lanes.iter().position(Option::is_none) {
        None => {
            lanes.push(None);
            lanes.len() - 1
        }
        Some(i) => i,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_history_stays_in_one_lane() {
        let (a, b, c) = (oid(1), oid(2), oid(3));
        let data = [(a, vec![b]), (b, vec![c]), (c, vec![])];
        let g = layout(data.iter().map(|(o, p)| (*o, p.as_slice())));
        assert_eq!(g.max_lanes, 1);
        assert!(g.rows.iter().all(|r| r.lane == 0));
    }

    #[test]
    fn merge_opens_and_closes_a_lane() {
        // M merges A (first parent) and B. R is the parent of A and B
        let (m, a, b, r) = (oid(1), oid(2), oid(3), oid(4));
        let data = [(m, vec![a, b]), (a, vec![r]), (b, vec![r]), (r, vec![])];
        let g = layout(data.iter().map(|(o, p)| (*o, p.as_slice())));
        assert_eq!(g.max_lanes, 2);
        assert_eq!(g.rows[0].outgoing, vec![0, 1]);
        assert_eq!(g.rows[2].lane, 1);
        // B joins lane 0, which waits for R
        assert_eq!(g.rows[2].outgoing, vec![0]);
        assert_eq!(g.rows[3].lane, 0);
    }

    fn oid(n: u8) -> Oid {
        Oid::from_bytes(&[n; 20]).unwrap()
    }
}
