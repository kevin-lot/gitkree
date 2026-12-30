//! Finds the lines of a diff that change their place and keep their text, as `git diff --color-moved`. libgit2 does
//! not have it.

use std::collections::HashMap;
use std::ops::Range;

use gitkree_exit::OrNone as _;

use crate::file_diff::Line;
use crate::file_diff::LineKind;

/// A longer line can be cut: the end of its text is not known.
const MAX_LINE_BYTES: usize = 2000;
/// A text that is deleted in more places, such as `}`, does not start the search of a block: it would take too long.
const MAX_PLACES: usize = 64;
/// The letters and the digits of the smallest block, as in git: a `}` or an empty line did not move.
const MIN_BLOCK_CHARS: usize = 20;

/// How the indentation of a line changes. It is the same for all the lines of a block: a line that goes out of a loop
/// is a real change.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shift<'line> {
    /// The deleted line has these characters more.
    Less(&'line str),
    /// The added line has these characters more, or none.
    More(&'line str),
}

impl<'line> Shift<'line> {
    /// None when the two indentations have different characters, such as tabs and spaces.
    fn between(added: &Candidate<'line>, deleted: &Candidate<'line>) -> Option<Self> {
        let more = added.indentation.strip_suffix(deleted.indentation);
        let less = deleted.indentation.strip_suffix(added.indentation);
        return more.map(Self::More).or_else(|| return less.map(Self::Less));
    }
}

/// The same lines in the two versions: their positions in the diff.
struct Block {
    added: Range<usize>,
    deleted: Range<usize>,
}

/// A line of the diff, during the search.
struct Candidate<'line> {
    has_crlf_mark: bool,
    indentation: &'line str,
    is_moved: bool,
    kind: LineKind,
    /// The text after the indentation.
    text: &'line str,
}

impl<'line> Candidate<'line> {
    /// The two lines have the same text, with any indentation.
    fn is_pair(added: &Self, deleted: &Self) -> bool {
        return added.kind == LineKind::Added
            && deleted.kind == LineKind::Deleted
            && added.has_crlf_mark == deleted.has_crlf_mark
            && added.text.len() <= MAX_LINE_BYTES
            && added.text == deleted.text;
    }

    fn new(line: &'line Line) -> Self {
        let text = line.text.trim_start();
        return Self {
            has_crlf_mark: line.has_crlf_mark,
            indentation: line.text.strip_suffix(text).unwrap_or_default(),
            is_moved: false,
            kind: line.kind,
            text,
        };
    }
}

/// Tells for each line if it only moves. A deleted line goes to one place: a second copy of it is a new text.
pub(crate) fn find(lines: &[Line]) -> Vec<bool> {
    let mut candidates: Vec<Candidate<'_>> = lines.iter().map(Candidate::new).collect();
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (position, line) in lines.iter().enumerate() {
        // A blank line does not start a block: it has no indentation to compare
        if line.kind == LineKind::Deleted && !line.text.trim_start().is_empty() {
            places
                .entry(line.text.trim_start())
                .or_default()
                .push(position);
        }
    }
    // For each distance between the two places, the end of the last block that is refused: its other lines give the same
    // block again
    let mut refused: HashMap<usize, usize> = HashMap::new();
    for (position, line) in lines.iter().enumerate() {
        let mut longest: Option<Block> = None;
        let found = places
            .get(line.text.trim_start())
            .filter(|found| return found.len() <= MAX_PLACES);
        for deleted in found.into_iter().flatten() {
            let distance = position.wrapping_sub(*deleted);
            if refused
                .get(&distance)
                .is_some_and(|end| return position < *end)
            {
                continue;
            }
            let length = longest.as_ref().map_or(0, |block| return block.added.len());
            match block_around(&candidates, position, *deleted) {
                Some(block)
                    if !is_large(&candidates, &block) || is_shifted(&candidates, &block) =>
                {
                    refused.insert(distance, block.added.end);
                }
                Some(block) if block.added.len() > length => longest = Some(block),
                None | Some(_) => {}
            }
        }
        for range in longest
            .into_iter()
            .flat_map(|block| return [block.added, block.deleted])
        {
            for candidate in candidates.get_mut(range).into_iter().flatten() {
                candidate.is_moved = true;
            }
        }
    }
    return candidates
        .into_iter()
        .map(|candidate| return candidate.is_moved)
        .collect();
}

/// The lines above and below these two that are also the same. None when these two are different.
fn block_around(candidates: &[Candidate<'_>], added: usize, deleted: usize) -> Option<Block> {
    let shift = Shift::between(
        candidates.get(added).or_none()?,
        candidates.get(deleted).or_none()?,
    )
    .or_none()?;
    let is_same = |new: &Candidate<'_>, old: &Candidate<'_>| {
        // A blank line often has no indentation
        return !new.is_moved
            && !old.is_moved
            && Candidate::is_pair(new, old)
            && (new.text.is_empty() || Shift::between(new, old) == Some(shift));
    };
    let (above_added, below_added) = candidates.split_at_checked(added).or_none()?;
    let (above_deleted, below_deleted) = candidates.split_at_checked(deleted).or_none()?;
    let below = below_added
        .iter()
        .zip(below_deleted)
        .take_while(|(new, old)| return is_same(new, old))
        .count();
    if below == 0 {
        return None;
    }
    let above = above_added
        .iter()
        .rev()
        .zip(above_deleted.iter().rev())
        .take_while(|(new, old)| return is_same(new, old))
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

/// The block touches a moved block in the two places. The two are the parts of one block, and the indentation of this
/// part changes in a different way: this is a real change.
fn is_shifted(candidates: &[Candidate<'_>], block: &Block) -> bool {
    let above = block
        .added
        .start
        .checked_sub(1)
        .zip(block.deleted.start.checked_sub(1));
    let below = Some((block.added.end, block.deleted.end));
    return [above, below]
        .into_iter()
        .flatten()
        .any(|(added, deleted)| {
            return candidates
                .get(added)
                .zip(candidates.get(deleted))
                .is_some_and(|(new, old)| {
                    return new.is_moved && old.is_moved && Candidate::is_pair(new, old);
                });
        });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;
    use std::time::Instant;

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
    fn a_block_with_blank_lines_can_have_a_new_indentation() {
        let diff = "-let total = cart.total_of_items();\n-\n-save(total);\n x\n+\tlet total = cart.total_of_items();\n+\n+\tsave(total);";
        assert_eq!(moved(diff), "mmm mmm");
    }

    #[test]
    fn a_changed_line_in_a_block_is_not_moved() {
        let diff = "-let first = cart.first_item();\n-let a = 1;\n-let last = cart.last_item_of();\n x\n+let first = cart.first_item();\n+let a = 2;\n+let last = cart.last_item_of();";
        assert_eq!(moved(diff), "m.m m.m");
    }

    #[test]
    fn a_line_with_its_own_indentation_is_a_change() {
        let block =
            "-for item in cart.items_of_the_shop:\n-    total += item.price\n-    save(total)\n x";
        for (last, expected) in [
            ("save(total)", "mm. mm."),
            ("    save(total)", "mmm mmm"),
            ("\tsave(total)", "mm. mm."),
        ] {
            let diff = format!(
                "{block}\n+for item in cart.items_of_the_shop:\n+    total += item.price\n+{last}"
            );
            assert_eq!(moved(&diff), expected, "{last:?}");
        }
    }

    #[test]
    fn a_long_block_without_letters_is_compared_one_time() {
        // 13 characters, `#` or `-`: 125 different lines, 64 times each one
        let text = |index: usize| {
            return format!("{:013b}", index % 125)
                .replace('0', "-")
                .replace('1', "#");
        };
        let part = |sign: &str| {
            return (0..8000)
                .map(|index| return format!("{sign}{}\n", text(index)))
                .collect::<String>();
        };
        let diff = format!("{} x\n{}", part("-"), part("+"));
        let start = Instant::now();
        assert!(!moved(diff.trim_end()).contains('m'));
        // Without the refused blocks, it takes minutes. A busy computer can need 15 seconds with them
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn a_long_line_that_leaves_a_loop_is_a_change() {
        let save = "save_the_total_of_the_cart(total)";
        let block = format!(
            "-for item in cart.items_of_the_shop:\n-    total += item.price\n-    {save}\n x"
        );
        let after =
            format!("+for item in cart.items_of_the_shop:\n+    total += item.price\n+{save}");
        assert_eq!(moved(&format!("{block}\n{after}")), "mm. mm.");
        // Alone, the line is a block with a new indentation
        assert_eq!(moved(&format!("-    {save}\n x\n+{save}")), "m m");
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
                    changed: Vec::new(),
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
