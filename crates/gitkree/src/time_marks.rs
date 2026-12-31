//! The time marks of the history: where the commits become older than an hour, a day, a month…

use gitkree_core::positions::CommitIndex;
use std::collections::BTreeMap;

/// The ages that get a mark, in seconds. After them, each year gets one.
const AGES: [i64; 9] = [
    HOUR,
    12 * HOUR,
    DAY,
    3 * DAY,
    WEEK,
    2 * WEEK,
    MONTH,
    3 * MONTH,
    6 * MONTH,
];
const DAY: i64 = 24 * HOUR;
const HOUR: i64 = 60 * MINUTE;
const MINUTE: i64 = 60;
const MONTH: i64 = 30 * DAY;
/// The units of the texts, from the longest.
const UNITS: [Unit; 5] = [
    Unit {
        name: "year",
        seconds: YEAR,
    },
    Unit {
        name: "month",
        seconds: MONTH,
    },
    Unit {
        name: "week",
        seconds: WEEK,
    },
    Unit {
        name: "day",
        seconds: DAY,
    },
    Unit {
        name: "hour",
        seconds: HOUR,
    },
];
const WEEK: i64 = 7 * DAY;
const YEAR: i64 = 365 * DAY;

struct Unit {
    name: &'static str,
    seconds: i64,
}

/// The age of a commit in its longest unit, such as "2 hours ago".
pub(crate) fn age(
    time: i64,
    now: i64,
) -> String {
    let age = now.saturating_sub(time).max(0);
    if age < HOUR {
        return format!("{} min ago", age.div_euclid(MINUTE));
    }
    return text(age);
}

/// The text of the mark above each row that starts an age, from the result of [`oldest_times`].
/// The graph calls it at each frame: it does not read all the commits.
pub(crate) fn marks(
    oldest_times: &[i64],
    now: i64,
) -> BTreeMap<CommitIndex, String> {
    let age_of = |time: &i64| return marked_age(now.saturating_sub(*time));
    let mut oldest = 0;
    let mut marks = BTreeMap::new();
    loop {
        let row = oldest_times.partition_point(|time| return age_of(time) <= oldest);
        match oldest_times.get(row) {
            None => return marks,
            Some(time) => {
                oldest = age_of(time);
                marks.insert(CommitIndex::new(row), text(oldest));
            }
        }
    }
}

/// For each commit, the oldest time from the first commit to this one.
/// The graph can put a recent commit below an old one: an age has its mark one time only.
pub(crate) fn oldest_times(times: impl Iterator<Item = i64>) -> Vec<i64> {
    return times
        .scan(i64::MAX, |oldest, time| {
            *oldest = time.min(*oldest);
            return Some(*oldest);
        })
        .collect();
}

/// The age of a stash in a few characters: minutes, hours, then days.
pub(crate) fn short_age(
    time: i64,
    now: i64,
) -> String {
    let age = now.saturating_sub(time).max(0);
    if age < HOUR {
        return format!("{} min", age.div_euclid(MINUTE));
    }
    if age < DAY {
        return format!("{} h", age.div_euclid(HOUR));
    }
    return format!("{} d", age.div_euclid(DAY));
}

/// The last age with a mark that a commit has reached, or 0.
fn marked_age(age: i64) -> i64 {
    let years = age.div_euclid(YEAR);
    if years > 0 {
        return years.saturating_mul(YEAR);
    }
    return AGES.into_iter().rfind(|mark| return *mark <= age).unwrap_or(0);
}

/// The text of an age, in its longest unit.
fn text(age: i64) -> String {
    return UNITS
        .into_iter()
        .map(|unit| return (age.div_euclid(unit.seconds), unit.name))
        .find(|(count, _)| return *count > 0)
        .map_or_default(|(count, name)| {
            let plural = match count {
                1 => "",
                _ => "s",
            };
            return format!("{count} {name}{plural} ago");
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gitkree_core::positions::CommitIndex;

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn a_gap_has_only_the_mark_of_its_oldest_age() {
        assert_eq!(
            texts(&[20 * 60, 8 * DAY]),
            BTreeMap::from([(
                CommitIndex::new(1),
                "1 week ago".to_owned()
            )])
        );
    }

    #[test]
    fn a_mark_starts_at_its_exact_age() {
        assert!(texts(&[HOUR - 1]).is_empty());
        assert_eq!(
            texts(&[HOUR]),
            BTreeMap::from([(
                CommitIndex::new(0),
                "1 hour ago".to_owned()
            )])
        );
    }

    #[test]
    fn a_recent_commit_below_an_old_one_adds_no_mark() {
        assert_eq!(
            texts(&[DAY, HOUR, DAY, 3 * DAY]),
            BTreeMap::from([
                (
                    CommitIndex::new(0),
                    "1 day ago".to_owned()
                ),
                (
                    CommitIndex::new(3),
                    "3 days ago".to_owned()
                )
            ])
        );
    }

    #[test]
    fn a_time_out_of_range_or_in_the_future_is_accepted() {
        assert_eq!(
            marks(
                &oldest_times([NOW + DAY, i64::MAX].into_iter()),
                NOW
            ),
            BTreeMap::new()
        );
        assert_eq!(
            marks(
                &oldest_times([i64::MIN].into_iter()),
                NOW
            )
            .len(),
            1
        );
    }

    #[test]
    fn age_has_its_longest_unit() {
        let ages = [
            (-5, "0 min ago"),
            (HOUR - 1, "59 min ago"),
            (HOUR, "1 hour ago"),
            (3 * DAY, "3 days ago"),
        ];
        for (seconds, expected) in ages {
            assert_eq!(age(NOW - seconds, NOW), expected);
        }
    }

    #[test]
    fn each_age_has_its_text() {
        let ages: Vec<i64> = AGES.into_iter().chain([YEAR, 2 * YEAR, 10 * YEAR]).collect();
        let found: Vec<String> = texts(&ages).into_values().collect();
        assert_eq!(
            found,
            [
                "1 hour ago",
                "12 hours ago",
                "1 day ago",
                "3 days ago",
                "1 week ago",
                "2 weeks ago",
                "1 month ago",
                "3 months ago",
                "6 months ago",
                "1 year ago",
                "2 years ago",
                "10 years ago",
            ]
        );
    }

    #[test]
    fn short_age_has_one_unit() {
        for (age, text) in [
            (-5, "0 min"),
            (59 * 60, "59 min"),
            (HOUR, "1 h"),
            (DAY - 1, "23 h"),
            (40 * DAY, "40 d"),
        ] {
            assert_eq!(short_age(NOW - age, NOW), text);
        }
    }

    /// The rows and the texts of the marks, for commits of these ages.
    fn texts(ages: &[i64]) -> BTreeMap<CommitIndex, String> {
        let times = ages.iter().map(|age| return NOW.saturating_sub(*age));
        return marks(&oldest_times(times), NOW);
    }
}
