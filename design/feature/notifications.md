# Notifications
- Date: 2026-12-15
- Status: accepted

## Context
The result of a switch was a message in the toolbar, with a cross to close it. It took the space of
the summary of the project, it stayed until the next action, and a second message replaced the
first one. The message "Switching to …" told the user what they had just done.

## Feature
A notification is a card at the bottom right of the window, above the panels and above the
footer.

### The card
- The name of the project, small and gray.
- The text. An error is red.
- A bar at the bottom shows the time that is left.

### The time
| Kind | Time on the screen |
|---|---|
| Information | 5 s |
| Error | 10 s |

- The pointer on the card stops the time. The time continues when the pointer leaves the card.
- The card has no cross: it goes away at the end of its time.

### Undo
The notification of a rebase, of a cherry-pick, of a reset and of a [commit action](commit-actions.md) has the button
"undo". It puts the branch back at its old commit, and the card goes away.

- The card stays 10 s, as an error.
- The undo is refused when the branch moved in the meantime, or when its worktree has changes that are not committed.
- The undo of a reset is a soft reset: the staged files stay.
- An undo has no "undo".

### The queue
- One card at a time, for all the projects.
- The next notification comes at the same place when the card goes away, with all its time.
- Each notification shows, also when it has the same text as the one before it.

### The notifications
- The result of a [switch](branch-switch.md): "Switched to …" (information), or the reason of the
  refusal (error).
- An action of the user does not give a notification when it starts: the user knows it.

## Examples
- Good: two switches are refused one after the other. The first refusal shows for 10 s, then the
  second one takes its place for 10 s.
- Good: the user reads a long error. The pointer is on the card, so the card stays.
- Bad: the second refusal replaces the first one before the user reads it.
