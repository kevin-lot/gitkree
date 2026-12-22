//! The model of gitkree: it reads the repositories, calculates the graph, switches the branch of the
//! main worktree, and writes the settings of the branches and of `origin`. It has no UI.

pub mod changes;
pub mod checkout;
pub mod delete;
pub mod fetch;
pub mod file_diff;
pub mod git;
pub mod graph;
pub mod land;
pub mod people;
pub mod pick;
pub mod rebase;
pub mod reset;
pub mod settings;
pub mod stage;
pub mod worktree;
