# Roadmap

The next steps, in this order. A write of the repository needs a decision record first.

## One type for each concept
An analysis of the code by concept, not by similar lines (2026-12-23). A concept gets a type only when it has
data **and** a behaviour. One pull request for each item, and no change of the behaviour of the app.

1. **Text to copy** (`button::copy`, [0041](decision/0041-one-element-for-a-text-to-copy.md)): the text, its
   tooltip, the click and the copy. The code is written.
2. **Screen of a test** ([0044](decision/0044-egui-kittest-for-the-tests-of-the-ui.md)): `egui_kittest`, the library of
   egui, shows the frames and plays the mouse and the keyboard. `screen.rs` adds what the app needs. The code is
   written. The tests of the next items do not depend on the structure of the code.
3. **Report of an action**: success or error, the text and the undo. `report.rs` has the type and one function for each
   action, which reads the result one time. The code is written.
4. **Dialog**: the window, Esc, and the rule for Enter. The line of its buttons is done
   ([0042](decision/0042-one-line-of-buttons-to-confirm.md)). Now 11 files have the same
   `show`, and `dialog.rs` has one more function for each of them. Two parts have their own type:
   - **Plan to confirm**: it waits, it is refused, or it is ready. Four dialogs have it: delete a branch, delete it
     on a remote, force push, rebase.
   - **Name to write**: the field, its focus, and Enter with a name that is not valid. Three dialogs have it:
     settings, tag, worktree.
5. **Data that loads**: it loads, it has an error, or it is ready. Now there are three enums (`RepoState`,
   `FilesState`, `DiffState`), and `app.rs` has the same `match` 12 times to get the snapshot of a project.
6. **Action on a project**: `ProjectAction` copies the 8 cases of `ItemAction` only to add the project. A drop has
   two types for one idea, `Offer` and `Zone`: a label, a color, and what it does or why it cannot.
7. **Message of a commit**: the text field of several lines, its height, its focus and its button. The commit form
   and the edit of a message have `message_field.rs`. The dialog that changes the history still has its own.
8. **Move of a branch** (core): the branch, its old commit, its new commit and the text of the reflog.
   `rebase::finish` already does it for 5 actions, but it is in `rebase.rs`, and `reset.rs` has its own copy of the
   lock and of the check.

Do not group these. They look the same, but they have no common behaviour:
- the `Refusal` enums of the core: each one lists the errors of its own function;
- the functions of `report.rs`: each one is a different sentence;
- the functions of `git_command.rs`: each one is a different command;
- two lines that are the same in some places, such as a weak label or a red text.

## Docs
9. **Make the docs shorter**: `design/decision` and `design/feature` have 74 files and 3000 lines. Look for the
   facts that are in more than one file, the decisions that a newer one replaces without a link, and the files that are
   too small to be alone. The text of an accepted decision does not change: choose first what to do with the old ones.
   `doc/usage.md` (361 lines) and `.memory/` are part of the pass.

## Branches, search and history
10. **Search with Ctrl+F.** The core part is on the branch `feat/history-search`: the search bar of
   the app is next.
11. **Load the history progressively**, past the maximum number of commits ([limits](limits.md)).

## Later
12. **Clean the merged worktrees**: the app offers to remove the worktrees whose branch is merged
   into the main branch.
13. **Delete tag…** in the menu of a commit.
14. **Stash**: the list of the stashes and their diff. Read only.
15. **Find a deleted worktree** without a change in the `.git` folder ([limits](limits.md)).
16. **Release the app for macOS**: a CI job that makes the [package](architecture.md#packages),
    signed and notarized.

## To discuss first
These items change the role of the app.

