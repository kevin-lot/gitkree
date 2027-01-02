//! The pull requests of the project on GitHub. `git` gives their numbers with the access of the fetch: no token.

use std::collections::HashMap;
use std::fmt;
use std::fmt::Display;
use std::fmt::Formatter;
use std::num::NonZeroU32;

use git2::Repository;
use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;
use serde::Deserialize;
use serde::Serialize;

use crate::git;
use crate::git::OpenError;
use crate::git_program;
use crate::git_program::RunError;
use crate::names::BranchName;
use crate::names::LOCAL_PREFIX;
use crate::names::ORIGIN;
use crate::paths::ProjectPath;

/// The servers of GitHub. The one of SSH is for a network that closes the port 22.
const HOSTS: [&str; 3] = [
    "github.com",
    "ssh.github.com",
    "www.github.com",
];
/// The start of the names that GitHub gives to the last commits of the pull requests.
const PULL_PREFIX: &str = "refs/pull/";

/// What the app did just before it reads the numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    Fetch,
    Push,
}

/// Why the numbers are not read.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("{0}")]
    Failed(String),
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error(transparent)]
    Run(#[from] RunError),
}

/// A repository of GitHub, such as `ann/shop`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct GitHubRepository(String);

impl GitHubRepository {
    /// The page that creates the pull request of a branch.
    #[must_use = "it only calculates a value"]
    pub fn creation_page(
        &self,
        branch: &BranchName,
    ) -> PageUrl {
        let name = percent_encoded(branch.as_str());
        return PageUrl(format!(
            "https://github.com/{}/compare/{name}?expand=1",
            self.0
        ));
    }

    /// The page of a pull request.
    #[must_use = "it only calculates a value"]
    pub fn page(
        &self,
        number: RequestNumber,
    ) -> PageUrl {
        return PageUrl(format!(
            "https://github.com/{}/pull/{number}",
            self.0
        ));
    }

    /// Reads the URL of a remote. None when it is not on GitHub. The result has no password.
    #[must_use = "it only makes a value"]
    pub fn parse(url: &str) -> Option<Self> {
        let (place, path) = match url.split_once("://") {
            None => url.split_once(':').or_none()?,
            Some((_, rest)) => rest.split_once('/').or_none()?,
        };
        let server = place.rsplit_once('@').map_or(place, |(_, name)| return name);
        let host = server.split_once(':').map_or(server, |(name, _)| return name);
        if !HOSTS.iter().any(|known| return known.eq_ignore_ascii_case(host)) {
            return None;
        }
        let full = path.trim_matches('/');
        let full = full.strip_suffix(".git").unwrap_or(full);
        let (owner, name) = full.split_once('/').or_none()?;
        return (is_name(owner) && is_name(name)).then(|| return Self(full.to_owned()));
    }
}

/// The address of a page of GitHub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageUrl(String);

impl PageUrl {
    #[must_use = "it only reads a value"]
    pub fn as_str(&self) -> &str {
        return &self.0;
    }
}

/// The pull requests of the branches of a repository.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct PullRequests {
    /// The branches without a pull request are not in the list.
    numbers: HashMap<BranchName, RequestNumber>,
    repository: GitHubRepository,
}

impl PullRequests {
    /// The number for a branch of [`Self::repository`].
    #[must_use = "it only calculates a value"]
    pub fn number(
        &self,
        branch: &BranchName,
    ) -> Option<RequestNumber> {
        return self.numbers.get(branch).copied();
    }

    /// Reads the text of `git ls-remote`. The pull request of a branch has the same last commit.
    #[must_use = "it only makes a value"]
    pub fn parse(
        repository: GitHubRepository,
        text: &str,
    ) -> Self {
        let mut pulls: HashMap<&str, RequestNumber> = HashMap::new();
        for line in lines(text) {
            let number = line
                .name
                .strip_prefix(PULL_PREFIX)
                .and_then(|rest| return rest.strip_suffix("/head"))
                .and_then(RequestNumber::parse);
            match number {
                None => {}
                Some(number) => {
                    // The last one, when a closed one had the same commit
                    pulls
                        .entry(line.oid)
                        .and_modify(|known| *known = number.max(*known))
                        .or_insert(number);
                }
            }
        }
        let numbers = lines(text)
            .filter_map(|line| {
                let branch = line.name.strip_prefix(LOCAL_PREFIX).or_none()?;
                let number = pulls.get(line.oid).or_none()?;
                return Some((
                    BranchName::new(branch).ok().or_none()?,
                    *number,
                ));
            })
            .collect();
        return Self { numbers, repository };
    }

    #[must_use = "it only reads a value"]
    pub const fn repository(&self) -> &GitHubRepository {
        return &self.repository;
    }

    /// Adds the numbers that were known before a push: GitHub moves a pull request some seconds after its branch.
    #[must_use = "it only makes a value"]
    pub fn with_known(
        mut self,
        known: &Self,
    ) -> Self {
        if known.repository != self.repository {
            return self;
        }
        let mut numbers = known.numbers.clone();
        numbers.extend(self.numbers);
        self.numbers = numbers;
        return self;
    }
}

/// The number of a pull request, such as 42.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(transparent)]
pub struct RequestNumber(NonZeroU32);

impl RequestNumber {
    /// Reads a number. None for zero and for a different text.
    #[must_use = "it only makes a value"]
    pub fn parse(text: &str) -> Option<Self> {
        return text.parse().ok().map(Self);
    }
}

impl Display for RequestNumber {
    fn fmt(
        &self,
        f: &mut Formatter<'_>,
    ) -> fmt::Result {
        return self.0.fmt(f);
    }
}

/// A line of `git ls-remote`.
struct ServerRef<'line> {
    /// The full name.
    name: &'line str,
    /// The commit, as the server writes it.
    oid: &'line str,
}

/// The repository of `origin`. None when it is not on GitHub.
pub(crate) fn github(repo: &Repository) -> Option<GitHubRepository> {
    // libgit2 applies `insteadOf`, which the text of the config does not
    let origin = repo.find_remote(ORIGIN).ok().or_none()?;
    return origin.url().ok().and_then(GitHubRepository::parse);
}

/// Asks GitHub for the pull requests of the branches of `origin`. None when it is not on GitHub.
///
/// # Errors
/// When the command fails, for example without the network.
pub fn read(project: &ProjectPath) -> Result<Option<PullRequests>, ReadError> {
    let repo = git::open_main(project).or_error()?;
    let repository = match github(&repo) {
        None => return Ok(None),
        Some(found) => found,
    };
    let mut command = git_program::network_command(&repo);
    command.args([
        "ls-remote",
        ORIGIN,
        "refs/heads/*",
        "refs/pull/*/head",
    ]);
    let read = git_program::read(&mut command).or_error()?;
    if !read.is_success {
        let text = git_program::error_text(&read.messages, "git ls-remote failed");
        return Err(ReadError::Failed(text));
    }
    return Ok(Some(PullRequests::parse(
        repository,
        &read.output,
    )));
}

/// True for a text that GitHub accepts as the name of an owner or of a repository.
fn is_name(text: &str) -> bool {
    return !["", ".", ".."].contains(&text)
        && text
            .chars()
            .all(|letter| return letter.is_ascii_alphanumeric() || "-_.".contains(letter));
}

/// The lines of `git ls-remote`.
fn lines(text: &str) -> impl Iterator<Item = ServerRef<'_>> {
    return text.lines().filter_map(|line| {
        let (oid, name) = line.split_once('\t').or_none()?;
        return Some(ServerRef { name, oid });
    });
}

/// The name of a branch in the path of a URL. Its `/` stay.
fn percent_encoded(name: &str) -> String {
    return name
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.~/".contains(&byte) {
                return char::from(byte).to_string();
            }
            return format!("%{byte:02X}");
        })
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::branch_name;
    use crate::fixture::history;

    const SHOP: &str = "ann/shop";

    #[test]
    fn a_push_keeps_the_known_numbers_of_the_same_repository() {
        let known = requests(
            SHOP,
            &[
                "1 refs/heads/feat/cart",
                "1 refs/pull/42/head",
            ],
        );
        let read = requests(
            SHOP,
            &[
                "2 refs/heads/feat/cart",
                "3 refs/heads/fix/typo",
            ],
        );
        assert_eq!(
            read.number(&branch_name("feat/cart")),
            None
        );
        let kept = read.clone().with_known(&known);
        assert_eq!(
            kept.number(&branch_name("feat/cart")),
            number(42)
        );
        assert_eq!(
            kept.number(&branch_name("fix/typo")),
            None
        );
        let other = PullRequests {
            repository: repository("bob/shop"),
            ..known
        };
        assert_eq!(read.clone().with_known(&other), read);
    }

    fn number(value: u32) -> Option<RequestNumber> {
        return RequestNumber::parse(&value.to_string());
    }

    #[test]
    fn page_gives_the_addresses_of_github() {
        let shop = repository(SHOP);
        assert_eq!(
            shop.page(number(42).unwrap()).as_str(),
            "https://github.com/ann/shop/pull/42"
        );
        assert_eq!(
            shop.creation_page(&branch_name("feat/50%-é#1")).as_str(),
            "https://github.com/ann/shop/compare/feat/50%25-%C3%A9%231?expand=1"
        );
    }

    #[test]
    fn parse_gives_a_branch_the_last_pull_request_with_its_commit() {
        let found = requests(
            SHOP,
            &[
                "1 refs/heads/feat/cart",
                "2 refs/heads/feat/login",
                "3 refs/heads/fix/typo",
                "2 refs/pull/40/head",
                "1 refs/pull/9/head",
                "1 refs/pull/42/head",
                "1 refs/pull/8/head",
                "3 refs/pull/43/merge",
                "3 refs/pull/0/head",
            ],
        );
        let numbers = [
            "feat/cart",
            "feat/login",
            "fix/typo",
            "shop",
        ]
        .map(|name| return found.number(&branch_name(name)));
        assert_eq!(
            numbers,
            [number(42), number(40), None, None]
        );
    }

    #[test]
    fn parse_reads_the_urls_of_github_only() {
        for url in [
            "git@github.com:ann/shop.git",
            "github.com:ann/shop",
            "https://GitHub.com/ann/shop/",
            "https://ann:secret@github.com/ann/shop.git",
            "https://www.github.com/ann/shop",
            "ssh://git@github.com/ann/shop.git",
            "ssh://git@ssh.github.com:443/ann/shop.git",
        ] {
            assert_eq!(
                GitHubRepository::parse(url),
                Some(repository(SHOP)),
                "{url}"
            );
        }
        for url in [
            "",
            "/home/ann/shop",
            "git@gitlab.com:ann/shop.git",
            "https://github.com.example.com/ann/shop",
            "https://github.com/ann",
            "https://github.com/ann/shop/tree",
            "https://github.com/ann/shop?a=1",
            "https://github.com/ann/..",
        ] {
            assert_eq!(
                GitHubRepository::parse(url),
                None,
                "{url}"
            );
        }
    }

    #[test]
    fn read_asks_nothing_when_origin_is_not_on_github() {
        let shop = history();
        let project = ProjectPath::new(shop.dir.path());
        assert_eq!(read(&project).unwrap(), None);
        shop.repo.remote(ORIGIN, "/no/such/repository").unwrap();
        assert_eq!(read(&project).unwrap(), None);
    }

    #[test]
    fn read_gives_the_pull_requests_of_the_server() {
        let shop = history();
        let [first, second] = shop.commits;
        for (name, oid) in [
            ("refs/heads/feat/cart", first),
            ("refs/pull/7/head", first),
            ("refs/pull/7/merge", second),
        ] {
            shop.repo.reference(name, oid, false, "test").unwrap();
        }
        let clone = history();
        clone.repo.remote(ORIGIN, "git@github.com:ann/shop.git").unwrap();
        // The folder of the server in place of GitHub, for git only
        let folder = shop.dir.path().to_str().unwrap();
        let mut command = git_program::command(&clone.repo);
        command.args([
            "ls-remote",
            folder,
            "refs/heads/*",
            "refs/pull/*/head",
        ]);
        let text = git_program::read(&mut command).unwrap();
        assert!(text.is_success, "{}", text.messages);
        let found = PullRequests::parse(
            github(&clone.repo).unwrap(),
            &text.output,
        );
        assert_eq!(found.repository(), &repository(SHOP));
        assert_eq!(
            found.number(&branch_name("feat/cart")),
            number(7)
        );
        assert_eq!(found.number(&branch_name("main")), None);
    }

    fn repository(name: &str) -> GitHubRepository {
        return GitHubRepository(name.to_owned());
    }

    /// The pull requests of the lines of a server, each one with a short text for its commit.
    fn requests(
        name: &str,
        lines: &[&str],
    ) -> PullRequests {
        return PullRequests::parse(
            repository(name),
            &lines.join("\n").replace(' ', "\t"),
        );
    }
}
