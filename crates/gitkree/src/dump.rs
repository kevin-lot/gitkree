//! The model of a repository as a text, for `gitkree --dump`.

use gitkree_core::positions::LaneIndex;
use std::fmt;
use std::fmt::Write as _;

use gitkree_core::git::CommitRow;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::graph::Row;
use gitkree_exit::OrError as _;

use crate::icons;

/// Gives the worktrees, the items and the graph of a repository.
pub(crate) fn text(snap: &RepoSnapshot) -> Result<String, fmt::Error> {
    let mut out = format!(
        "{} ({}) — git dir {}\n",
        snap.name, snap.path, snap.git_dir
    );
    for (position, worktree) in snap.worktrees.iter().enumerate() {
        writeln!(
            out,
            "  wt{position} {:<12} {:<20} changes={} {}",
            worktree.name,
            worktree.head_text().unwrap_or("-"),
            worktree.changes.count(),
            worktree.path
        )
        .or_error()?;
    }
    for item in &snap.items {
        let worktree = item
            .worktree
            .map_or_default(|position| format!(" wt{}", position.get()));
        let kind = icons::item_hint(item.kind);
        writeln!(out, "  {kind}: {}{worktree}", item.name).or_error()?;
    }
    for (uncommitted, row) in snap.uncommitted.iter().zip(&snap.graph.rows) {
        let lanes = lanes_text('o', row, snap.graph.max_lanes);
        writeln!(
            out,
            "  {lanes}  uncommitted changes of wt{}",
            uncommitted.worktree.get()
        )
        .or_error()?;
    }
    let commit_rows = snap.graph.rows.iter().skip(snap.uncommitted.len());
    for (commit, row) in snap.commits.iter().zip(commit_rows) {
        let lanes = lanes_text(
            node_symbol(commit),
            row,
            snap.graph.max_lanes,
        );
        let refs: Vec<&str> = commit.refs.iter().map(|label| return label.name.short()).collect();
        writeln!(
            out,
            "  {lanes}  {} mask={:03b} [{}] {}",
            commit.short,
            commit.wt_mask,
            refs.join(", "),
            commit.summary
        )
        .or_error()?;
    }
    return Ok(out);
}

/// One character for each lane: `node` is at the lane of the row.
fn lanes_text(
    node: char,
    row: &Row,
    max_lanes: usize,
) -> String {
    return (0..max_lanes)
        .map(LaneIndex::new)
        .map(|lane| {
            if lane == row.lane {
                return node;
            }
            if row.passing.contains(&lane) {
                return '|';
            }
            return ' ';
        })
        .collect();
}

/// `*` is a commit, `M` is a merge.
const fn node_symbol(commit: &CommitRow) -> char {
    if commit.parents.len() > 1 {
        return 'M';
    }
    return '*';
}

#[cfg(test)]
mod tests {
    use git2::Oid;
    use gitkree_core::people::Person;
    use gitkree_core::positions::LaneIndex;

    use super::*;
    use gitkree_core::git;

    fn commit(parents: usize) -> CommitRow {
        let zero = Oid::from_bytes(&[0; 20]).unwrap();
        return CommitRow {
            author: Person::default(),
            author_time: 0,
            co_authors: Vec::new(),
            committer: Person::default(),
            description: String::new(),
            message: String::new(),
            heads_of: Vec::new(),
            oid: zero,
            owner: None,
            parents: vec![zero; parents],
            refs: Vec::new(),
            short: git::short_id(zero),
            summary: String::new(),
            time: 0,
            wt_mask: 0,
        };
    }

    #[test]
    fn lanes_text_marks_the_commit_the_merge_and_the_passing_lanes() {
        let row = Row {
            lane: LaneIndex::new(1),
            passing: vec![LaneIndex::new(0), LaneIndex::new(3)],
            ..Row::default()
        };
        assert_eq!(
            lanes_text(node_symbol(&commit(1)), &row, 4),
            "|* |"
        );
        assert_eq!(
            lanes_text(node_symbol(&commit(2)), &row, 4),
            "|M |"
        );
    }
}
