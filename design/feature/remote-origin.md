# Remote origin
- Date: 2026-12-19
- Status: accepted

## Context
A repository moves, or starts without a remote. The URL of `origin` needed a terminal.

## Feature
The word "edit url" shows on the title of `origin`, in the sidebar, when the pointer is on it. Without `origin`, the
line of the open project has the word "add origin". The two words open a dialog with the URL of `origin`:
see [0004](../decision/0004-write-the-settings-of-the-branches.md).

- The field is empty when `origin` does not exist. "Save" then creates it.
- A separate push URL (`remote.origin.pushurl`) stays the same, as with `git remote set-url`.
- The app does not test the URL: it does not use the network.
- The branches `origin/*` stay the old ones until the next [fetch](remote-fetch.md).
- A [notification](notifications.md) gives the result, without the URL: it can have a password.

## Examples
Good: the user puts the SSH URL in place of the HTTPS one, then clicks "fetch".

Bad: the notification shows `https://me:password@…`.
