//! The search in the graph: the text to find, the commits that have it, and the line that takes the place of the
//! titles.

use std::ops::Range;

use eframe::egui;
use eframe::egui::Color32;
use eframe::egui::Key;
use eframe::egui::Modifiers;
use eframe::egui::RichText;
use eframe::egui::text::LayoutJob;
use eframe::egui::text::TextFormat;
use git2::Oid;
use gitkree_core::git::CommitRow;
use gitkree_core::git::RepoSnapshot;
use gitkree_core::positions::CommitIndex;

use gitkree_exit::OrNone as _;

use crate::button;
use crate::icons;
use crate::name_field::NameField;
use crate::theme;

/// The name of the search for the user. It is also the tooltip of its button.
pub(crate) const HINT: &str = "Search (Ctrl+F)";

/// The id of the text field.
const FIELD: &str = "search";
/// The least length of the start of an id: a shorter text finds too many commits by chance.
const ID_MIN: usize = 4;

/// A move to the item before or after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Back,
    Forward,
}

/// Writes the texts, with a background on the parts that the search finds.
pub(crate) struct Marker<'search> {
    pub color: Color32,
    pub query: Option<&'search Query>,
}

impl<'search> Marker<'search> {
    /// Adds a text to a job, after a space.
    pub(crate) fn append(
        &self,
        job: &mut LayoutJob,
        text: &str,
        space: f32,
        format: &TextFormat,
    ) {
        let found = self.query.map_or_default(|query| return query.places(text));
        let marked = TextFormat {
            background: self.color,
            ..format.clone()
        };
        let (mut end, mut before) = (0, space);
        for place in found {
            let normal = text.get(end..place.start).unwrap_or_default();
            if !normal.is_empty() {
                job.append(normal, before, format.clone());
                before = 0.0;
            }
            end = place.end;
            job.append(
                text.get(place).unwrap_or_default(),
                before,
                marked.clone(),
            );
            before = 0.0;
        }
        job.append(
            text.get(end..).unwrap_or_default(),
            before,
            format.clone(),
        );
    }

    /// One text with its marks.
    pub(crate) fn job(
        &self,
        text: &str,
        format: &TextFormat,
    ) -> LayoutJob {
        let mut job = LayoutJob::default();
        self.append(&mut job, text, 0.0, format);
        return job;
    }

    pub(crate) fn new(
        visuals: &egui::Visuals,
        query: Option<&'search Query>,
    ) -> Self {
        return Self {
            color: theme::tint(visuals, theme::AMBER),
            query,
        };
    }
}

/// A text to find. The case does not count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Query {
    id: Option<IdStart>,
    /// The text in lower case.
    letters: Vec<char>,
}

impl Query {
    /// Tells if each commit that has this text also has the `other` one: the user added letters.
    pub(crate) fn extends(
        &self,
        other: &Self,
    ) -> bool {
        // A text that becomes long enough for an id can find new commits
        let has_new_id = self.id.is_some() && other.id.is_none();
        return !has_new_id && self.letters.starts_with(&other.letters);
    }

    /// The commits that have the text, in the order of the history.
    pub(crate) fn find(
        &self,
        snap: &RepoSnapshot,
    ) -> Vec<CommitIndex> {
        return snap
            .commits
            .iter()
            .enumerate()
            .filter(|(_, commit)| return self.is_in(commit))
            .map(|(position, _)| return CommitIndex::new(position))
            .collect();
    }

    /// The commits of `found` that have the text.
    pub(crate) fn find_in(
        &self,
        snap: &RepoSnapshot,
        found: &[CommitIndex],
    ) -> Vec<CommitIndex> {
        return found
            .iter()
            .filter(|position| {
                return snap
                    .commits
                    .get(position.get())
                    .is_some_and(|commit| return self.is_in(commit));
            })
            .copied()
            .collect();
    }

    /// Tells if a text has the one to find.
    pub(crate) fn finds(
        &self,
        text: &str,
    ) -> bool {
        return self.next_place(text, 0).is_some();
    }

    /// None for an empty text. The spaces around the text do not count.
    pub(crate) fn new(text: &str) -> Option<Self> {
        // Letter by letter, as the texts of the commits: a text in lower case has a different "Σ" at its end
        let low: String = text.trim().chars().flat_map(char::to_lowercase).collect();
        if low.is_empty() {
            return None;
        }
        return Some(Self {
            id: IdStart::new(&low),
            letters: low.chars().collect(),
        });
    }

    /// A fast test of the first letter: a large project has millions of letters to read at each change of the text.
    fn can_start(
        &self,
        letter: char,
    ) -> bool {
        let low = letter.to_ascii_lowercase();
        return !letter.is_ascii() || self.letters.first() == Some(&low);
    }

    /// The end of the text to find, when `text` starts with it.
    fn end_at_start(
        &self,
        text: &str,
    ) -> Option<usize> {
        let mut wanted = self.letters.iter();
        for (at, letter) in text.char_indices() {
            // A letter can have more than one letter in lower case
            for low in letter.to_lowercase() {
                if wanted.next().is_some_and(|next| return *next != low) {
                    return None;
                }
            }
            if wanted.as_slice().is_empty() {
                return Some(at.saturating_add(letter.len_utf8()));
            }
        }
        return None;
    }

    fn is_in(
        &self,
        commit: &CommitRow,
    ) -> bool {
        let has_id = self.id.as_ref().is_some_and(|start| return start.is_in(commit.oid));
        return has_id
            || self.finds(&commit.summary)
            || self.finds(&commit.description)
            || self.finds(&commit.author.name)
            || commit.co_authors.iter().any(|person| return self.finds(&person.name))
            || commit.refs.iter().any(|label| return self.finds(label.name.short()));
    }

    /// The first place of the text to find, from the byte `start`.
    fn next_place(
        &self,
        text: &str,
        start: usize,
    ) -> Option<Range<usize>> {
        let rest = text.get(start..).unwrap_or_default();
        return rest.char_indices().find_map(|(at, letter)| {
            if !self.can_start(letter) {
                return None;
            }
            let end = self.end_at_start(rest.get(at..).unwrap_or_default());
            let from = start.saturating_add(at);
            return end.map(|length| return from..from.saturating_add(length));
        });
    }

    /// The places of the text to find.
    fn places(
        &self,
        text: &str,
    ) -> Vec<Range<usize>> {
        let mut places: Vec<Range<usize>> = Vec::new();
        loop {
            let start = places.last().map_or(0, |last| return last.end);
            match self.next_place(text, start) {
                None => return places,
                Some(place) => places.push(place),
            }
        }
    }
}

/// The search that is open.
pub(crate) struct Search {
    /// The text of the last frame: a change goes to the first commit that has the new text.
    asked: Option<Query>,
    field: NameField,
    /// The user clicked an arrow in the last frame.
    step: Option<Step>,
}

impl Search {
    /// The commit to select in this frame: after a change of the text, a key or a click on an arrow.
    pub(crate) fn follow(
        &mut self,
        ctx: &egui::Context,
        found: &[CommitIndex],
        current: Option<CommitIndex>,
    ) -> Option<CommitIndex> {
        let step = self.step.take().or_else(|| return step_key(ctx));
        let query = self.query();
        if self.asked != query {
            self.asked = query;
            return from_here(found, current);
        }
        return neighbor(found, current, step.or_none()?);
    }

    /// Tells if the user writes in the field.
    pub(crate) fn has_focus(ctx: &egui::Context) -> bool {
        return ctx.memory(|memory| return memory.has_focus(egui::Id::unique(FIELD)));
    }

    pub(crate) const fn new() -> Self {
        return Self {
            asked: None,
            field: NameField::new(String::new()),
            step: None,
        };
    }

    pub(crate) fn query(&self) -> Option<Query> {
        return Query::new(self.field.written());
    }

    /// Gives the focus to the field again, with all its text selected.
    pub(crate) const fn restart(&mut self) {
        self.field.restart();
    }

    /// Draws the line of the search in a place. True when the user closes it.
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        place: egui::Rect,
        count: &str,
    ) -> bool {
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let mut line = ui.new_child(egui::UiBuilder::new().max_rect(place).layout(layout));
        line.spacing_mut().item_spacing.x = theme::TINY;
        let is_closed = button::icon(&mut line, icons::CLOSE, false)
            .on_hover_text("Close (Esc)")
            .clicked();
        let arrows = [
            (
                icons::NEXT,
                "Next (Enter)",
                Step::Forward,
            ),
            (
                icons::PREVIOUS,
                "Previous (Shift+Enter)",
                Step::Back,
            ),
        ];
        for (icon, hint, step) in arrows {
            if button::icon(&mut line, icon, false).on_hover_text(hint).clicked() {
                self.step = Some(step);
                self.field.focus();
            }
        }
        line.label(RichText::new(count).weak());
        let left = egui::Layout::left_to_right(egui::Align::Center);
        line.with_layout(left, |start| {
            start.label(RichText::new(icons::SEARCH).size(button::ICON_FONT).weak());
            self.show_field(start);
        });
        return is_closed;
    }

    fn show_field(
        &mut self,
        ui: &mut egui::Ui,
    ) {
        let id = egui::Id::unique(FIELD);
        let field = self.field.show_with(ui, |edit| {
            return edit.id(id).hint_text("message, author, id, branch or tag");
        });
        // The hint does not always have a text
        field.accessible_name("Search");
    }
}

/// The start of the id of a commit, in lower case.
#[derive(Clone, Debug, PartialEq, Eq)]
struct IdStart(String);

impl IdStart {
    fn is_in(
        &self,
        oid: Oid,
    ) -> bool {
        return oid.to_string().starts_with(&self.0);
    }

    /// None for a text that is too short, or that has a letter that no id has.
    fn new(text: &str) -> Option<Self> {
        let is_id = text.len() >= ID_MIN && text.chars().all(|letter| return letter.is_ascii_hexdigit());
        return is_id.then(|| return Self(text.to_owned()));
    }
}

/// The place of the selected commit in the commits that the search finds, such as "2 / 3".
pub(crate) fn count(
    found: &[CommitIndex],
    current: Option<CommitIndex>,
    total: usize,
) -> String {
    if found.is_empty() {
        return format!("0 / 0 in {total} commits");
    }
    let place = current.and_then(|commit| return found.binary_search(&commit).ok());
    return place.map_or_else(
        || return format!("– / {}", found.len()),
        |at| {
            return format!(
                "{} / {}",
                at.saturating_add(1),
                found.len()
            );
        },
    );
}

/// Takes the key that opens the search.
pub(crate) fn is_asked(ctx: &egui::Context) -> bool {
    return ctx.input_mut(|input| return input.consume_key(Modifiers::COMMAND, Key::F));
}

/// The current commit when it has the text, or the first one after it. The search goes round.
fn from_here(
    found: &[CommitIndex],
    current: Option<CommitIndex>,
) -> Option<CommitIndex> {
    return found
        .iter()
        .find(|commit| return Some(**commit) >= current)
        .or_else(|| return found.first())
        .copied();
}

/// The commit before or after the current one, in the ones that the search finds. The search goes round.
fn neighbor(
    found: &[CommitIndex],
    current: Option<CommitIndex>,
    step: Step,
) -> Option<CommitIndex> {
    let next = match step {
        Step::Back => found
            .iter()
            .rfind(|commit| return Some(**commit) < current)
            .or_else(|| return found.last()),
        Step::Forward => found
            .iter()
            .find(|commit| return Some(**commit) > current)
            .or_else(|| return found.first()),
    };
    return next.copied();
}

/// Takes the key that goes to a different commit. Call it before the field: Enter would leave it.
fn step_key(ctx: &egui::Context) -> Option<Step> {
    if !Search::has_focus(ctx) {
        return None;
    }
    // With Shift first: egui ignores an additional Shift
    let keys = [
        (Modifiers::SHIFT, Key::Enter, Step::Back),
        (
            Modifiers::NONE,
            Key::ArrowDown,
            Step::Forward,
        ),
        (
            Modifiers::NONE,
            Key::ArrowUp,
            Step::Back,
        ),
        (
            Modifiers::NONE,
            Key::Enter,
            Step::Forward,
        ),
    ];
    return ctx.input_mut(|input| {
        return keys
            .into_iter()
            .find(|(modifiers, key, _)| return input.consume_key(*modifiers, *key))
            .map(|(_, _, step)| return step);
    });
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::text::ByteRangeExt as _;
    use gitkree_core::git::RefKind;
    use gitkree_core::git::RefLabel;
    use gitkree_core::people::Person;

    use super::*;
    use crate::commit_menu;
    use crate::commit_menu::tests::ref_name;

    #[test]
    fn append_marks_only_the_text_that_the_search_finds() {
        let query = Query::new("cart").unwrap();
        let marker = Marker::new(&egui::Visuals::dark(), Some(&query));
        let mut job = LayoutJob::default();
        marker.append(
            &mut job,
            "The Cart, a cart.",
            8.0,
            &TextFormat::default(),
        );
        assert_eq!(job.text, "The Cart, a cart.");
        let found: Vec<&str> = job
            .sections
            .iter()
            .filter(|section| return section.format.background == marker.color)
            .filter_map(|section| return job.text.get(section.byte_range.as_usize()))
            .collect();
        assert_eq!(found, ["Cart", "cart"]);
        let spaces: f32 = job.sections.iter().map(|section| return section.leading_space).sum();
        assert!(
            (spaces - 8.0).abs() < 0.01,
            "one space, before the text"
        );
    }

    fn commits(positions: &[usize]) -> Vec<CommitIndex> {
        return positions
            .iter()
            .map(|position| return CommitIndex::new(*position))
            .collect();
    }

    #[test]
    fn count_tells_the_place_of_the_selected_commit() {
        let found = commits(&[1, 4]);
        assert_eq!(
            count(&found, Some(CommitIndex::new(4)), 9),
            "2 / 2"
        );
        assert_eq!(
            count(&found, Some(CommitIndex::new(2)), 9),
            "– / 2"
        );
        assert_eq!(
            count(&[], None, 9),
            "0 / 0 in 9 commits"
        );
    }

    #[test]
    fn extends_needs_the_same_start_and_no_new_id() {
        let query = |text: &str| return Query::new(text).unwrap();
        assert!(query("cart total").extends(&query("cart")));
        assert!(!query("cart").extends(&query("cart total")));
        assert!(!query("the cart").extends(&query("cart")));
        assert!(
            !query("abcd").extends(&query("abc")),
            "it is now an id"
        );
        assert!(query("abcde").extends(&query("abcd")));
        let snap = commit_menu::tests::snapshot();
        let found = query("message").find(&snap);
        let last = query("message 1");
        assert_eq!(
            last.find_in(&snap, &found),
            last.find(&snap)
        );
    }

    #[test]
    fn find_reads_the_message_the_people_the_id_and_the_labels() {
        let mut snap = commit_menu::tests::snapshot();
        snap.commits[0].description = "First line\n\nThe TOTAL of the cart".to_owned();
        snap.commits[1].author.name = "Zoé".to_owned();
        snap.commits[2].co_authors = vec![Person {
            email: String::new(),
            name: "Zoé".to_owned(),
        }];
        snap.commits[3].refs = vec![RefLabel {
            kind: RefKind::Tag,
            name: ref_name("refs/tags/v1.0.0"),
        }];
        let find = |text: &str| return Query::new(text).unwrap().find(&snap);
        assert_eq!(find(" total OF "), commits(&[0]));
        assert_eq!(find("ZOÉ"), commits(&[1, 2]));
        assert_eq!(find("v1.0"), commits(&[3]));
        assert_eq!(
            find("message"),
            commits(&[0, 1, 2, 3, 4, 5])
        );
        assert_eq!(
            find("refs/tags"),
            [],
            "the short name only"
        );
        let id = snap.commits[4].oid.to_string();
        assert_eq!(
            find(&id.to_uppercase()),
            commits(&[4]),
            "a full id"
        );
        assert_eq!(
            find(id.get(..4).unwrap()),
            commits(&[4])
        );
        assert_eq!(
            find(id.get(..3).unwrap()),
            [],
            "too short for an id"
        );
        snap.commits[5].summary = "ΟΔΟΣ".to_owned();
        assert_eq!(
            Query::new("ΟΔΟΣ").unwrap().find(&snap),
            commits(&[5])
        );
        assert!(Query::new("  ").is_none());
    }

    #[test]
    fn neighbor_goes_round() {
        let found = commits(&[1, 4]);
        let at = |position: usize| return Some(CommitIndex::new(position));
        assert_eq!(
            neighbor(&found, at(1), Step::Forward),
            at(4)
        );
        assert_eq!(
            neighbor(&found, at(4), Step::Forward),
            at(1)
        );
        assert_eq!(
            neighbor(&found, at(1), Step::Back),
            at(4)
        );
        assert_eq!(
            neighbor(&found, None, Step::Forward),
            at(1)
        );
        assert_eq!(
            neighbor(&found, None, Step::Back),
            at(4)
        );
        assert_eq!(
            neighbor(&[], at(1), Step::Forward),
            None
        );
        assert_eq!(
            from_here(&found, at(1)),
            at(1),
            "the current one has the text"
        );
        assert_eq!(from_here(&found, at(2)), at(4));
        assert_eq!(from_here(&found, at(5)), at(1));
    }

    #[test]
    fn places_are_the_ones_of_the_text_before_the_lower_case() {
        let places = |text: &str, wanted: &str| {
            return Query::new(wanted)
                .unwrap()
                .places(text)
                .into_iter()
                .map(|place| return text.get(place).unwrap().to_owned())
                .collect::<Vec<_>>();
        };
        assert_eq!(
            places("Cart, cart", "cart"),
            ["Cart", "cart"]
        );
        assert_eq!(
            places("İ É cart", "cart"),
            ["cart"],
            "İ is longer in lower case"
        );
        assert_eq!(places("aaaa", "aa"), ["aa", "aa"]);
        assert_eq!(
            places("car", "cart"),
            Vec::<String>::new()
        );
    }
}
