//! Finds the lines of a diff that change their place and keep their text, as `git diff --color-moved`. libgit2 does
//! not have it.

use std::collections::HashMap;
use std::ops::Range;

use gitkree_exit::OrNone as _;

use crate::file_diff::{
    Line,
    LineKind,
};

/// A longer line can be cut: the end of its text is not known.
const MAX_LINE_BYTES: usize = 2000;
/// A text that is deleted in more places, such as `}`, does not start the search of a block: it would take too long.
const MAX_PLACES: usize = 64;
/// The letters and the digits of the smallest block, as in git: a `}` or an empty line did not move.
const MIN_BLOCK_CHARS: usize = 20;

/// The same lines in the two versions: their positions in the diff.
struct Block {
    added: Range<usize>,
    deleted: Range<usize>,
}

/// A line of the diff, during the search.
struct Candidate<'line> {
    has_crlf_mark: bool,
    is_moved: bool,
    kind: LineKind,
    /// The text without its indentation: a block that moves can have a new one.
    text: &'line str,
}

impl<'line> Candidate<'line> {
    /// The two lines have the same text, and no other block has them.
    fn is_pair(added: &Self, deleted: &Self) -> bool {
        return added.kind == LineKind::Added
            && deleted.kind == LineKind::Deleted
            && !added.is_moved
            && !deleted.is_moved
            && added.has_crlf_mark == deleted.has_crlf_mark
            && added.text.len() <= MAX_LINE_BYTES
            && added.text == deleted.text;
    }

    fn new(line: &'line Line) -> Self {
        return Self {
            has_crlf_mark: line.has_crlf_mark,
            is_moved: false,
            kind: line.kind,
            text: line.text.trim_start(),
        };
    }
}

/// Tells for each line if it only moves. A deleted line goes to one place: a second copy of it is a new text.
pub(crate) fn find(lines: &[Line]) -> Vec<bool> {
    let mut candidates: Vec<Candidate<'_>> = lines.iter().map(Candidate::new).collect();
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (position, line) in lines.iter().enumerate() {
        if line.kind == LineKind::Deleted {
            places
                .entry(line.text.trim_start())
                .or_default()
                .push(position);
        }
    }
    for (position, line) in lines.iter().enumerate() {
        let longest = places
            .get(line.text.trim_start())
            .filter(|found| return found.len() <= MAX_PLACES)
            .into_iter()
            .flatten()
            .filter_map(|deleted| return block_around(&candidates, position, *deleted))
            // The first one of the longest blocks
            .rev()
            .max_by_key(|block| return block.added.len());
        match longest {
            Some(block) if is_large(&candidates, &block) => {
                for range in [block.added, block.deleted] {
                    for candidate in candidates.get_mut(range).into_iter().flatten() {
                        candidate.is_moved = true;
                    }
                }
            }
            None | Some(_) => {}
        }
    }
    return candidates
        .into_iter()
        .map(|candidate| return candidate.is_moved)
        .collect();
}

/// The lines above and below these two that are also the same. None when these two are different.
fn block_around(candidates: &[Candidate<'_>], added: usize, deleted: usize) -> Option<Block> {
    let (above_added, below_added) = candidates.split_at_checked(added).or_none()?;
    let (above_deleted, below_deleted) = candidates.split_at_checked(deleted).or_none()?;
    let below = below_added
        .iter()
        .zip(below_deleted)
        .take_while(|(new, old)| return Candidate::is_pair(new, old))
        .count();
    if below == 0 {
        return None;
    }
    let above = above_added
        .iter()
        .rev()
        .zip(above_deleted.iter().rev())
        .take_while(|(new, old)| return Candidate::is_pair(new, old))
        .count();
    let around = |position: usize| {
        return position.saturating_sub(above)..position.saturating_add(below);
    };
    return Some(Block {
        added: around(added),
        deleted: around(deleted),
    });
}

/// The block has enough text: it is not the same by chance.
fn is_large(candidates: &[Candidate<'_>], block: &Block) -> bool {
    return candidates
        .get(block.added.clone())
        .into_iter()
        .flatten()
        .flat_map(|candidate| return candidate.text.chars())
        .filter(|character| return character.is_alphanumeric())
        .nth(MIN_BLOCK_CHARS.saturating_sub(1))
        .is_some();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_can_have_a_new_indentation() {
        let diff = "-fn total(cart: &Cart) {\n-    cart.sum()\n-}\n x\n+    fn total(cart: &Cart) {\n+        cart.sum()\n+    }";
        assert_eq!(moved(diff), "mmm mmm");
    }

    #[test]
    fn a_block_keeps_its_lines_that_are_everywhere() {
        let closes = "-}\n".repeat(MAX_PLACES);
        let diff = format!(
            "{closes} x\n-}}\n-let total = cart.sum_of_items();\n-}}\n x\n+}}\n+let total = cart.sum_of_items();\n+}}"
        );
        let expected = format!("{} mmm mmm", ".".repeat(MAX_PLACES));
        assert_eq!(moved(&diff), expected);
    }

    #[test]
    fn a_changed_line_in_a_block_is_not_moved() {
        let diff = "-let first = cart.first_item();\n-let a = 1;\n-let last = cart.last_item_of();\n x\n+let first = cart.first_item();\n+let a = 2;\n+let last = cart.last_item_of();";
        assert_eq!(moved(diff), "m.m m.m");
    }

    #[test]
    fn a_new_line_ending_or_a_cut_line_is_not_a_move() {
        let text = "let first = cart.first_item();";
        let mut lines = lines(&format!("-{text}\n+{text}"));
        lines[0].has_crlf_mark = true;
        assert_eq!(find(&lines), [false, false]);
        let cut = "a".repeat(MAX_LINE_BYTES + 1);
        assert_eq!(moved(&format!("-{cut}\n+{cut}")), "..");
    }

    #[test]
    fn a_second_copy_is_a_new_text() {
        let text = "let first = cart.first_item();";
        assert_eq!(
            moved(&format!("-{text}\n x\n+{text}\n x\n+{text}")),
            "m m ."
        );
    }

    #[test]
    fn a_short_block_is_not_a_move() {
        assert_eq!(moved("-}\n-\n-return 1;\n x\n+}\n+\n+return 1;"), "... ...");
    }

    /// The lines of a diff: the first character is the sign.
    fn lines(diff: &str) -> Vec<Line> {
        return diff
            .split('\n')
            .map(|line| {
                let (sign, text) = line.split_at(1);
                return Line {
                    has_crlf_mark: false,
                    is_moved: false,
                    kind: match sign {
                        "+" => LineKind::Added,
                        "-" => LineKind::Deleted,
                        _ => LineKind::Context,
                    },
                    new_number: None,
                    old_number: None,
                    text: text.to_owned(),
                };
            })
            .collect();
    }

    /// For each line: `m` when it moves, `.` when it changes, and a space for the context.
    fn moved(diff: &str) -> String {
        let shown = lines(diff);
        return find(&shown)
            .into_iter()
            .zip(&shown)
            .map(|(is_moved, line)| match (is_moved, line.kind) {
                (true, _) => return 'm',
                (false, LineKind::Context) => return ' ',
                (false, _) => return '.',
            })
            .collect();
    }

    #[test]
    fn the_longest_block_wins() {
        let (first, second) = ("let first = cart.first_item();", "let b = 2;");
        let diff = format!("-{first}\n x\n-{first}\n-{second}\n x\n+{first}\n+{second}");
        assert_eq!(moved(&diff), ". mm mm");
    }
}
