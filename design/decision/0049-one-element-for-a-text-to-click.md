# 0049. One element for a text to click
- Date: 2026-12-24
- Status: accepted

## Context
Some texts do an action on a click: the short id of a commit, the id of a parent, the folder and the last `git` command of
the footer. Only the folder had a line under it with the pointer. The title of a commit had a pencil at the end of the
panel, far from a short title, and a click on the title did nothing.

## Decision
`button::Link` draws all of them: a text without a background, and its icon after the last word. The pointer, or
the focus of the keyboard, underlines each line of the text, and gives a stronger color to the icon. The text and the icon are one place to click.

- The title of a commit is one, with the pencil: a click opens the field of the message.
- `button::copy` ([0041](0041-one-element-for-a-text-to-copy.md)) uses it, and adds the tooltip and the copy.

## Other options
- A background under the pointer: it is for a row that a click selects.

## Consequences
- A new text that does an action uses `button::Link`.
- The title of a commit that can change cannot be selected with the mouse: a click opens the field, which has the text.
