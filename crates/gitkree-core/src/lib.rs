//! The model of gitkree: it reads the repositories, calculates the graph, switches the branch of the
//! main worktree, and writes the settings of the branches and of `origin`. It has no UI.

pub mod blame;
pub mod branch_move;
pub mod changes;
pub mod checkout;
pub mod colors;
pub mod commit;
pub mod delete;
pub mod delete_remote_branch;
pub mod discard;
pub mod fetch;
pub mod file_diff;
pub mod file_history;
pub mod git;
pub mod git_command;
pub mod git_program;
pub mod graph;
pub mod line_counts;
pub mod names;
pub mod new_commit;
pub mod paths;
pub mod people;
pub mod pick;
pub mod positions;
pub mod pull;
pub mod pull_request;
pub mod push;
pub mod rebase;
pub mod reset;
pub mod resolve;
pub mod rewrite;
pub mod scan;
pub mod settings;
pub mod squash;
pub mod stage;
pub mod stash;
pub mod syntax;
pub mod tag;
pub mod undo;
pub mod worktree;

mod changed_parts;
#[cfg(test)]
mod fixture;
mod moved_lines;
mod sequence;
