# Time marks
- Date: 2026-12-14
- Status: accepted

## Context
Each row of the graph showed the date of its commit. The user had to compare these dates with the
current time to know how old the commits are.

## Feature
A thin horizontal line between two commits shows an age: the commits below it are older. The text of
the age is on the right, below the line. The line and the text are discreet.

### Ages
| Unit | Marks |
|---|---|
| Hours | 1, 12 |
| Days | 1, 3 |
| Weeks | 1, 2 |
| Months | 1, 3, 6 |
| Years | 1, then one for each year |

A month has 30 days and a year has 365 days.

### Place
- The mark is above the first commit that reaches the age. Each age has one mark at most.
- When more than one age starts at the same commit, only the oldest age has a mark.
- The graph is in topological order, so a recent commit can be below the mark of an older age. The
  order does not change: the lines of the graph would cross.
- The marks move with the time, without a load of the project.

### Columns
The text has its column at the right end of the row, always in the view. The tags are before it. The graph does not show the id of the commits:
the details show it.

## Examples
Good: the last commit is 20 minutes old, and the next one is 8 days old. One line is between them,
with the text "1 week ago".

Bad: the same two commits have six lines between them, from "1 hour ago" to "1 week ago".
