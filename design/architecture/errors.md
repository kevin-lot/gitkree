# Errors
- Status: applied

Each error is a type with `thiserror`, in the file of its action. `Refusal` is the usual name for the reason
of an action that is refused.

- `branch_move::Refusal` tells why a branch does not move, for all the actions that move one.
- The `Refusal` enums stay apart: they look the same, but they have no common behaviour.
- The message of a variant contains the message of its cause. Show an error with `{error}`, not with its chain
  of sources: the cause would show two times.
- `#[from]` is only for an error type of this project. For the others, write `.map_err(…)`: the line tells
  what failed.
- For a `git2::Error`, the message uses `message()`: its `Display` adds the codes of libgit2.
