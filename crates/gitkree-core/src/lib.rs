//! The model of gitkree: it reads the repositories, calculates the graph, and switches the branch of
//! the main worktree. It has no UI.

pub mod changes;
pub mod checkout;
pub mod file_diff;
pub mod git;
pub mod graph;
pub mod people;
