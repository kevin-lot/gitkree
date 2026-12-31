//! The people of a commit. Git keeps an author and a committer. The co-authors are a convention: each
//! one has a trailer at the end of the message, `Co-authored-by: Name <email>`.

use git2::Signature;

/// The key of the trailer of a co-author. The letters can be small or capital.
const CO_AUTHOR_KEY: &str = "Co-authored-by";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    pub email: String,
    pub name: String,
}

impl Person {
    pub(crate) fn from_signature(signature: &Signature<'_>) -> Self {
        return Self {
            email: signature.email().unwrap_or("").to_owned(),
            name: signature.name().unwrap_or("?").to_owned(),
        };
    }

    /// Reads `Name <email>`. Without an email, all the text is the name.
    fn parse(text: &str) -> Self {
        let (name, email) = text.rsplit_once('<').unwrap_or((text, ""));
        return Self {
            email: email.trim().trim_end_matches('>').to_owned(),
            name: name.trim().to_owned(),
        };
    }
}

/// The body of a message, and the co-authors that its trailers give.
pub(crate) struct SplitBody {
    /// Each one has only one place in the list.
    pub co_authors: Vec<Person>,
    /// The body without their trailers.
    pub description: String,
}

/// Takes the co-authors out of the body of a message. libgit2 finds the trailers: before a `---` line,
/// and with their continuation lines.
pub(crate) fn split_co_authors(
    message: &str,
    body: &str,
) -> SplitBody {
    let trailers = match git2::message_trailers_bytes(message) {
        Err(_) => {
            return SplitBody {
                co_authors: Vec::new(),
                description: body.to_owned(),
            };
        }
        Ok(trailers) => trailers,
    };
    let values: Vec<String> = trailers
        .iter()
        .filter(|(key, _)| return key.eq_ignore_ascii_case(CO_AUTHOR_KEY.as_bytes()))
        .map(|(_, value)| return String::from_utf8_lossy(value).into_owned())
        .collect();
    let mut people: Vec<Person> = Vec::new();
    for person in values.iter().map(|value| return Person::parse(value)) {
        if !people.contains(&person) {
            people.push(person);
        }
    }
    return SplitBody {
        co_authors: people,
        description: without_trailers(body, values.len()),
    };
}

fn is_co_author(line: &str) -> bool {
    return line
        .split_once(':')
        .is_some_and(|(key, _)| return key.trim().eq_ignore_ascii_case(CO_AUTHOR_KEY));
}

/// The body without its last `count` lines of co-authors, and their continuation lines.
fn without_trailers(
    body: &str,
    count: usize,
) -> String {
    if count == 0 {
        return body.to_owned();
    }
    let lines: Vec<&str> = body.lines().collect();
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, line)| return is_co_author(line))
        .take(count)
        .map(|(position, _)| return position)
        .collect();
    let mut is_removed = vec![false; lines.len()];
    for start in starts {
        let continuation = lines
            .iter()
            .skip(start.saturating_add(1))
            .take_while(|line| return line.starts_with([' ', '\t']) && !line.trim().is_empty())
            .count();
        for removed in is_removed.iter_mut().skip(start).take(continuation.saturating_add(1)) {
            *removed = true;
        }
    }
    let mut kept: Vec<&str> = Vec::new();
    for (line, _) in lines.into_iter().zip(is_removed).filter(|(_, removed)| return !removed) {
        // A removed paragraph leaves one blank line
        let is_double_blank = line.trim().is_empty() && kept.last().is_none_or(|last| return last.trim().is_empty());
        if !is_double_blank {
            kept.push(line);
        }
    }
    return kept.join("\n").trim_end().to_owned();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_in_the_middle_of_a_message_is_not_a_co_author() {
        let body = "Co-authored-by: Ann <ann@e.com>\n\nThe end of the text.";
        let SplitBody {
            co_authors,
            description,
        } = split(body);
        assert_eq!(co_authors, []);
        assert_eq!(description, body);
    }

    #[test]
    fn a_message_gives_each_co_author_one_time() {
        let message = "title\n\ntext\n\nCo-Authored-By: Ann Lee <ann@e.com>\nReviewed-by: Bob <b@e.com>\n\
                       co-authored-by: Zoé\nCo-authored-by: Ann Lee <ann@e.com>\n";
        let split = split_co_authors(message, "");
        assert_eq!(
            split.co_authors,
            [
                person("Ann Lee", "ann@e.com"),
                person("Zoé", "")
            ]
        );
    }

    fn person(
        name: &str,
        email: &str,
    ) -> Person {
        return Person {
            email: email.to_owned(),
            name: name.to_owned(),
        };
    }

    /// The co-authors and the description of a commit with this body.
    fn split(body: &str) -> SplitBody {
        return split_co_authors(&format!("title\n\n{body}\n"), body);
    }

    #[test]
    fn the_body_has_no_trailer_of_a_co_author() {
        let cases = [
            (
                "text\n\nCo-authored-by: Ann\n  Lee <a@e.com>\nCo-authored-by: Bob",
                "text",
                "the continuation of a trailer",
            ),
            (
                "text\n\nCo-authored-by: Ann <a@e.com>\n\n---\n\nnotes",
                "text\n\n---\n\nnotes",
                "the trailers before a patch line",
            ),
            (
                "Co-authored-by: in the text\n\nReviewed-by: Bob\nCo-Authored-By: Ann <a@e.com>",
                "Co-authored-by: in the text\n\nReviewed-by: Bob",
                "the other trailers stay",
            ),
            (
                "Co-Authored-By: Ann <a@e.com>",
                "",
                "only the trailers",
            ),
        ];
        for (body, expected, case) in cases {
            let SplitBody {
                co_authors,
                description,
            } = split(body);
            assert!(!co_authors.is_empty(), "{case}");
            assert_eq!(description, expected, "{case}");
        }
    }
}
