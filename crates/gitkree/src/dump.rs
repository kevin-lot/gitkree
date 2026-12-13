//! The model of a repository as a text, for `gitkree --dump`.

use std::fmt::{self, Write as _};

use gitkree_core::git::{CommitRow, RepoSnapshot};
use gitkree_core::graph::Row;

use crate::icons;

/// Gives the worktrees, the items and the graph of a repository.
pub(crate) fn text(snap: &RepoSnapshot) -> Result<String, fmt::Error> {
    let mut out = format!(
        "{} ({}) — git dir {}\n",
        snap.name,
        snap.path.display(),
        snap.git_dir.display()
    );
    for (position, worktree) in snap.worktrees.iter().enumerate() {
        match writeln!(
            out,
            "  wt{position} {:<12} {:<20} dirty={} {}",
            worktree.name,
            worktree.branch.as_deref().unwrap_or("-"),
            worktree.dirty,
            worktree.path.display()
        ) {
            Err(error) => return Err(error),
            Ok(()) => {}
        }
    }
    for item in &snap.items {
        let worktree = item
            .worktree
            .map_or_default(|position| format!(" wt{position}"));
        let kind = icons::item_hint(item.kind);
        match writeln!(out, "  {kind}: {}{worktree}", item.name) {
            Err(error) => return Err(error),
            Ok(()) => {}
        }
    }
    for (commit, row) in snap.commits.iter().zip(&snap.graph.rows) {
        let lanes = lanes_text(commit, row, snap.graph.max_lanes);
        let refs: Vec<&str> = commit
            .refs
            .iter()
            .map(|label| return label.name.as_str())
            .collect();
        match writeln!(
            out,
            "  {lanes}  {} mask={:03b} [{}] {}",
            commit.short,
            commit.wt_mask,
            refs.join(", "),
            commit.summary
        ) {
            Err(error) => return Err(error),
            Ok(()) => {}
        }
    }
    return Ok(out);
}

/// One character for each lane: `*` is a commit, `M` is a merge.
fn lanes_text(commit: &CommitRow, row: &Row, max_lanes: usize) -> String {
    let node = if commit.parents.len() > 1 { 'M' } else { '*' };
    return (0..max_lanes)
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

#[cfg(test)]
mod tests {
    use git2::Oid;

    use super::*;

    fn commit(parents: usize) -> CommitRow {
        let zero = Oid::from_bytes(&[0; 20]).unwrap();
        return CommitRow {
            author: String::new(),
            email: String::new(),
            heads_of: Vec::new(),
            message: String::new(),
            oid: zero,
            parents: vec![zero; parents],
            refs: Vec::new(),
            short: String::new(),
            summary: String::new(),
            time: 0,
            wt_mask: 0,
        };
    }

    #[test]
    fn lanes_text_marks_the_commit_the_merge_and_the_passing_lanes() {
        let row = Row {
            lane: 1,
            passing: vec![0, 3],
            ..Row::default()
        };
        assert_eq!(lanes_text(&commit(1), &row, 4), "|* |");
        assert_eq!(lanes_text(&commit(2), &row, 4), "|M |");
    }
}
