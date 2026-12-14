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

/// The co-authors of a message, each one time.
pub(crate) fn co_authors(message: &str) -> Vec<Person> {
    let trailers = match git2::message_trailers_bytes(message) {
        Err(_) => return Vec::new(),
        Ok(trailers) => trailers,
    };
    let mut people: Vec<Person> = Vec::new();
    for (key, value) in trailers.iter() {
        let person = Person::parse(&String::from_utf8_lossy(value));
        if key.eq_ignore_ascii_case(CO_AUTHOR_KEY.as_bytes()) && !people.contains(&person) {
            people.push(person);
        }
    }
    return people;
}

/// The body of a message without the trailers of its co-authors. Call it only for a message that has
/// some: the trailers are then in its last paragraph.
pub(crate) fn without_co_authors(body: &str) -> String {
    let lines: Vec<&str> = body.lines().collect();
    let start = lines
        .iter()
        .rposition(|line| return line.trim().is_empty())
        .unwrap_or(0);
    let kept: Vec<&str> = lines
        .into_iter()
        .enumerate()
        .filter(|(position, line)| return *position < start || !is_co_author(line))
        .map(|(_, line)| return line)
        .collect();
    return kept.join("\n").trim_end().to_owned();
}

fn is_co_author(line: &str) -> bool {
    return line
        .split_once(':')
        .is_some_and(|(key, _)| return key.trim().eq_ignore_ascii_case(CO_AUTHOR_KEY));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_in_the_middle_of_a_message_is_not_a_co_author() {
        let message = "title\n\nCo-authored-by: Ann <ann@e.com>\n\nThe end of the text.\n";
        assert_eq!(co_authors(message), []);
    }

    #[test]
    fn a_message_gives_each_co_author_one_time() {
        let message = "title\n\ntext\n\nCo-Authored-By: Ann Lee <ann@e.com>\nReviewed-by: Bob <b@e.com>\n\
                       co-authored-by: Zoé\nCo-authored-by: Ann Lee <ann@e.com>\n";
        assert_eq!(
            co_authors(message),
            [person("Ann Lee", "ann@e.com"), person("Zoé", "")]
        );
    }

    fn person(name: &str, email: &str) -> Person {
        return Person {
            email: email.to_owned(),
            name: name.to_owned(),
        };
    }

    #[test]
    fn the_body_keeps_the_other_trailers() {
        let body = "Co-authored-by: in the text\n\nReviewed-by: Bob\nCo-Authored-By: Ann <a@e.com>";
        assert_eq!(
            without_co_authors(body),
            "Co-authored-by: in the text\n\nReviewed-by: Bob"
        );
        assert_eq!(without_co_authors("Co-Authored-By: Ann <a@e.com>"), "");
    }
}
