//! Finds the characters that change in a line that replaces another one, as `git diff --word-diff`. The comparison is
//! the one of libgit2, with one word on each line.

use std::collections::VecDeque;
use std::ops::Range;

use git2::DiffOptions;
use git2::Patch;
use gitkree_exit::OrError as _;

use crate::file_diff::Line;
use crate::file_diff::LineKind;
use crate::file_diff::Whitespace;

/// Gives the parts of each line that change. A line that replaces no other line, that only moves, or that has almost
/// nothing in common with the other one has none.
pub(crate) fn find(
    lines: &[Line],
    whitespace: Whitespace,
) -> Result<Vec<Vec<Range<usize>>>, git2::Error> {
    let mut found = vec![Vec::new(); lines.len()];
    for pair in pairs(lines) {
        let [old, new] = pair.map(|position| {
            return lines
                .get(position)
                .filter(|line| return !line.is_moved)
                .map_or("", |line| return line.text.as_str());
        });
        if old.is_empty() || new.is_empty() {
            continue;
        }
        let sides = compare([old, new], whitespace).or_error()?;
        for (position, parts) in pair.into_iter().zip(sides) {
            match found.get_mut(position) {
                None => {}
                Some(place) => *place = parts,
            }
        }
    }
    return Ok(found);
}

/// The parts that change in the old text and in the new one.
fn compare(
    texts: [&str; 2],
    whitespace: Whitespace,
) -> Result<[Vec<Range<usize>>; 2], git2::Error> {
    let words = texts.map(words);
    let [old_lines, new_lines] = [0, 1].map(|side: usize| return one_word_on_each_line(texts, &words, side));
    let mut options = DiffOptions::new();
    options.context_lines(0).force_text(true);
    let patch = Patch::from_buffers(
        old_lines.as_bytes(),
        None,
        new_lines.as_bytes(),
        None,
        Some(&mut options),
    )
    .or_error()?;
    let [old_words, new_words] = &words;
    let mut parts = [Vec::new(), Vec::new()];
    for position in 0..patch.num_hunks() {
        let (hunk, _) = patch.hunk(position).or_error()?;
        let ranges = [
            range_of(
                old_words,
                hunk.old_start(),
                hunk.old_lines(),
            ),
            range_of(
                new_words,
                hunk.new_start(),
                hunk.new_lines(),
            ),
        ];
        for (side, range) in parts.iter_mut().zip(without_same_ends(texts, ranges)) {
            side.push(range);
        }
    }
    if !is_similar(texts, &parts) {
        return Ok([Vec::new(), Vec::new()]);
    }
    for (side, text) in parts.iter_mut().zip(texts) {
        side.retain(|range| {
            let part = text_in(text, range);
            return match whitespace {
                Whitespace::Hidden => !part.trim().is_empty(),
                Whitespace::Shown => !part.is_empty(),
            };
        });
    }
    return Ok(parts);
}

/// At least half of the two texts is the same, without the spaces.
fn is_similar(
    texts: [&str; 2],
    parts: &[Vec<Range<usize>>; 2],
) -> bool {
    let count = |text: &str| {
        return text
            .chars()
            .filter(|character| return !character.is_whitespace())
            .count();
    };
    let all: usize = texts.into_iter().map(count).sum();
    let changed: usize = texts
        .into_iter()
        .zip(parts)
        .flat_map(|(text, ranges)| {
            return ranges.iter().map(move |range| return count(text_in(text, range)));
        })
        .sum();
    return changed.saturating_mul(2) <= all;
}

fn is_word(character: char) -> bool {
    return character.is_alphanumeric() || character == '_';
}

fn one_word_on_each_line(
    texts: [&str; 2],
    words: &[Vec<Range<usize>>; 2],
    side: usize,
) -> String {
    return texts
        .get(side)
        .zip(words.get(side))
        .into_iter()
        .flat_map(|(text, ranges)| {
            return ranges.iter().flat_map(|range| return [text_in(text, range), "\n"]);
        })
        .collect();
}

/// The positions of each deleted line and of the added line that replaces it: the split mode shows them on one row.
fn pairs(lines: &[Line]) -> Vec<[usize; 2]> {
    let mut found = Vec::new();
    let mut deleted = VecDeque::new();
    for (position, line) in lines.iter().enumerate() {
        match line.kind {
            LineKind::Added => {
                found.extend(deleted.pop_front().map(|old| return [old, position]));
            }
            LineKind::Context | LineKind::Hunk => deleted.clear(),
            LineKind::Deleted => deleted.push_back(position),
            // A note is about the line above it
            LineKind::Note => {}
        }
    }
    return found;
}

/// The bytes of `count` words. The first word has the number 1, as a line in a diff.
fn range_of(
    words: &[Range<usize>],
    first: u32,
    count: u32,
) -> Range<usize> {
    let [start, length] = [first, count].map(|number| {
        return usize::try_from(number).unwrap_or(usize::MAX);
    });
    let begin = start.saturating_sub(1);
    let found = words.get(begin..begin.saturating_add(length)).unwrap_or_default();
    return found.first().zip(found.last()).map_or(0..0, |(from, to)| {
        return from.start..to.end;
    });
}

fn text_in<'text>(
    text: &'text str,
    range: &Range<usize>,
) -> &'text str {
    return text.get(range.clone()).unwrap_or_default();
}

/// Removes the characters that are the same at the two ends: in `login` and `logout`, only `in` and `out` change.
fn without_same_ends(
    texts: [&str; 2],
    ranges: [Range<usize>; 2],
) -> [Range<usize>; 2] {
    let [old, new] = [0, 1].map(|side: usize| {
        return texts.get(side).zip(ranges.get(side)).map_or("", |(text, range)| {
            return text_in(text, range);
        });
    });
    let start: usize = old
        .chars()
        .zip(new.chars())
        .take_while(|(left, right)| return left == right)
        .map(|(same, _)| return same.len_utf8())
        .sum();
    let [old_rest, new_rest] = [old, new].map(|part| return part.get(start..).unwrap_or_default());
    let end: usize = old_rest
        .chars()
        .rev()
        .zip(new_rest.chars().rev())
        .take_while(|(left, right)| return left == right)
        .map(|(same, _)| return same.len_utf8())
        .sum();
    return ranges.map(|range| {
        return range.start.saturating_add(start)..range.end.saturating_sub(end);
    });
}

/// The words of a text. Each character that is not in a word is alone.
fn words(text: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut is_after_word = false;
    for (start, character) in text.char_indices() {
        let end = start.saturating_add(character.len_utf8());
        match found.last_mut() {
            Some(last) if is_after_word && is_word(character) => last.end = end,
            None | Some(_) => found.push(start..end),
        }
        is_after_word = is_word(character);
    }
    return found;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_compares_each_deleted_line_with_the_added_line_of_its_row() {
        let texts = [
            "-a = 1",
            "-b = 1",
            "\\ no newline",
            "+a = 2",
            "+b = 3",
            "+c = 1",
        ];
        assert_eq!(
            marked(&texts, Whitespace::Shown),
            [
                "-a = [1]",
                "-b = [1]",
                "\\ no newline",
                "+a = [2]",
                "+b = [3]",
                "+c = 1"
            ]
        );
        let apart = ["-a = 1", " ", "+a = 2"];
        assert_eq!(marked(&apart, Whitespace::Shown), apart);
    }

    #[test]
    fn find_gives_nothing_for_a_line_that_moves_or_that_is_different() {
        for texts in [
            ["-a = 1", "~a = 2"],
            ["-print(sum);", "+return sum + tax;"],
        ] {
            assert_eq!(marked(&texts, Whitespace::Shown), texts);
        }
    }

    #[test]
    fn find_gives_only_the_characters_that_change() {
        let cases = [
            [
                "-let tax = sum * 0.2;",
                "+let tax = sum * 0.3;",
                "-let tax = sum * 0.[2];",
                "+let tax = sum * 0.[3];",
            ],
            [
                "-open(user.login_page);",
                "+open(user.logout_page);",
                "-open(user.log[in]_page);",
                "+open(user.log[out]_page);",
            ],
            // Two places, and a part that is only in the new line
            [
                "-total(shop, 1);",
                "+total(shops, 1, true);",
                "-total(shop, 1);",
                "+total(shop[s], 1[, true]);",
            ],
            [
                "-prix = \"été 🦀 1\"",
                "+prix = \"étés 🦀 2\"",
                "-prix = \"été 🦀 [1]\"",
                "+prix = \"été[s] 🦀 [2]\"",
            ],
        ];
        for [old, new, old_marked, new_marked] in cases {
            assert_eq!(
                marked(&[old, new], Whitespace::Shown),
                [old_marked, new_marked]
            );
        }
    }

    #[test]
    fn find_gives_the_spaces_only_when_the_diff_shows_them() {
        let texts = ["-  a = 1", "+    a = 2"];
        assert_eq!(
            marked(&texts, Whitespace::Shown),
            ["-  a = [1]", "+  [  ]a = [2]"]
        );
        assert_eq!(
            marked(&texts, Whitespace::Hidden),
            ["-  a = [1]", "+    a = [2]"]
        );
    }

    /// The lines of a diff: the first character is the sign, and `~` is a line that only moves.
    fn lines(texts: &[&str]) -> Vec<Line> {
        return texts
            .iter()
            .map(|text| {
                let (sign, rest) = text.split_at(1);
                return Line {
                    changed: Vec::new(),
                    has_crlf_mark: false,
                    is_moved: sign == "~",
                    kind: match sign {
                        "+" | "~" => LineKind::Added,
                        "-" => LineKind::Deleted,
                        "\\" => LineKind::Note,
                        _ => LineKind::Context,
                    },
                    new_number: None,
                    old_number: None,
                    text: rest.to_owned(),
                };
            })
            .collect();
    }

    /// The lines, with their changed parts between brackets.
    fn marked(
        texts: &[&str],
        whitespace: Whitespace,
    ) -> Vec<String> {
        let found = find(&lines(texts), whitespace).unwrap();
        return texts
            .iter()
            .zip(found)
            .map(|(text, parts)| {
                let (sign, rest) = text.split_at(1);
                let mut shown = rest.to_owned();
                for part in parts.iter().rev() {
                    shown.insert(part.end, ']');
                    shown.insert(part.start, '[');
                }
                return format!("{sign}{shown}");
            })
            .collect();
    }
}
