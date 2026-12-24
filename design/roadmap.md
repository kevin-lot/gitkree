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
4. **Dialog** ([0045](decision/0045-one-window-for-the-dialogs.md)): `Window` has the title, the buttons, Esc and the
   rule for Enter, and `Answer` is what the app does. `Planned` is a plan to confirm, and `NameField` a name to write.
   The code is written.
5. **Data that loads** ([0046](decision/0046-one-type-for-the-data-that-loads.md)): `Loaded` loads, has an error, or is
   ready. `Projects` gives the snapshot of a project in one call. The code is written.
6. **Action on a project** ([0047](decision/0047-one-type-for-the-actions-on-a-project.md)): the panels give a
   `ProjectAction`, and `run` does it. `Offer` is a drop: a label, a color, and the action or the reason of the refusal.
   The code is written.
7. **Message of a commit** ([0050](decision/0050-one-field-for-the-message-of-a-commit.md)): the text
   field of several lines, its height, its focus and Ctrl+Enter. `MessageField` is in the commit form, in the edit of a
   message, and in the dialog of a squash or of a revert. The code is written.
8. **Move of a branch** (core, [0051](decision/0051-one-type-for-the-move-of-a-branch.md)): the branch, its old commit,
   its new commit and the text of the reflog. `BranchMove` does it for the 6 actions that move a branch, with the files
   of the worktree or without them. The code is written.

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

