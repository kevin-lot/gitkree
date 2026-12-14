# Touchpad scroll
- Date: 2026-12-14
- Status: accepted

## Context
On Wayland, each app calculates how the content continues when the fingers leave the touchpad. winit
and egui do not do it: the content stopped at once. winit also does not tell egui that the events come
from a touchpad. After a rest of the fingers, egui made the moves smooth, as for the wheel of a mouse:
the content was late, and it lost this distance when the fingers left the touchpad.

## Feature
`Touchpad` (`crates/gitkree/src/touchpad.rs`) corrects the events before egui reads them. It applies
to all the lists of the app.

- The content follows the fingers without a delay, also after a rest.
- When the fingers leave the touchpad, the content continues with their last speed, then slows down
  and stops.
- The content does not continue when the fingers rest before they leave.
- A click, a key, a new scroll of the touchpad, or a pointer that moves more than 8 points
  stops the content.
- The zoom (`Ctrl` and the scroll) does not continue.
- The wheel of a mouse does not change.

## Examples
Good: the user swipes fast on a long history. The graph continues for a moment, and a click stops it.

Bad: the user opens a file during the movement, and its diff scrolls.
