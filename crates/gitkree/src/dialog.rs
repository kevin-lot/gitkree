//! The dialog that is open over the window.

use eframe::egui;
use git2::Oid;
use gitkree_core::delete_remote_branch::Target;
use gitkree_core::discard;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::names::BranchName;
use gitkree_core::names::RefName;
use gitkree_core::names::TagName;
use gitkree_core::reset;
use gitkree_core::resolve;
use gitkree_core::rewrite;
use gitkree_core::stash::Stash;

use crate::abort_dialog::AbortDialog;
use crate::conflict_dialog::Conflict;
use crate::conflict_dialog::ConflictDialog;
use crate::delete_dialog::DeleteDialog;
use crate::delete_remote_branch_dialog::DeleteRemoteBranchDialog;
use crate::delete_tag_dialog::DeleteTagDialog;
use crate::discard_dialog::DiscardDialog;
use crate::drop_stash_dialog::DropStashDialog;
use crate::folders_dialog::FoldersDialog;
use crate::options_dialog::Options;
use crate::options_dialog::OptionsDialog;
use crate::push_dialog::PushDialog;
use crate::rebase_dialog::RebaseDialog;
use crate::remove_worktree_dialog::RemoveWorktreeDialog;
use crate::reset_dialog::ResetDialog;
use crate::rewrite_dialog::RewriteDialog;
use crate::settings_dialog::Field;
use crate::settings_dialog::SettingsDialog;
use crate::tag_dialog::TagDialog;
use crate::theme;
use crate::window::Answer;
use crate::window::Window;
use crate::worktree_dialog::Place;
use crate::worktree_dialog::WorktreeDialog;
use gitkree_core::paths::ProjectPath;
use gitkree_core::paths::WorktreePath;

pub(crate) enum Dialog {
    Abort(Window<AbortDialog>),
    Conflict(Window<ConflictDialog>),
    Delete(Window<DeleteDialog>),
    DeleteOnRemote(Window<DeleteRemoteBranchDialog>),
    DeleteTag(Window<DeleteTagDialog>),
    Discard(Window<DiscardDialog>),
    DropStash(Window<DropStashDialog>),
    Folders(Window<FoldersDialog>),
    Options(Window<OptionsDialog>),
    Push(Window<PushDialog>),
    Rebase(Window<RebaseDialog>),
    RemoveWorktree(Window<RemoveWorktreeDialog>),
    Reset(Window<ResetDialog>),
    Rewrite(Window<RewriteDialog>),
    Setting(Window<SettingsDialog>),
    Tag(Window<TagDialog>),
    Worktree(Window<WorktreeDialog>),
}

impl Dialog {
    /// The look that the user tries in the options.
    pub(crate) const fn look(&self) -> Option<theme::Look> {
        match self {
            Self::Abort(_)
            | Self::Conflict(_)
            | Self::Delete(_)
            | Self::DeleteOnRemote(_)
            | Self::DeleteTag(_)
            | Self::Discard(_)
            | Self::DropStash(_)
            | Self::Folders(_)
            | Self::Push(_)
            | Self::Rebase(_)
            | Self::RemoveWorktree(_)
            | Self::Reset(_)
            | Self::Rewrite(_)
            | Self::Setting(_)
            | Self::Tag(_)
            | Self::Worktree(_) => return None,
            Self::Options(dialog) => return Some(dialog.content().look()),
        }
    }

    /// Opens the dialog of a topic.
    pub(crate) fn open(
        project: &ProjectPath,
        snap: &RepoSnapshot,
        options: &Options,
        topic: Topic,
    ) -> Self {
        match topic {
            Topic::Abort(order) => {
                return Self::Abort(Window::new(AbortDialog::new(
                    project,
                    order,
                )));
            }
            Topic::Conflict(conflict) => {
                return Self::Conflict(Window::new(ConflictDialog::new(
                    project,
                    conflict,
                )));
            }
            Topic::DeleteBranch(branch) => {
                return Self::Delete(Window::new(DeleteDialog::new(
                    project,
                    branch,
                )));
            }
            Topic::DeleteOnRemote(target) => {
                return Self::DeleteOnRemote(Window::new(
                    DeleteRemoteBranchDialog::new(project, target),
                ));
            }
            Topic::DeleteTag(tags) => {
                return Self::DeleteTag(Window::new(DeleteTagDialog::new(
                    project,
                    snap,
                    tags,
                )));
            }
            Topic::Discard(order) => {
                return Self::Discard(Window::new(DiscardDialog::new(
                    project,
                    order,
                )));
            }
            Topic::DropStash(stash) => {
                return Self::DropStash(Window::new(DropStashDialog::new(
                    project,
                    stash,
                )));
            }
            Topic::ForcePush(branch) => {
                return Self::Push(Window::new(PushDialog::new(
                    project,
                    branch,
                )));
            }
            Topic::NewWorktree(place) => {
                let pattern = options.worktrees_pattern();
                return Self::Worktree(Window::new(WorktreeDialog::new(
                    project,
                    place,
                    pattern,
                )));
            }
            Topic::Pull { branch, onto } => {
                return Self::Rebase(Window::new(RebaseDialog::of_pull(
                    project,
                    branch,
                    onto,
                )));
            }
            Topic::Rebase { branch, onto } => {
                return Self::Rebase(Window::new(RebaseDialog::new(
                    project,
                    branch,
                    onto,
                )));
            }
            Topic::RemoveWorktree(folder) => {
                return Self::RemoveWorktree(Window::new(RemoveWorktreeDialog::new(
                    project,
                    snap,
                    folder,
                )));
            }
            Topic::Reset(order) => {
                return Self::Reset(Window::new(ResetDialog::new(
                    project,
                    snap,
                    order,
                )));
            }
            Topic::Rewrite(order) => {
                return Self::Rewrite(Window::new(RewriteDialog::new(
                    project,
                    snap,
                    order,
                )));
            }
            Topic::Setting(field) => {
                return Self::Setting(Window::new(SettingsDialog::new(
                    project,
                    snap,
                    field,
                )));
            }
            Topic::Tag(at) => {
                return Self::Tag(Window::new(TagDialog::new(
                    project,
                    snap,
                    at,
                )));
            }
        }
    }

    pub(crate) fn show(
        &mut self,
        ctx: &egui::Context,
    ) -> Option<Answer> {
        match self {
            Self::Abort(dialog) => return dialog.show(ctx),
            Self::Conflict(dialog) => return dialog.show(ctx),
            Self::Delete(dialog) => return dialog.show(ctx),
            Self::DeleteOnRemote(dialog) => return dialog.show(ctx),
            Self::DeleteTag(dialog) => return dialog.show(ctx),
            Self::Discard(dialog) => return dialog.show(ctx),
            Self::DropStash(dialog) => return dialog.show(ctx),
            Self::Folders(dialog) => return dialog.show(ctx),
            Self::Options(dialog) => return dialog.show(ctx),
            Self::Push(dialog) => return dialog.show(ctx),
            Self::Rebase(dialog) => return dialog.show(ctx),
            Self::RemoveWorktree(dialog) => return dialog.show(ctx),
            Self::Reset(dialog) => return dialog.show(ctx),
            Self::Rewrite(dialog) => return dialog.show(ctx),
            Self::Setting(dialog) => return dialog.show(ctx),
            Self::Tag(dialog) => return dialog.show(ctx),
            Self::Worktree(dialog) => return dialog.show(ctx),
        }
    }
}

/// What a dialog is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Topic {
    /// The end of a rebase or of a stash that has a conflict: the changes are lost.
    Abort(resolve::Order),
    /// A rebase or a stash that has a conflict, before a change.
    Conflict(Conflict),
    /// The deletion of a local branch.
    DeleteBranch(BranchName),
    /// The deletion of a branch of a remote.
    DeleteOnRemote(Target),
    /// The deletion of one of these tags, which are at one commit.
    DeleteTag(Vec<TagName>),
    /// The end of the changes of a file that are not staged.
    Discard(discard::Order),
    /// The deletion of a stash.
    DropStash(Stash),
    /// The force push of a local branch.
    ForcePush(BranchName),
    /// A new worktree for a branch, or for a new branch at a commit.
    NewWorktree(Place),
    /// The pull of a local branch that has commits of its own, and the full name of its upstream.
    Pull {
        branch: BranchName,
        onto: RefName,
    },
    /// The rebase of a local branch, and the full name of the other branch.
    Rebase {
        branch: BranchName,
        onto: RefName,
    },
    /// The removal of a linked worktree: its folder.
    RemoveWorktree(WorktreePath),
    /// The soft reset of a local branch to a commit.
    Reset(reset::Order),
    /// A change in the history of a local branch.
    Rewrite(rewrite::Order),
    Setting(Field),
    /// A new tag at a commit.
    Tag(Oid),
}

#[cfg(test)]
mod tests {
    use eframe::egui::Key;
    use egui_kittest::Harness;
    use gitkree_core::checkout::Start;
    use gitkree_core::delete::Unmerged;
    use gitkree_core::delete_remote_branch;
    use gitkree_core::names::InvalidName;
    use gitkree_core::paths::RepoFilePath;
    use gitkree_core::push::ForcePlan;
    use gitkree_core::rebase::Plan;
    use gitkree_core::rebase::Stop;
    use gitkree_core::rewrite::Edit;
    use gitkree_core::settings::Change;
    use gitkree_core::stash::Order;
    use gitkree_core::tag;

    use gitkree_core::resolve::Operation;

    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::commit_menu::tests::oid;
    use crate::commit_menu::tests::ref_name;
    use crate::commit_menu::tests::remote_name;
    use crate::commit_menu::tests::snapshot;
    use crate::commit_menu::tests::stash;
    use crate::commit_menu::tests::tag_name;
    use crate::screen::Screen as _;
    use crate::screen::Tested;
    use crate::screen::WINDOW;
    use crate::screen::show;
    use crate::window::InputError;
    use crate::worker::Request;

    const PROJECT: &str = "/wt/shop";

    #[test]
    fn a_name_that_is_not_valid_closes_the_dialog_with_the_reason() {
        let invalid = InvalidName("a b".to_owned());
        let cases = [
            (
                Topic::NewWorktree(Place::Commit(oid(4))),
                InputError::Worktree(invalid.clone()),
                "No worktree: a b is not a valid name for a branch",
            ),
            (
                Topic::Setting(Field::Create(oid(4), None)),
                InputError::Branch(invalid.clone()),
                "\"a b\" is not a valid branch name",
            ),
            (
                Topic::Tag(oid(4)),
                InputError::Tag(invalid),
                "Tag a b: a b is not a valid name for a tag",
            ),
        ];
        for (topic, reason, text) in cases {
            let mut window = window(topic);
            write(&mut window, "a b");
            window.press(Key::Enter);
            assert_eq!(reason.to_string(), text);
            let refused = Answer::Refuse {
                project: project(),
                reason,
            };
            assert_eq!(window.state_mut().answers(), [refused]);
        }
    }

    fn ask(topic: &Topic) -> Option<Answer> {
        let request = match topic {
            Topic::Abort(_)
            | Topic::Conflict(_)
            | Topic::DeleteTag(_)
            | Topic::Discard(_)
            | Topic::DropStash(_)
            | Topic::NewWorktree(_)
            | Topic::RemoveWorktree(_)
            | Topic::Reset(_)
            | Topic::Rewrite(_)
            | Topic::Setting(_)
            | Topic::Tag(_) => return None,
            Topic::DeleteBranch(branch) => Request::PlanDelete(project(), branch.clone()),
            Topic::DeleteOnRemote(target) => Request::PlanDeleteOnRemote(project(), target.clone()),
            Topic::ForcePush(branch) => Request::PlanForce(project(), branch.clone()),
            Topic::Pull { branch, onto } => Request::PlanPull(project(), branch.clone(), onto.clone()),
            Topic::Rebase { branch, onto } => Request::PlanRebase(project(), branch.clone(), onto.clone()),
        };
        return Some(Answer::Ask(request));
    }

    #[test]
    fn discard_needs_a_click() {
        let mut window = window(Topic::Discard(discard_order()));
        window.press(Key::Enter);
        assert_eq!(
            window.state_mut().answers(),
            [],
            "Enter does nothing"
        );
        window.click_text("Discard");
        let request = Request::Discard(project(), discard_order());
        assert_eq!(
            window.state_mut().answers(),
            [Answer::Run(request)]
        );
    }

    fn discard_order() -> discard::Order {
        return discard::Order {
            files: vec![discard::File {
                effect: discard::Effect::LastCommit,
                path: RepoFilePath::new("cart.rs"),
            }],
            worktree: WorktreePath::new("/wt/shop-cart"),
        };
    }

    #[test]
    fn enter_confirms_only_what_a_frame_showed() {
        let folder = WorktreePath::new("/wt/shop-cart");
        let order = reset_order();
        let abort = resolve::Order::Abort(folder.clone(), Operation::Rebase);
        let cases = [
            (
                Topic::Abort(abort.clone()),
                Request::Resolve(project(), abort),
            ),
            (
                Topic::DeleteBranch(branch_name("shop-cart")),
                Request::DeleteBranch(
                    project(),
                    branch_name("shop-cart"),
                    oid(4),
                ),
            ),
            (
                Topic::DropStash(stash("form")),
                Request::Stash(project(), Order::Drop(stash("form"))),
            ),
            (
                Topic::RemoveWorktree(folder.clone()),
                Request::RemoveWorktree(project(), folder),
            ),
            (
                Topic::Reset(order.clone()),
                Request::Reset(project(), order),
            ),
        ];
        for (topic, request) in cases {
            let asked = ask(&topic);
            let mut dialog = open(topic);
            receive_plan(&mut dialog);
            // The dialog opens in a frame that has an Enter
            let mut window = show(
                WINDOW,
                (false, dialog),
                |ui, (is_open, shown)| {
                    return is_open.then(|| return shown.show(ui.ctx())).flatten();
                },
            );
            window.state_mut().data.0 = true;
            window.key_down(Key::Enter);
            window.step();
            assert_eq!(
                window.state_mut().answers(),
                Vec::from_iter(asked)
            );
            window.key_down(Key::Enter);
            window.step();
            assert_eq!(
                window.state_mut().answers(),
                [Answer::Run(request)]
            );
        }
    }

    #[test]
    fn enter_in_the_field_confirms_only_a_text() {
        let at = oid(4);
        let cases = [
            (
                Topic::NewWorktree(Place::Commit(at)),
                Request::AddWorktree(
                    project(),
                    Start::Commit {
                        at,
                        name: branch_name("v1"),
                    },
                    WorktreePath::new("/wt/.worktrees/shop/v1"),
                ),
            ),
            (
                Topic::Setting(Field::Create(at, None)),
                Request::Set(
                    project(),
                    Change::Create {
                        at,
                        name: branch_name("v1"),
                    },
                ),
            ),
            (
                Topic::Tag(at),
                Request::Tag(
                    project(),
                    tag::Order {
                        at,
                        name: tag_name("v1"),
                        remote: None,
                    },
                ),
            ),
        ];
        for (topic, request) in cases {
            let mut window = window(topic);
            window.press(Key::Enter);
            assert_eq!(
                window.state_mut().answers(),
                [],
                "no text"
            );
            write(&mut window, "v1");
            window.press(Key::Enter);
            let answers = window.state_mut().answers();
            assert_eq!(
                answers,
                [Answer::Run(request)],
                "the field kept the focus"
            );
        }
    }

    #[test]
    fn esc_and_cancel_close_each_dialog() {
        let topics = [
            Topic::DeleteBranch(branch_name("shop-cart")),
            Topic::DeleteOnRemote(target()),
            Topic::DeleteTag(vec![tag_name("shop-cart")]),
            Topic::Discard(discard_order()),
            Topic::DropStash(stash("form")),
            Topic::ForcePush(branch_name("shop-cart")),
            Topic::NewWorktree(Place::Commit(oid(4))),
            Topic::Pull {
                branch: branch_name("shop-cart"),
                onto: ref_name("refs/remotes/origin/shop-cart"),
            },
            Topic::Rebase {
                branch: branch_name("shop-cart"),
                onto: ref_name("refs/heads/shop"),
            },
            Topic::RemoveWorktree(WorktreePath::new("/wt/shop-cart")),
            Topic::Reset(reset_order()),
            Topic::Rewrite(rewrite_order()),
            Topic::Setting(Field::Origin),
            Topic::Tag(oid(4)),
        ];
        let dialogs = || {
            let options = OptionsDialog::new(&Options::default());
            return topics
                .iter()
                .map(|topic| return (ask(topic), open(topic.clone())))
                .chain([(
                    None,
                    Dialog::Options(Window::new(options)),
                )]);
        };
        for (asked, dialog) in dialogs() {
            let mut window = show(WINDOW, dialog, |ui, shown| {
                return shown.show(ui.ctx());
            });
            window.run_steps(2);
            let answers = window.state_mut().answers();
            assert_eq!(
                answers,
                Vec::from_iter(asked),
                "one time"
            );
            window.press(Key::Escape);
            assert_eq!(
                window.state_mut().answers(),
                [Answer::Close]
            );
        }
        for (_, dialog) in dialogs() {
            let mut window = show(WINDOW, dialog, |ui, shown| {
                return shown.show(ui.ctx());
            });
            window.state_mut().answers();
            window.click_text("Cancel");
            assert_eq!(
                window.state_mut().answers(),
                [Answer::Close]
            );
        }
    }

    fn open(topic: Topic) -> Dialog {
        return Dialog::open(
            &project(),
            &snapshot(),
            &Options::default(),
            topic,
        );
    }

    #[test]
    fn options_are_saved_with_enter() {
        let dialog = OptionsDialog::new(&Options::default());
        let opened = Dialog::Options(Window::new(dialog));
        let mut window = show(WINDOW, opened, |ui, shown| {
            return shown.show(ui.ctx());
        });
        window.press(Key::Enter);
        let saved = Answer::Save(Options::default());
        assert_eq!(window.state_mut().answers(), [saved]);
    }

    fn project() -> ProjectPath {
        return ProjectPath::new(PROJECT);
    }

    fn push_plan() -> ForcePlan {
        return ForcePlan {
            branch: branch_name("shop-cart"),
            commits: 1,
            lost: 1,
            old: oid(3),
            remote: remote_name("origin"),
            tip: oid(4),
        };
    }

    fn rebase_plan() -> Plan {
        return Plan {
            branch: branch_name("shop-cart"),
            onto: ref_name("refs/heads/shop"),
            onto_tip: oid(6),
            pushed: 0,
            skipped: Vec::new(),
            tip: oid(4),
            written: vec!["cart".to_owned()],
        };
    }

    /// Gives its plan to a dialog that waits for one.
    fn receive_plan(dialog: &mut Dialog) {
        let (shop, cart) = (project(), branch_name("shop-cart"));
        match dialog {
            Dialog::Abort(_)
            | Dialog::Conflict(_)
            | Dialog::DeleteTag(_)
            | Dialog::Discard(_)
            | Dialog::DropStash(_)
            | Dialog::Folders(_)
            | Dialog::Options(_)
            | Dialog::RemoveWorktree(_)
            | Dialog::Reset(_)
            | Dialog::Rewrite(_)
            | Dialog::Setting(_)
            | Dialog::Tag(_)
            | Dialog::Worktree(_) => {}
            Dialog::Delete(shown) => {
                let unmerged = Unmerged {
                    count: 1,
                    is_in_main: false,
                    main: "main".to_owned(),
                    skipped: Vec::new(),
                    tip: oid(4),
                };
                shown.content_mut().receive(&shop, &cart, Ok(unmerged));
            }
            Dialog::DeleteOnRemote(shown) => {
                shown.content_mut().receive(&shop, &target(), Ok(remote_plan()));
            }
            Dialog::Push(shown) => shown.content_mut().receive(&shop, &cart, Ok(push_plan())),
            Dialog::Rebase(shown) => {
                let onto = ref_name("refs/heads/shop");
                shown.content_mut().receive(&shop, &cart, &onto, Ok(rebase_plan()));
            }
        }
    }

    fn remote_plan() -> delete_remote_branch::Plan {
        return delete_remote_branch::Plan {
            keeper: None,
            lost: 1,
            target: target(),
            tip: oid(4),
        };
    }

    fn reset_order() -> reset::Order {
        return reset::Order {
            branch: branch_name("shop-cart"),
            target: oid(2),
            tip: oid(4),
        };
    }

    fn rewrite_order() -> rewrite::Order {
        return rewrite::Order {
            branch: branch_name("shop-cart"),
            edit: Edit::MoveUp(oid(3)),
            tip: oid(4),
        };
    }

    #[test]
    fn some_actions_need_a_click() {
        let stop = Stop {
            commit: "Count".to_owned(),
            files: vec![RepoFilePath::new("cart.rs")],
            number: 2,
            total: 3,
        };
        let cart = WorktreePath::new("/wt/shop-cart");
        let rebase = Conflict::of_rebase(cart.clone(), rebase_plan(), &stop);
        let apply = Conflict::of_stash(cart.clone(), stash("form"), &stop.files);
        let cases = [
            (
                Topic::Conflict(rebase),
                "Rebase anyway",
                Request::Resolve(
                    project(),
                    resolve::Order::StartRebase(cart.clone(), rebase_plan()),
                ),
            ),
            (
                Topic::Conflict(apply),
                "Apply anyway",
                Request::Resolve(
                    project(),
                    resolve::Order::ApplyStash(cart, stash("form")),
                ),
            ),
            (
                Topic::DeleteOnRemote(target()),
                "Delete on origin",
                Request::DeleteOnRemote(project(), remote_plan()),
            ),
            (
                Topic::DeleteTag(vec![tag_name("shop-cart")]),
                "Delete",
                Request::DeleteTag(
                    project(),
                    tag::Deletion {
                        name: tag_name("shop-cart"),
                        remote: None,
                    },
                ),
            ),
            (
                Topic::ForcePush(branch_name("shop-cart")),
                "Force push",
                Request::ForcePush(project(), push_plan()),
            ),
            (
                Topic::Rebase {
                    branch: branch_name("shop-cart"),
                    onto: ref_name("refs/heads/shop"),
                },
                "Rebase",
                Request::Rebase(project(), rebase_plan()),
            ),
            (
                Topic::Rewrite(rewrite_order()),
                "Move",
                Request::Rewrite(project(), rewrite_order()),
            ),
        ];
        for (topic, main, request) in cases {
            let mut window = window(topic);
            receive_plan(&mut window.state_mut().data);
            // Only the deletions of a tag and on a remote have a field: the second one comes with the plan
            window.run();
            write(&mut window, "shop-cart");
            for _ in 0..2_u8 {
                window.press(Key::Enter);
                assert_eq!(
                    window.state_mut().answers(),
                    [],
                    "{main}"
                );
            }
            window.click_text(main);
            assert_eq!(
                window.state_mut().answers(),
                [Answer::Run(request)]
            );
        }
    }

    fn target() -> Target {
        return Target {
            branch: branch_name("shop-cart"),
            remote: remote_name("origin"),
        };
    }

    /// The window of a dialog, after its first answer.
    fn window(topic: Topic) -> Harness<'static, Tested<Dialog, Answer>> {
        let mut window = show(WINDOW, open(topic), |ui, shown| {
            return shown.show(ui.ctx());
        });
        window.state_mut().answers();
        return window;
    }

    fn write(
        window: &mut Harness<'_, Tested<Dialog, Answer>>,
        text: &str,
    ) {
        window.event(egui::Event::Text(text.to_owned()));
        window.run();
    }
}
