# 0041. One element for a text to copy
- Date: 2026-12-23
- Status: accepted

## Context
The short id of a commit and the last `git` command of the footer are two texts that the user copies. A click on the id
copied it, but the command had its own button, and a click on its text did nothing. The tooltip of the command had no
limit: a commit with a long message made it higher than the window.

## Decision
- `button::copy` does all the work: the text with the copy icon after it, the tooltip, the click and the copy. It has no
  background, and a click on the text or on the icon copies.
- The caller gives only its content: the text to show, the full texts of the tooltip, the last line of the tooltip,
  and a callback that gives the text to copy.
- A text without enough space is cut with "…", and its icon stays.
- The tooltip shows each full text, up to 12 lines, and its note under it, such as "run by git". After a space, the
  last line tells what the click copies. The copy always has the full text.

This adds a kind to the buttons of [0038](0038-one-place-for-the-buttons.md).

## Other options
- A tooltip without a limit: the end of a long command goes out of the window, and egui has no scroll in a tooltip.

## Consequences
- A new text to copy uses `button::copy`: it writes no tooltip and no copy of its own.
- The footer shows a notification after a copy, and the short id does not: `button::copy` tells its caller about the
  click.
