# Theme
- Date: 2026-12-22
- Status: accepted

## Context
The app has the colors of a dark and of a light mode, but on Linux it was always dark: the user could not choose, and
the app did not know the theme of the system.

## Feature
The gear at the bottom of the sidebar opens the options. `Theme` has six choices:

| Choice | Theme of the app |
|---|---|
| Auto | The one of the system. It is the default choice. |
| Light | Always light. |
| Dark | Always dark. |
| Auto contrast | The one of the system, with more contrast. |
| Light contrast | Always light, with more contrast. |
| Dark contrast | Always dark, with more contrast. |

- With Auto and Auto contrast, the app follows a change of the system at once, without a restart.
- When the system gives no theme, they are dark.
- The choices are in a list, on the right of `Theme`.
- A click on a choice shows the theme at once. `Save` keeps it. `Cancel` and `Esc` bring the old theme back.
- The choice is for all the projects, and it stays after a restart.
- A theme with more contrast has darker or lighter texts, stronger lines, and a line around the buttons and the
  text fields.
- The branches keep their colors in each theme, but darker in a light one. Their texts are readable: a test checks
  the contrast.

The way to read the theme of the system is in [0027](../decision/0027-read-the-theme-of-the-system.md), and the
colors are in [0028](../decision/0028-themes-with-more-contrast.md).

## Examples
Good: the system becomes light in the morning, and the app too, because the choice is Auto.

Bad: the user tries Light and clicks `Cancel`, and the app stays light.
