//! The largest number of commits that a project loads. The user chooses it in the options.

use serde::Deserialize;
use serde::Serialize;

/// The names are in the saved options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum HistoryLimit {
    #[default]
    Commits100000,
    Commits1000000,
    Commits20000,
}

impl HistoryLimit {
    pub(crate) const fn commits(self) -> usize {
        match self {
            Self::Commits100000 => return 100_000,
            Self::Commits1000000 => return 1_000_000,
            Self::Commits20000 => return 20_000,
        }
    }

    /// The number of commits, with the memory and the time that a project of this size takes.
    /// The values are not exact: they come from a test repository.
    pub(crate) const fn text(self) -> &'static str {
        match self {
            Self::Commits100000 => return "100 000   (about 200 MB, 1 s)",
            Self::Commits1000000 => return "1 000 000   (about 1.5 GB, 10 s)",
            Self::Commits20000 => return "20 000   (about 50 MB, 0.5 s)",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_starts_with_the_number_of_commits() {
        for limit in [
            HistoryLimit::Commits20000,
            HistoryLimit::Commits100000,
            HistoryLimit::Commits1000000,
        ] {
            let (number, _) = limit.text().split_once("   ").unwrap();
            assert_eq!(
                number.replace(' ', ""),
                limit.commits().to_string()
            );
        }
    }
}
