//! The model of a repository as a text, for `gitree --dump`.

use std::fmt::{self, Write as _};

use gitree_core::git::{CommitRow, RepoSnapshot};
use gitree_core::graph::Row;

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
        if let Err(error) = writeln!(
            out,
            "  wt{position} {:<12} {:<20} dirty={} {}",
            worktree.name,
            worktree.branch.as_deref().unwrap_or("-"),
            worktree.dirty,
            worktree.path.display()
        ) {
            return Err(error);
        }
    }
    for item in &snap.items {
        let worktree = item
            .worktree
            .map_or_default(|position| format!(" wt{position}"));
        let kind = icons::item_hint(item.kind);
        if let Err(error) = writeln!(out, "  {kind}: {}{worktree}", item.name) {
            return Err(error);
        }
    }
    for (commit, row) in snap.commits.iter().zip(&snap.graph.rows) {
        let lanes = lanes_text(commit, row, snap.graph.max_lanes);
        let refs: Vec<&str> = commit
            .refs
            .iter()
            .map(|label| return label.name.as_str())
            .collect();
        if let Err(error) = writeln!(
            out,
            "  {lanes}  {} mask={:03b} [{}] {}",
            commit.short,
            commit.wt_mask,
            refs.join(", "),
            commit.summary
        ) {
            return Err(error);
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
