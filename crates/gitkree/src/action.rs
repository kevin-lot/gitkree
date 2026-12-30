//! What the user asks for with a project. The panels give these actions, and `GitkreeApp::run` does them: the caller
//! knows the project.

use git2::Oid;
use gitkree_core::names::BranchName;
use gitkree_core::names::RefName;
use gitkree_core::pull_request::PageUrl;
use gitkree_core::resolve;
use gitkree_core::rewrite;
use gitkree_core::stash;

use crate::dialog::Topic;
use gitkree_core::paths::WorktreePath;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProjectAction {
    /// Show this project, and close the others.
    Activate,
    /// Open a page of GitHub in the browser.
    Browse(PageUrl),
    /// Fetch the remotes.
    Fetch,
    /// Put the project in the hidden ones.
    Hide,
    /// Open a dialog.
    Open(Topic),
    /// Apply commits on a local branch, the oldest first.
    Pick(Vec<Oid>, BranchName),
    /// Forget a worktree whose folder is missing.
    Prune(WorktreePath),
    /// Bring the new commits of the upstream of a branch.
    Pull(PullOrder),
    /// Send the new commits of a branch to its upstream.
    Push(BranchName),
    /// Do a step of a rebase or of a stash that has a conflict.
    Resolve(resolve::Order),
    /// Load the project again after an error.
    Retry,
    /// Change the history of a branch without a dialog.
    Rewrite(rewrite::Order),
    /// Show the last commit of a branch or of a worktree.
    Show(Oid),
    /// Do something with a stash.
    Stash(stash::Order),
    /// Switch the main worktree to the branch.
    Switch(RefName),
    /// Switch a worktree to a branch: the folder of the worktree, and the full name of the branch.
    SwitchIn(WorktreePath, RefName),
    /// Put a hidden project back in the list.
    Unhide,
}

/// The pull of a local branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PullOrder {
    pub branch: BranchName,
    /// The full name of its upstream, when the branch has commits of its own: a rebase onto it.
    pub rebase_onto: Option<RefName>,
}
