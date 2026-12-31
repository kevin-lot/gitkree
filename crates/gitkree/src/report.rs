//! The report of an action: its text, if it is an error, and what puts things back.

use git2::Oid;

use crate::drag::commits_name;
use crate::rebase_dialog::commits_text;
use crate::sidebar::folder_name;
use crate::worker::AddedWorktree;
use gitkree_core::checkout::SwitchError;
use gitkree_core::commit;
use gitkree_core::delete;
use gitkree_core::delete_remote_branch;
use gitkree_core::fetch;
use gitkree_core::git;
use gitkree_core::git_command;
use gitkree_core::names::BranchName;
use gitkree_core::paths::WorktreePath;
use gitkree_core::pick;
use gitkree_core::pick::Picked;
use gitkree_core::pull;
use gitkree_core::push;
use gitkree_core::push::ForcePlan;
use gitkree_core::rebase::Plan;
use gitkree_core::rebase::Rebased;
use gitkree_core::rebase::Refusal;
use gitkree_core::reset;
use gitkree_core::reset::Order;
use gitkree_core::resolve;
use gitkree_core::resolve::Moved;
use gitkree_core::resolve::Operation;
use gitkree_core::resolve::Outcome;
use gitkree_core::rewrite;
use gitkree_core::rewrite::Edit;
use gitkree_core::settings::Change;
use gitkree_core::settings::WriteError;
use gitkree_core::stash;
use gitkree_core::tag;
use gitkree_core::undo;
use gitkree_core::worktree;

pub(crate) enum Kind {
    Error,
    Info,
}

pub(crate) struct Report {
    pub kind: Kind,
    pub text: String,
    /// What puts the branch back: the card then has a button.
    pub undo: Option<undo::Order>,
}

impl Report {
    pub(crate) const fn done(text: String) -> Self {
        return Self {
            kind: Kind::Info,
            text,
            undo: None,
        };
    }

    pub(crate) const fn failed(text: String) -> Self {
        return Self {
            kind: Kind::Error,
            text,
            undo: None,
        };
    }

    pub(crate) fn with_undo(
        mut self,
        undo: undo::Order,
    ) -> Self {
        self.undo = Some(undo);
        return self;
    }
}

pub(crate) fn added(result: &Result<AddedWorktree, SwitchError>) -> Report {
    match result {
        Err(error) => return Report::failed(format!("No worktree: {error}")),
        Ok(added) => {
            let folder = &added.folder;
            return Report::done(format!(
                "Created the worktree {folder} for {}",
                added.branch
            ));
        }
    }
}

pub(crate) fn committed(result: &Result<commit::Created, commit::Refusal>) -> Report {
    match result {
        Err(refusal) => {
            let messages = refusal.to_string();
            let last = messages.lines().last().unwrap_or_default();
            return Report::failed(format!("No commit: {last}"));
        }
        Ok(commit::Created {
            amended: None,
            branch,
            oid,
        }) => {
            let id = git::short_id(*oid);
            return Report::done(format!("Committed {id} on {branch}"));
        }
        Ok(commit::Created {
            amended: Some(old),
            branch,
            oid,
        }) => {
            let id = git::short_id(*oid);
            let back = undo::Order {
                branch: branch.clone(),
                from: *oid,
                is_soft: true,
                to: *old,
            };
            return Report::done(format!(
                "Amended the last commit of {branch}: {id}"
            ))
            .with_undo(back);
        }
    }
}

pub(crate) fn deleted(
    branch: &BranchName,
    result: &Result<Oid, delete::Refusal>,
) -> Report {
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "No deletion of {branch}: {refusal}"
            ));
        }
        Ok(tip) => {
            let id = git::short_id(*tip);
            return Report::done(format!(
                "Deleted {branch}. It was at {id}: git branch {branch} {id} brings it back"
            ));
        }
    }
}

pub(crate) fn deleted_on_remote(
    plan: &delete_remote_branch::Plan,
    result: &Result<(), delete_remote_branch::Refusal>,
) -> Report {
    let target = &plan.target;
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "No deletion of {target}: {refusal}"
            ));
        }
        Ok(()) => {
            let id = git::short_id(plan.tip);
            return Report::done(format!(
                "Deleted {target}. It was at {id}: git push {} {id}:refs/heads/{} brings it back",
                target.remote, target.branch
            ));
        }
    }
}

pub(crate) fn deleted_tag(
    order: &tag::Deletion,
    result: &Result<Oid, tag::Refusal>,
) -> Report {
    let name = &order.name;
    match (result, &order.remote) {
        (Err(refusal), _) => {
            return Report::failed(format!(
                "No deletion of the tag {name}: {refusal}"
            ));
        }
        (Ok(old), None) => {
            let id = git::short_id(*old);
            return Report::done(format!(
                "Deleted the tag {name}. git tag {name} {id} brings it back"
            ));
        }
        (Ok(old), Some(remote)) => {
            let id = git::short_id(*old);
            return Report::done(format!(
                "Deleted the tag {name} on {remote}. git push {remote} {id}:refs/tags/{name} brings it back"
            ));
        }
    }
}

pub(crate) fn fetched(result: &Result<fetch::Changed, fetch::Refusal>) -> Report {
    let changed = match result {
        Err(refusal) => return Report::failed(format!("Fetch failed: {refusal}")),
        Ok(changed) => *changed,
    };
    let branches = match changed.branches {
        0 => None,
        1 => Some("1 branch".to_owned()),
        count => Some(format!("{count} branches")),
    };
    let tags = match changed.tags {
        0 => None,
        1 => Some("1 tag".to_owned()),
        count => Some(format!("{count} tags")),
    };
    let parts: Vec<String> = branches.into_iter().chain(tags).collect();
    if parts.is_empty() {
        return Report::done("Fetched: nothing new".to_owned());
    }
    return Report::done(format!(
        "Fetched: {} changed",
        parts.join(" and ")
    ));
}

pub(crate) fn forced(
    plan: &ForcePlan,
    result: &Result<(), push::Refusal>,
) -> Report {
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "No force push of {}: {refusal}",
                plan.branch
            ));
        }
        Ok(()) => {
            return Report::done(format!(
                "Force pushed {}: {}. {} was at {}",
                plan.branch,
                commits_text(plan.commits),
                plan.remote,
                git::short_id(plan.old)
            ));
        }
    }
}

pub(crate) fn picked(
    commits: &[Oid],
    branch: &BranchName,
    result: &Result<Picked, pick::Refusal>,
) -> Report {
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "No cherry-pick on {branch}: {refusal}"
            ));
        }
        Ok(done) => {
            let text = format!(
                "Applied {} on {branch}. It was at {}",
                commits_name(commits),
                git::short_id(done.old_tip)
            );
            return Report::done(text).with_undo(back(
                branch,
                [done.new_tip, done.old_tip],
            ));
        }
    }
}

pub(crate) fn pruned(
    folder: &WorktreePath,
    result: &Result<(), worktree::Refusal>,
) -> Report {
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "No prune of {folder}: {refusal}"
            ));
        }
        Ok(()) => {
            return Report::done(format!(
                "Pruned the missing worktree {folder}"
            ));
        }
    }
}

pub(crate) fn pulled(
    branch: &BranchName,
    result: &Result<pull::Pulled, pull::Refusal>,
) -> Report {
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "No pull of {branch}: {refusal}"
            ));
        }
        Ok(done) if done.commits == 0 => {
            return Report::done(format!("Pulled {branch}: nothing new"));
        }
        Ok(done) => {
            return Report::done(format!(
                "Pulled {branch}: {}. It was at {}",
                commits_text(done.commits),
                git::short_id(done.old)
            ));
        }
    }
}

pub(crate) fn pushed(
    branch: &BranchName,
    result: &Result<usize, push::Refusal>,
) -> Report {
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "No push of {branch}: {refusal}"
            ));
        }
        Ok(0) => return Report::done(format!("Pushed {branch}: nothing new")),
        Ok(count) => {
            return Report::done(format!(
                "Pushed {branch}: {}",
                commits_text(*count)
            ));
        }
    }
}

pub(crate) fn rebased(
    plan: &Plan,
    result: &Result<Rebased, Refusal>,
) -> Report {
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "No rebase of {}: {refusal}",
                plan.branch
            ));
        }
        Ok(done) => {
            let text = format!(
                "Rebased {} onto {}: {}. It was at {}",
                plan.branch,
                plan.onto.short(),
                commits_text(done.commits),
                git::short_id(plan.tip)
            );
            return Report::done(text).with_undo(back(
                &plan.branch,
                [done.new_tip, plan.tip],
            ));
        }
    }
}

pub(crate) fn removed(
    folder: &WorktreePath,
    result: &Result<(), worktree::Refusal>,
) -> Report {
    let path = folder;
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "No removal of {path}: {refusal}"
            ));
        }
        Ok(()) => return Report::done(format!("Removed the worktree {path}")),
    }
}

pub(crate) fn reset(
    order: &Order,
    result: &Result<(), reset::Refusal>,
) -> Report {
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "No reset of {}: {refusal}",
                order.branch
            ));
        }
        Ok(()) => {
            let text = format!(
                "Reset {} to {}. It was at {}",
                order.branch,
                git::short_id(order.target),
                git::short_id(order.tip)
            );
            let undo = undo::Order {
                branch: order.branch.clone(),
                from: order.target,
                is_soft: true,
                to: order.tip,
            };
            return Report::done(text).with_undo(undo);
        }
    }
}

/// What a step of an operation or of a stash did.
pub(crate) fn resolved(
    order: &resolve::Order,
    result: &Result<Outcome, resolve::Refusal>,
) -> Report {
    let place = folder_name(order.worktree());
    let name = order.operation().map_or("Stash", Operation::title);
    let step = match order {
        resolve::Order::Abort(..) | resolve::Order::AbortStash(..) => "aborted",
        resolve::Order::ApplyStash(..) => "applied",
        resolve::Order::Continue(..) => "continued",
        resolve::Order::StartPick(..) | resolve::Order::StartRebase(..) | resolve::Order::StartRevert(..) => "started",
    };
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "{name} not {step} in {place}: {refusal}"
            ));
        }
        Ok(Outcome::Aborted) => {
            return Report::done(format!(
                "Aborted: the files of {place} are back"
            ));
        }
        Ok(Outcome::Applied) => {
            return Report::done(format!(
                "Applied the stash in {place}. The stash stays"
            ));
        }
        Ok(Outcome::Done(None)) => return Report::done(format!("{name} done in {place}")),
        Ok(Outcome::Done(Some(moved))) => return ended(order.operation(), moved),
        Ok(Outcome::Stopped(None)) => {
            return Report::done(format!(
                "Resolve the conflicts of the stash in {place}"
            ));
        }
        Ok(Outcome::Stopped(Some(progress))) => {
            let action = progress.operation.name();
            let end = progress.place().map_or_else(
                || return "stopped: resolve the files".to_owned(),
                |[number, total]| return format!("stopped at commit {number} of {total}"),
            );
            return Report::done(format!("The {action} in {place} {end}"));
        }
    }
}

pub(crate) fn rewritten(
    order: &rewrite::Order,
    result: &Result<Oid, rewrite::Refusal>,
) -> Report {
    let branch = &order.branch;
    let (done, name) = match &order.edit {
        Edit::Message { commit, .. } => (
            format!(
                "Changed the message of {}",
                git::short_id(*commit)
            ),
            "new message",
        ),
        Edit::MoveDown(commit) => (
            format!("Moved {} down", git::short_id(*commit)),
            "move",
        ),
        Edit::MoveUp(commit) => (
            format!("Moved {} up", git::short_id(*commit)),
            "move",
        ),
        Edit::Revert { commit, .. } => (
            format!("Reverted {}", git::short_id(*commit)),
            "revert",
        ),
        Edit::Squash { newest, oldest, .. } => (
            format!(
                "Squashed {} to {}",
                git::short_id(*oldest),
                git::short_id(*newest)
            ),
            "squash",
        ),
    };
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "No {name} on {branch}: {refusal}"
            ));
        }
        Ok(new_tip) => {
            let old = git::short_id(order.tip);
            return Report::done(format!(
                "{done} on {branch}. It was at {old}"
            ))
            .with_undo(back(branch, [*new_tip, order.tip]));
        }
    }
}

pub(crate) fn set(
    change: &Change,
    result: &Result<(), WriteError>,
) -> Report {
    match (result, change) {
        (Err(error), _) => return Report::failed(error.to_string()),
        (Ok(()), Change::Create { at, name }) => {
            return Report::done(format!(
                "Created {name} at {}",
                git::short_id(*at)
            ));
        }
        (Ok(()), Change::Origin(_)) => {
            return Report::done("Changed the URL of origin".to_owned());
        }
        (Ok(()), Change::Rename { from, to }) => {
            return Report::done(format!("Renamed {from} to {to}"));
        }
        (Ok(()), Change::Upstream { branch, upstream }) => {
            let text = upstream.as_ref().map_or_else(
                || return format!("{branch} has no upstream"),
                |name| return format!("The upstream of {branch} is {name}"),
            );
            return Report::done(text);
        }
    }
}

pub(crate) fn stashed(
    order: &stash::Order,
    result: &Result<(), stash::Refusal>,
) -> Report {
    match (order, result) {
        (stash::Order::Apply(folder, _), Err(refusal)) => {
            let place = folder_name(folder);
            return Report::failed(format!(
                "Stash not applied in {place}: {refusal}"
            ));
        }
        (stash::Order::Apply(folder, applied), Ok(())) => {
            let (name, place) = (&applied.name, folder_name(folder));
            return Report::done(format!(
                "Applied \"{name}\" in {place}. The stash stays"
            ));
        }
        (stash::Order::Create(..), Err(refusal)) => {
            return Report::failed(format!("No stash: {refusal}"));
        }
        (stash::Order::Create(folder, _), Ok(())) => {
            let place = folder_name(folder);
            return Report::done(format!(
                "Stashed the staged files of {place}"
            ));
        }
        (stash::Order::Drop(_), Err(refusal)) => {
            return Report::failed(format!("Stash not dropped: {refusal}"));
        }
        (stash::Order::Drop(dropped), Ok(())) => {
            let back = git_command::store_stash(dropped);
            return Report::done(format!(
                "Dropped \"{}\". {back} brings it back",
                dropped.name
            ));
        }
    }
}

pub(crate) fn switched(result: &Result<BranchName, SwitchError>) -> Report {
    match result {
        Err(error) => return Report::failed(format!("No switch: {error}")),
        Ok(local) => return Report::done(format!("Switched to {local}")),
    }
}

pub(crate) fn tagged(
    order: &tag::Order,
    result: &Result<(), tag::Refusal>,
) -> Report {
    let name = &order.name;
    match (result, &order.remote) {
        (Err(refusal), _) => return Report::failed(format!("Tag {name}: {refusal}")),
        (Ok(()), None) => {
            let id = git::short_id(order.at);
            return Report::done(format!(
                "Created the tag {name} at {id}"
            ));
        }
        (Ok(()), Some(remote)) => {
            return Report::done(format!(
                "Created the tag {name} on {remote}"
            ));
        }
    }
}

pub(crate) fn undone(
    order: &undo::Order,
    result: &Result<(), undo::Refusal>,
) -> Report {
    let branch = &order.branch;
    match result {
        Err(refusal) => {
            return Report::failed(format!(
                "No undo on {branch}: {refusal}"
            ));
        }
        Ok(()) => {
            let id = git::short_id(order.to);
            return Report::done(format!("{branch} is back at {id}"));
        }
    }
}

/// The order that moves a branch back, with its files.
fn back(
    branch: &BranchName,
    [from, to]: [Oid; 2],
) -> undo::Order {
    return undo::Order {
        branch: branch.clone(),
        from,
        is_soft: false,
        to,
    };
}

/// The end of an operation that started with a conflict. None is a stash, which has no end.
fn ended(
    operation: Option<Operation>,
    moved: &Moved,
) -> Report {
    let branch = &moved.branch;
    let commits = moved.commit.map_or_else(
        || return commits_text(moved.commits),
        |oid| return git::short_id(oid).to_string(),
    );
    let text = match operation {
        Some(Operation::CherryPick) => format!("Applied {commits} on {branch}"),
        None | Some(Operation::Rebase) => format!("Rebased {branch}"),
        Some(Operation::Revert) => format!("Reverted {commits} on {branch}"),
    };
    let is_rebase = operation == Some(Operation::Rebase);
    if moved.new == moved.old && !is_rebase {
        return Report::done(format!(
            "{branch} stays: its files have no change to commit"
        ));
    }
    let done = Report::done(format!(
        "{text}. It was at {}",
        git::short_id(moved.old)
    ));
    if moved.new == moved.old {
        return done;
    }
    return done.with_undo(back(branch, [moved.new, moved.old]));
}

#[cfg(test)]
mod tests {
    use gitkree_core::branch_move;
    use gitkree_core::names::RemoteUrl;
    use gitkree_core::resolve::Progress;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::ref_name;
    use crate::commit_menu::tests::remote_name;
    use crate::commit_menu::tests::stash;
    use crate::commit_menu::tests::tag_name;

    #[test]
    fn committed_gives_the_last_line_of_a_hook() {
        let failed = commit::Refusal::Failed("a: bad format\nfailed".to_owned());
        let refused = committed(&Err(failed));
        assert_eq!(refused.text, "No commit: failed");
        assert!(matches!(refused.kind, Kind::Error));
    }

    #[test]
    fn committed_has_an_undo_only_for_an_amend() {
        let [oid, old] = [0xab, 1].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let mut created = commit::Created {
            amended: None,
            branch: branch_name("shop"),
            oid,
        };
        let first = committed(&Ok(created.clone()));
        assert_eq!(first.text, "Committed abababab on shop");
        assert_eq!(first.undo, None);
        assert!(matches!(first.kind, Kind::Info));
        created.amended = Some(old);
        let amended = committed(&Ok(created));
        assert_eq!(
            amended.text,
            "Amended the last commit of shop: abababab"
        );
        let soft = undo::Order {
            branch: branch_name("shop"),
            from: oid,
            is_soft: true,
            to: old,
        };
        assert_eq!(amended.undo, Some(soft));
    }

    #[test]
    fn deleted_gives_the_command_that_brings_the_branch_back() {
        let tip = Oid::from_bytes(&[1; 20]).unwrap();
        assert_eq!(
            deleted(&branch_name("feature"), &Ok(tip)).text,
            "Deleted feature. It was at 01010101: git branch feature 01010101 brings it back"
        );
        assert_eq!(
            deleted(
                &branch_name("feature"),
                &Err(delete::Refusal::Head)
            )
            .text,
            "No deletion of feature: it is the HEAD of the repository"
        );
    }

    #[test]
    fn deleted_on_remote_gives_the_command_that_brings_the_branch_back() {
        let plan = delete_remote_branch::Plan {
            keeper: None,
            lost: 1,
            target: delete_remote_branch::Target {
                branch: branch_name("feat/cart"),
                remote: remote_name("fork"),
            },
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
        };
        assert_eq!(
            deleted_on_remote(&plan, &Ok(())).text,
            "Deleted fork/feat/cart. It was at 01010101: git push fork \
             01010101:refs/heads/feat/cart brings it back"
        );
        assert_eq!(
            deleted_on_remote(
                &plan,
                &Err(delete_remote_branch::Refusal::MainBranch)
            )
            .text,
            "No deletion of fork/feat/cart: gitkree never deletes the main branch"
        );
    }

    #[test]
    fn deleted_tag_gives_the_command_that_brings_the_tag_back() {
        let old = Oid::from_bytes(&[1; 20]).unwrap();
        let mut order = tag::Deletion {
            name: tag_name("v1"),
            remote: None,
        };
        assert_eq!(
            deleted_tag(&order, &Ok(old)).text,
            "Deleted the tag v1. git tag v1 01010101 brings it back"
        );
        order.remote = Some(remote_name("origin"));
        assert_eq!(
            deleted_tag(&order, &Ok(old)).text,
            "Deleted the tag v1 on origin. git push origin 01010101:refs/tags/v1 brings it back"
        );
        assert_eq!(
            deleted_tag(
                &order,
                &Err(tag::Refusal::Moved(remote_name(
                    "origin"
                )))
            )
            .text,
            "No deletion of the tag v1: the tag moved on origin: look at its new commit, then try again"
        );
    }

    #[test]
    fn fetched_gives_the_number_of_the_branches_and_of_the_tags() {
        let text = |branches: usize, tags: usize| {
            return fetched(&Ok(fetch::Changed { branches, tags })).text;
        };
        assert_eq!(text(0, 0), "Fetched: nothing new");
        assert_eq!(text(1, 0), "Fetched: 1 branch changed");
        assert_eq!(text(0, 2), "Fetched: 2 tags changed");
        assert_eq!(
            text(3, 1),
            "Fetched: 3 branches and 1 tag changed"
        );
        assert_eq!(
            fetched(&Err(fetch::Refusal::NoRemote)).text,
            "Fetch failed: the project has no remote"
        );
    }

    #[test]
    fn picked_gives_the_old_commit() {
        let [old_tip, new_tip, oid] = [1, 2, 3].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let branch = branch_name("feature");
        let applied = picked(
            &[oid],
            &branch,
            &Ok(Picked { new_tip, old_tip }),
        );
        assert_eq!(
            applied.text,
            "Applied 03030303 on feature. It was at 01010101"
        );
        assert_eq!(
            applied.undo,
            Some(back(&branch, [new_tip, old_tip]))
        );
        let refused = picked(
            &[oid],
            &branch,
            &Err(pick::Refusal::Merge),
        );
        assert_eq!(
            refused.text,
            "No cherry-pick on feature: the commit is a merge: cherry-pick it with git"
        );
        assert_eq!(refused.undo, None);
    }

    #[test]
    fn pulled_gives_the_count_and_the_old_commit() {
        let old = Oid::from_bytes(&[1; 20]).unwrap();
        let text = |commits: usize| {
            return pulled(
                &branch_name("feature"),
                &Ok(pull::Pulled { commits, old }),
            )
            .text;
        };
        assert_eq!(text(0), "Pulled feature: nothing new");
        assert_eq!(
            text(2),
            "Pulled feature: 2 commits. It was at 01010101"
        );
        let refused = pulled(
            &branch_name("feature"),
            &Err(fetch::Refusal::Unknown("fork".to_owned()).into()),
        )
        .text;
        assert_eq!(
            refused,
            "No pull of feature: the project has no remote with the name fork"
        );
    }

    #[test]
    fn pushed_gives_the_count_or_the_refusal() {
        assert_eq!(
            pushed(&branch_name("feature"), &Ok(0)).text,
            "Pushed feature: nothing new"
        );
        assert_eq!(
            pushed(&branch_name("feature"), &Ok(1)).text,
            "Pushed feature: 1 commit"
        );
        assert_eq!(
            pushed(
                &branch_name("feature"),
                &Err(push::Refusal::OtherName(
                    "shop".to_owned()
                ))
            )
            .text,
            "No push of feature: its upstream has an other name, shop: push it with git"
        );
    }

    #[test]
    fn rebased_gives_the_old_commit() {
        let [tip, new_tip] = [1, 2].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let plan = Plan {
            branch: branch_name("feature"),
            onto: ref_name("refs/remotes/origin/main"),
            onto_tip: tip,
            pushed: 0,
            skipped: Vec::new(),
            tip,
            written: vec!["one".to_owned(), "two".to_owned()],
        };
        let done = Rebased { commits: 1, new_tip };
        let moved = rebased(&plan, &Ok(done));
        assert_eq!(
            moved.text,
            "Rebased feature onto origin/main: 1 commit. It was at 01010101"
        );
        assert_eq!(
            moved.undo,
            Some(back(&plan.branch, [new_tip, tip]))
        );
        let refused = rebased(&plan, &Err(Refusal::Moved)).text;
        assert!(
            refused.starts_with("No rebase of feature: "),
            "{refused}"
        );
    }

    #[test]
    fn removed_and_pruned_give_the_folder() {
        let folder = &WorktreePath::new("/dev/.worktrees/project-feature");
        assert_eq!(
            removed(folder, &Ok(())).text,
            "Removed the worktree /dev/.worktrees/project-feature"
        );
        let locked = removed(folder, &Err(worktree::Refusal::Locked)).text;
        assert_eq!(
            locked,
            "No removal of /dev/.worktrees/project-feature: the worktree is locked: unlock it with \
             git worktree unlock"
        );
        assert_eq!(
            pruned(folder, &Ok(())).text,
            "Pruned the missing worktree /dev/.worktrees/project-feature"
        );
    }

    #[test]
    fn reset_gives_the_old_commit() {
        let order = Order {
            branch: branch_name("feature"),
            target: Oid::from_bytes(&[2; 20]).unwrap(),
            tip: Oid::from_bytes(&[1; 20]).unwrap(),
        };
        let moved = reset(&order, &Ok(()));
        assert_eq!(
            moved.text,
            "Reset feature to 02020202. It was at 01010101"
        );
        let soft = undo::Order {
            branch: branch_name("feature"),
            from: order.target,
            is_soft: true,
            to: order.tip,
        };
        assert_eq!(moved.undo, Some(soft));
        let refused = reset(
            &order,
            &Err(branch_move::Refusal::Moved.into()),
        )
        .text;
        assert!(
            refused.starts_with("No reset of feature: "),
            "{refused}"
        );
    }

    #[test]
    fn resolved_gives_the_commits_of_a_cherry_pick_and_of_a_revert() {
        let [old, new] = [1, 2].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let end = |operation: Operation, commits: usize, tip: Oid| {
            let order = resolve::Order::Continue(
                WorktreePath::new("/wt/shop-cart"),
                operation,
            );
            let moved = Moved {
                branch: branch_name("feature"),
                commit: (commits == 1).then_some(new),
                commits,
                new: tip,
                old,
            };
            return resolved(&order, &Ok(Outcome::Done(Some(moved))));
        };
        let picked = end(Operation::CherryPick, 3, new);
        assert_eq!(
            picked.text,
            "Applied 3 commits on feature. It was at 01010101"
        );
        assert_eq!(
            picked.undo,
            Some(back(
                &branch_name("feature"),
                [new, old]
            ))
        );
        let reverted = end(Operation::Revert, 1, new);
        assert_eq!(
            reverted.text,
            "Reverted 02020202 on feature. It was at 01010101"
        );
        let nothing = end(Operation::Revert, 1, old);
        assert_eq!(
            nothing.text,
            "feature stays: its files have no change to commit"
        );
        assert_eq!(nothing.undo, None);
    }

    #[test]
    fn resolved_gives_the_undo_only_at_the_end_of_a_rebase() {
        let [old, new] = [1, 2].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let order = resolve::Order::Continue(
            WorktreePath::new("/wt/shop-cart"),
            Operation::Rebase,
        );
        let end = |tip: Oid| {
            let branch = branch_name("feature");
            let result = Ok(Outcome::Done(Some(Moved {
                branch,
                commit: None,
                commits: 3,
                new: tip,
                old,
            })));
            return resolved(&order, &result);
        };
        let done = end(new);
        assert_eq!(
            done.text,
            "Rebased feature. It was at 01010101"
        );
        assert_eq!(
            done.undo,
            Some(back(
                &branch_name("feature"),
                [new, old]
            ))
        );
        assert_eq!(
            end(old).undo,
            None,
            "the branch did not move"
        );
        let stopped = Ok(Outcome::Stopped(Some(Progress {
            branch: None,
            commit: None,
            number: 3,
            onto: None,
            operation: Operation::Rebase,
            total: 4,
        })));
        let texts = [
            stopped,
            Ok(Outcome::Aborted),
            Err(resolve::Refusal::Message),
        ]
        .map(|result| return resolved(&order, &result).text);
        let expected = [
            "The rebase in shop-cart stopped at commit 3 of 4",
            "Aborted: the files of shop-cart are back",
            "Rebase not continued in shop-cart: the message needs an editor: continue with git",
        ];
        assert_eq!(texts, expected);
    }

    #[test]
    fn rewritten_gives_the_old_commit() {
        let [at, new_tip] = [1, 2].map(|byte| return Oid::from_bytes(&[byte; 20]).unwrap());
        let order = rewrite::Order {
            branch: branch_name("shop"),
            edit: Edit::MoveUp(at),
            tip: at,
        };
        let moved = rewritten(&order, &Ok(new_tip));
        assert_eq!(
            moved.text,
            "Moved 01010101 up on shop. It was at 01010101"
        );
        assert_eq!(
            moved.undo,
            Some(back(&order.branch, [new_tip, at]))
        );
        assert_eq!(
            rewritten(
                &order,
                &Err(rewrite::Refusal::SameLines)
            )
            .text,
            "No move on shop: the two commits change the same lines"
        );
    }

    #[test]
    fn set_does_not_show_the_url() {
        let change = Change::Origin(RemoteUrl::new("https://me:secret@example.invalid/a.git").unwrap());
        assert_eq!(
            set(&change, &Ok(())).text,
            "Changed the URL of origin"
        );
    }

    #[test]
    fn stashed_tells_the_worktree_and_what_brings_a_stash_back() {
        let folder = WorktreePath::new("/wt/shop-cart");
        let cases = [
            (
                stash::Order::Apply(folder.clone(), stash("form")),
                "Applied \"form\" in shop-cart. The stash stays",
                "Stash not applied in shop-cart: the stash does not exist any more",
            ),
            (
                stash::Order::Create(folder, String::new()),
                "Stashed the staged files of shop-cart",
                "No stash: the stash does not exist any more",
            ),
            (
                stash::Order::Drop(stash("form")),
                "Dropped \"form\". git stash store -m 'On shop: form' 09090909 brings it back",
                "Stash not dropped: the stash does not exist any more",
            ),
        ];
        for (order, done, refused) in cases {
            assert_eq!(stashed(&order, &Ok(())).text, done);
            assert_eq!(
                stashed(&order, &Err(stash::Refusal::Gone)).text,
                refused
            );
        }
    }

    #[test]
    fn tagged_tells_if_the_tag_is_on_a_remote() {
        let mut order = tag::Order {
            at: Oid::from_bytes(&[1; 20]).unwrap(),
            name: tag_name("v1"),
            remote: None,
        };
        assert_eq!(
            tagged(&order, &Ok(())).text,
            "Created the tag v1 at 01010101"
        );
        order.remote = Some(remote_name("origin"));
        assert_eq!(
            tagged(&order, &Ok(())).text,
            "Created the tag v1 on origin"
        );
    }
}
