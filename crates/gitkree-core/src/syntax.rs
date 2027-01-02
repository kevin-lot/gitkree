//! The words of the code that have a color: keywords, texts, comments. It reads all the file: it runs in a thread of
//! its own.

use std::ops::Range;
use std::path::Path;
use std::sync::LazyLock;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;

use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;
use syntect::parsing::ParseState;
use syntect::parsing::Scope;
use syntect::parsing::ScopeStack;
use syntect::parsing::SyntaxReference;
use syntect::parsing::SyntaxSet;
use two_face::syntax;

use crate::changes::ChangeSet;
use crate::changes::ChangedFile;
use crate::file_diff;
use crate::file_diff::Context;
use crate::file_diff::DiffError;
use crate::file_diff::FileDiff;
use crate::file_diff::Line;
use crate::file_diff::LineKind;
use crate::file_diff::MAX_LINE_CHARS;
use crate::file_diff::View;
use crate::file_diff::Whitespace;
use crate::paths::ProjectPath;

static GRAMMARS: LazyLock<SyntaxSet> = LazyLock::new(syntax::extra_newlines);

const KINDS: &[Names] = &[
    Names {
        kind: None,
        scopes: &[
            "meta.embedded",
            "meta.interpolation",
            "source",
            "text",
            "variable.other",
        ],
    },
    Names {
        kind: Some(WordKind::Comment),
        scopes: &[
            "comment",
            "punctuation.definition.comment",
        ],
    },
    Names {
        kind: Some(WordKind::Constant),
        scopes: &[
            "constant",
            "entity.name.constant",
            "entity.name.section",
            "markup.heading",
            "markup.raw",
            "support",
            "variable.language",
            "variable.other.constant",
        ],
    },
    Names {
        kind: Some(WordKind::Entity),
        scopes: &[
            "entity",
            "support.function",
            "support.macro",
            "variable.annotation",
            "variable.function",
        ],
    },
    Names {
        kind: Some(WordKind::Keyword),
        scopes: &["keyword", "storage"],
    },
    Names {
        kind: Some(WordKind::Regex),
        scopes: &["markup.quote", "string.regexp"],
    },
    Names {
        kind: Some(WordKind::Tag),
        scopes: &[
            "entity.name.tag",
            "support.type.property-name",
        ],
    },
    Names {
        kind: Some(WordKind::Text),
        scopes: &["storage.type.string", "string"],
    },
    Names {
        kind: Some(WordKind::Variable),
        scopes: &[
            "support.class",
            "support.type",
            "variable",
        ],
    },
];

/// The kinds of the names that the grammars give, as on GitHub. The longest name that matches wins.
static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    return KINDS
        .iter()
        .flat_map(|names| {
            return names.scopes.iter().filter_map(|name| {
                let scope = Scope::new(name).ok().or_none()?;
                return Some(Rule {
                    kind: names.kind,
                    scope,
                });
            });
        })
        .collect();
});

/// The kind of a word gives its color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordKind {
    Comment,
    /// A number, `true`, `null`, or a name of the language.
    Constant,
    /// The name of a function, or a name where the code declares it.
    Entity,
    Keyword,
    Regex,
    /// The name of an element or of a key: HTML, TOML, YAML.
    Tag,
    /// A text between quotes.
    Text,
    /// A type or a parameter.
    Variable,
}

/// The words of the two versions of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Syntax {
    /// For each line of the new text, its words.
    new: Vec<Vec<Word>>,
    /// For each line of the old text, its words.
    old: Vec<Vec<Word>>,
}

impl Syntax {
    /// The words of a line of the diff that have a color, from the left. The other words have the color of the text.
    #[must_use = "it only calculates a value"]
    pub fn words(
        &self,
        line: &Line,
    ) -> &[Word] {
        let (side, number) = match line.kind {
            LineKind::Added | LineKind::Context => (&self.new, line.new_number),
            LineKind::Deleted => (&self.old, line.old_number),
            LineKind::Hunk | LineKind::Note => return &[],
        };
        return number
            .and_then(|found| return usize::try_from(found).ok())
            .and_then(|found| return found.checked_sub(1))
            .and_then(|position| return side.get(position))
            .map_or(&[], Vec::as_slice);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub kind: WordKind,
    /// The bytes of the word in the line.
    pub range: Range<usize>,
}

struct Names {
    kind: Option<WordKind>,
    scopes: &'static [&'static str],
}

struct Rule {
    kind: Option<WordKind>,
    scope: Scope,
}

/// Finds the words of a file of a change set. A file in an unknown language has none. It ends early after `stop`.
///
/// # Errors
/// When the repository cannot be read, or when the file has no change.
pub fn read(
    project: &ProjectPath,
    change_set: &ChangeSet,
    file: &ChangedFile,
    stop: &AtomicBool,
) -> Result<Syntax, DiffError> {
    // A comment can start far above the changes
    let view = View {
        context: Context::File,
        whitespace: Whitespace::Shown,
    };
    let lines = match file_diff::read(project, change_set, file, view).or_error()? {
        FileDiff::Binary
        | FileDiff::NewType
        | FileDiff::Repository
        | FileDiff::SameText
        | FileDiff::TooLarge
        | FileDiff::Whitespace => return Ok(Syntax::default()),
        FileDiff::Text(text) => text.lines,
    };
    let old_path = file.old_path.as_ref().unwrap_or(&file.path);
    let has_deleted = lines.iter().any(|line| return line.kind == LineKind::Deleted);
    // Only the deleted lines show the old text
    let old = side(&lines, LineKind::Deleted).filter(|_| return has_deleted);
    // The grammars are slow: 1 s for 6000 lines
    return Ok(thread::scope(|scope| {
        let old_words = scope.spawn(|| return words(old_path.as_path(), old, stop));
        return Syntax {
            new: words(
                file.path.as_path(),
                side(&lines, LineKind::Added),
                stop,
            ),
            old: old_words.join().unwrap_or_default(),
        };
    }));
}

/// The language of a file, from its name or from its first line.
fn grammar(
    path: &Path,
    first_line: &str,
) -> Option<&'static SyntaxReference> {
    let texts = [path.file_name(), path.extension()];
    return texts
        .into_iter()
        .flatten()
        .filter_map(|text| return text.to_str())
        .find_map(|text| return GRAMMARS.find_syntax_by_extension(text))
        .or_else(|| return GRAMMARS.find_syntax_by_first_line(first_line));
}

/// The kind of the word that has these names. The last one is the most precise.
fn kind(scopes: &ScopeStack) -> Option<WordKind> {
    return scopes
        .as_slice()
        .iter()
        .rev()
        .find_map(|scope| {
            return RULES
                .iter()
                .filter(|rule| return rule.scope.is_prefix_of(*scope))
                .max_by_key(|rule| return rule.scope.len());
        })
        .and_then(|rule| return rule.kind);
}

/// The words of a line. None when the grammar has an error.
fn line_words(
    line: &str,
    state: &mut ParseState,
    scopes: &mut ScopeStack,
) -> Option<Vec<Word>> {
    // The grammars need the end of the line
    let operations = state.parse_line(&format!("{line}\n"), &GRAMMARS).ok().or_none()?;
    let mut found: Vec<Word> = Vec::new();
    let mut start = 0;
    let mut add = |end: usize, names: &ScopeStack| {
        let range = start..end.min(line.len());
        start = range.end;
        let word_kind = match kind(names).filter(|_| return !range.is_empty()) {
            None => return,
            Some(word_kind) => word_kind,
        };
        let same = found
            .last_mut()
            .filter(|last| return last.kind == word_kind && last.range.end == range.start);
        match same {
            None => found.push(Word { kind: word_kind, range }),
            Some(last) => last.range.end = range.end,
        }
    };
    for (end, operation) in &operations {
        add(*end, scopes);
        scopes.apply(operation).ok().or_none()?;
    }
    add(line.len(), scopes);
    return Some(found);
}

/// The lines of a version of the file: the ones of this kind, and the ones that do not change.
fn side(
    lines: &[Line],
    changed: LineKind,
) -> impl Iterator<Item = &str> {
    return lines
        .iter()
        .filter(move |line| return line.kind == changed || line.kind == LineKind::Context)
        .map(|line| return line.text.as_str());
}

/// The words of each line of a text.
fn words<'text>(
    path: &Path,
    lines: impl Iterator<Item = &'text str>,
    stop: &AtomicBool,
) -> Vec<Vec<Word>> {
    let mut found = Vec::new();
    let mut rest = lines.peekable();
    let language = rest.peek().and_then(|first| return grammar(path, first));
    let mut state = match language {
        None => return found,
        Some(known) => ParseState::new(known),
    };
    let mut scopes = ScopeStack::new();
    for line in rest.take_while(|_| return !stop.load(Ordering::Relaxed)) {
        let (old_state, old_scopes) = (state.clone(), scopes.clone());
        match line_words(line, &mut state, &mut scopes) {
            // The state is lost: the next lines have no color
            None => return found,
            Some(line_found) => found.push(line_found),
        }
        // The end of a cut line is lost, with the quote that closes its text
        if line.chars().nth(MAX_LINE_CHARS).is_some() {
            (state, scopes) = (old_state, old_scopes);
        }
    }
    return found;
}

#[cfg(test)]
mod tests {
    use std::fs;

    use two_face::acknowledgement;

    use super::*;
    use crate::changes::ChangeKind;
    use crate::fixture::history;
    use crate::paths::RepoFilePath;

    const LICENSES: &str = "../gitkree/grammars/LICENSES.md";

    /// A line of a file, and its words with their kinds.
    struct Case {
        expected: &'static str,
        file: &'static str,
        text: &'static str,
    }

    #[test]
    fn a_comment_that_starts_above_the_change_has_its_color() {
        let start = format!("/*\n{}", "let a = 1;\n".repeat(20));
        let found = changed(
            &format!("{start}old */\n"),
            &format!("{start}new */\n"),
        );
        let line = |kind: LineKind| {
            return Line {
                changed: Vec::new(),
                has_crlf_mark: false,
                is_moved: false,
                kind,
                new_number: Some(22),
                old_number: Some(22),
                text: String::new(),
            };
        };
        let comment = [Word {
            kind: WordKind::Comment,
            range: 0..6,
        }];
        assert_eq!(
            found.words(&line(LineKind::Added)),
            comment
        );
        assert_eq!(
            found.words(&line(LineKind::Deleted)),
            comment
        );
        assert_eq!(found.words(&line(LineKind::Hunk)), []);
    }

    #[test]
    fn a_line_that_is_cut_does_not_change_the_colors_of_the_next_ones() {
        let long = format!(
            "let a = \"{}\";\n",
            "b".repeat(MAX_LINE_CHARS)
        );
        let found = changed("", &format!("{long}fn price() {{}}\n"));
        let kinds: Vec<WordKind> = found.new[1].iter().map(|word| return word.kind).collect();
        assert_eq!(
            kinds,
            [WordKind::Keyword, WordKind::Entity]
        );
    }

    #[test]
    fn a_new_file_has_no_old_word() {
        let lines = words(
            Path::new("cart.rs"),
            ["let a = 1;"].into_iter(),
            &running(),
        );
        assert_eq!(lines.len(), 1);
        assert_eq!(
            words(
                Path::new("cart.rs"),
                [].into_iter(),
                &running()
            ),
            Vec::<Vec<Word>>::new()
        );
    }

    /// The words of `cart.rs` in a commit that changes its text.
    fn changed(
        old: &str,
        new: &str,
    ) -> Syntax {
        let test = history();
        let [_, second] = test.commits;
        let commit = |text: &str, parent: git2::Oid| {
            let mut index = test.repo.index().unwrap();
            fs::write(test.dir.path().join("cart.rs"), text).unwrap();
            index.add_path(Path::new("cart.rs")).unwrap();
            let tree = test.repo.find_tree(index.write_tree().unwrap()).unwrap();
            let above = test.repo.find_commit(parent).unwrap();
            let author = above.author();
            return test
                .repo
                .commit(
                    None,
                    &author,
                    &author,
                    "cart",
                    &tree,
                    &[&above],
                )
                .unwrap();
        };
        let last = commit(new, commit(old, second));
        let file = ChangedFile {
            kind: ChangeKind::Modified,
            old_path: None,
            path: RepoFilePath::new("cart.rs"),
        };
        let project = ProjectPath::new(test.dir.path());
        return read(
            &project,
            &ChangeSet::Commit(last),
            &file,
            &running(),
        )
        .unwrap();
    }

    #[test]
    fn each_language_gives_the_kinds_of_its_words() {
        let cases = [
            Case {
                expected: "keyword:pub|keyword:fn|entity:price|variable:cart|keyword:&",
                file: "cart.rs",
                text: "pub fn price(cart: &Cart) {",
            },
            Case {
                expected: "keyword:=|entity:rate_of|text:\"é\"|comment:// é",
                file: "cart.rs",
                text: "rate = rate_of(\"é\"); // é",
            },
            Case {
                expected: "keyword:val|keyword:=|constant:null",
                file: "Cart.kt",
                text: "val a = null",
            },
            Case {
                expected: "keyword:final|variable:Cart|keyword:=|constant:1",
                file: "cart.dart",
                text: "final Cart a = 1;",
            },
            Case {
                expected: "tag:name|text:\"shop\"",
                file: "Cargo.toml",
                text: "name = \"shop\"",
            },
            Case {
                expected: "keyword:FROM",
                file: "Dockerfile",
                text: "FROM rust",
            },
            Case {
                expected: "comment:#!/bin/bash",
                file: "deploy",
                text: "#!/bin/bash",
            },
            Case {
                expected: "",
                file: "notes.unknown",
                text: "let a = 1;",
            },
        ];
        for Case { expected, file, text } in cases {
            let found = words(
                Path::new(file),
                [text].into_iter(),
                &running(),
            );
            let shown: Vec<String> = found
                .iter()
                .flatten()
                .map(|word| {
                    let name = format!("{:?}", word.kind).to_lowercase();
                    return format!(
                        "{name}:{}",
                        text.get(word.range.clone()).unwrap().trim()
                    );
                })
                .collect();
            assert_eq!(shown.join("|"), expected, "{file}");
        }
    }

    fn running() -> AtomicBool {
        return AtomicBool::new(false);
    }

    #[test]
    fn the_licenses_of_the_grammars_are_in_the_packages() {
        let mut expected = "# Licenses of the grammars\n\nThe app contains these grammars, with the colors of the \
            code. The crate `two-face` gives this text.\n\n"
            .to_owned();
        for license in acknowledgement::listing().for_syntaxes() {
            license.write_md(&mut expected);
        }
        if fs::read_to_string(LICENSES).unwrap_or_default() != expected {
            fs::write(LICENSES, expected).unwrap();
            panic!("the grammars are new, and {LICENSES} is written again: commit it");
        }
    }

    #[test]
    fn the_names_of_the_kinds_are_correct() {
        let count: usize = KINDS.iter().map(|names| return names.scopes.len()).sum();
        assert_eq!(RULES.len(), count);
    }

    #[test]
    fn words_stops_early() {
        let lines = ["let a = 1;"; 3].into_iter();
        assert_eq!(
            words(
                Path::new("cart.rs"),
                lines,
                &AtomicBool::new(true)
            ),
            Vec::<Vec<Word>>::new()
        );
    }
}
