//! The `git` commands that the UI shows: the ones that ran, and the equivalent of what libgit2 does.
//! Build an equivalent before the action: the action changes what it reads.

use std::cell::RefCell;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

use git2::BranchType;
use git2::Oid;
use git2::Repository;
use gitkree_exit::OrNone as _;

use crate::checkout;
use crate::checkout::Start;
use crate::checkout::Target;
use crate::discard;
use crate::discard::Effect;
use crate::git;
use crate::git_program::without_password;
use crate::names::BranchName;
use crate::names::LOCAL_PREFIX;
use crate::names::REMOTE_PREFIX;
use crate::names::RefName;
use crate::names::RemoteName;
use crate::names::TAG_PREFIX;
use crate::names::Upstream;
use crate::paths::ProjectPath;
use crate::paths::RepoFilePath;
use crate::paths::WorktreePath;
use crate::rebase::Plan;
use crate::reset;
use crate::rewrite;
use crate::rewrite::Edit;
use crate::settings;
use crate::settings::Change;
use crate::settings::UpstreamName;
use crate::stage;
use crate::stage::Action;
use crate::stage::Files;
use crate::stash;
use crate::stash::Stash;
use crate::tag;
use crate::undo;

thread_local! {
    /// The commands that ran in this thread: each action of the network has its own thread.
    static RAN: RefCell<Vec<GitCommand>> = const { RefCell::new(Vec::new()) };
}

/// A `git` command, without the passwords of its URLs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitCommand {
    folder: WorktreePath,
    is_run: bool,
    /// The words after `git -C <folder>`.
    words: Vec<String>,
}

impl GitCommand {
    /// The full command, for a shell in any folder.
    #[must_use = "it runs nothing: it only gives the text of the command"]
    pub fn full(&self) -> String {
        let folder = quoted(&self.folder.to_string());
        let words: Vec<String> = self.words.iter().map(|word| return quoted(word)).collect();
        return format!("git -C {folder} {}", words.join(" "));
    }

    /// True when the app ran this command, false for the equivalent of what libgit2 did.
    #[must_use = "it only reads a value"]
    pub const fn is_run(&self) -> bool {
        return self.is_run;
    }

    /// The command as a user types it: without the folder and the options for the app.
    #[must_use = "it runs nothing: it only gives the text of the command"]
    pub fn short(&self) -> String {
        let mut shown = vec!["git".to_owned()];
        let mut words = self.words.iter();
        while let Some(word) = words.next() {
            match word.as_str() {
                // An option of git itself. In an equivalent, it is the one of `git switch`
                "-c" if self.is_run => {
                    words.next();
                }
                "--" | "--no-write-fetch-head" | "--quiet" if self.is_run => {}
                _ => shown.push(quoted(&short_word(word))),
            }
        }
        return shown.join(" ");
    }
}

/// An upstream that does not exist yet.
struct MissingUpstream {
    /// The full name of the branch on the remote.
    merge: RefName,
    remote: RemoteName,
}

/// The equivalent of [`checkout::add_worktree`].
#[must_use = "it runs nothing: it only gives the commands"]
pub fn add_worktree(
    project: &ProjectPath,
    start: &Start,
    folder: &WorktreePath,
) -> Vec<GitCommand> {
    let path = folder.to_string();
    let full = match start {
        Start::Branch(full) => full,
        Start::Commit { at, name } => {
            return equivalent(
                &project.main_worktree(),
                &["worktree", "add", "-b"],
                &[name.as_str(), &path, &at.to_string()],
            );
        }
    };
    return target(project, full).map_or_default(|found| {
        let Target { create, local } = found;
        return match create {
            None => equivalent(
                &project.main_worktree(),
                &["worktree", "add", &path],
                &[local.as_str()],
            ),
            Some(upstream) => equivalent(
                &project.main_worktree(),
                &["worktree", "add", "--track", "-b"],
                &[local.as_str(), &path, upstream.short()],
            ),
        };
    });
}

/// The equivalent of [`crate::delete::branch`].
#[must_use = "it runs nothing: it only gives the commands"]
pub fn delete_branch(
    project: &ProjectPath,
    branch: &BranchName,
) -> Vec<GitCommand> {
    return equivalent(
        &project.main_worktree(),
        &["branch", "-D"],
        &[branch.as_str()],
    );
}

/// The equivalent of [`tag::delete`]. The deletion on a remote runs `git`.
#[must_use = "it runs nothing: it only gives the commands"]
pub fn delete_tag(
    project: &ProjectPath,
    order: &tag::Deletion,
) -> Vec<GitCommand> {
    if order.remote.is_some() {
        return Vec::new();
    }
    return equivalent(
        &project.main_worktree(),
        &["tag", "--delete"],
        &[order.name.as_str()],
    );
}

/// The equivalent of [`discard::apply`]: `git clean` deletes the new files, and `git restore` writes the others.
#[must_use = "it runs nothing: it only gives the commands"]
pub fn discard(order: &discard::Order) -> Vec<GitCommand> {
    // The paths go after `--`, with the words: a name that starts with `-` is not an option there
    let command = |start: &[&str], is_new: bool| {
        let paths: Vec<String> = order
            .files
            .iter()
            .filter(|file| return (file.effect == Effect::Delete) == is_new)
            .map(|file| return literal(&file.path))
            .collect();
        if paths.is_empty() {
            return Vec::new();
        }
        let words: Vec<&str> = start.iter().copied().chain(paths.iter().map(String::as_str)).collect();
        return equivalent(&order.worktree, &words, &[]);
    };
    let mut commands = command(&["clean", "--force", "--"], true);
    commands.extend(command(&["restore", "--"], false));
    return commands;
}

/// The equivalent of [`crate::pull::forward`].
#[must_use = "it runs nothing: it only gives the commands"]
pub fn forward(
    project: &ProjectPath,
    branch: &BranchName,
) -> Vec<GitCommand> {
    let full = branch.full();
    return upstream(project, branch).map_or_default(|onto| {
        return match holder(project, branch) {
            None => equivalent(
                &project.main_worktree(),
                &["fetch", "."],
                &[&format!("{onto}:{full}")],
            ),
            Some(folder) => equivalent(
                &folder,
                &["merge", "--ff-only"],
                &[onto.short()],
            ),
        };
    });
}

/// The equivalent of [`crate::pick::apply`]. `git` needs a worktree on the branch: without one, it switches
/// the main worktree first.
#[must_use = "it runs nothing: it only gives the commands"]
pub fn pick(
    project: &ProjectPath,
    commits: &[Oid],
    branch: &BranchName,
) -> Vec<GitCommand> {
    let ids: Vec<String> = commits.iter().map(ToString::to_string).collect();
    let mut words = vec!["cherry-pick"];
    words.extend(ids.iter().map(String::as_str));
    return on_branch(project, branch, &words);
}

/// The equivalent of [`crate::rebase::apply`].
#[must_use = "it runs nothing: it only gives the commands"]
pub fn rebase(
    project: &ProjectPath,
    plan: &Plan,
) -> Vec<GitCommand> {
    let folder = holder(project, &plan.branch).unwrap_or_else(|| return project.main_worktree());
    let onto = plan.onto.short();
    match plan.skipped.last() {
        None => {
            return equivalent(
                &folder,
                &["rebase"],
                &[onto, plan.branch.as_str()],
            );
        }
        // git does not see a squash merge: the command leaves out the commits up to the last skipped one
        Some(last) => {
            let start = last.oid.to_string();
            return equivalent(
                &folder,
                &["rebase", "--onto", onto],
                &[&start, plan.branch.as_str()],
            );
        }
    }
}

/// Keeps a command that ran, with the words that the user sees. [`take`] gives it.
pub(crate) fn record(
    command: &Command,
    words: Option<Vec<String>>,
) {
    let mut args = command
        .get_args()
        .map(|word| return word.to_string_lossy().into_owned());
    // The first word is `-C`
    let folder = args.nth(1).unwrap_or_default();
    let ran = GitCommand {
        // Without the `/` at the end
        folder: WorktreePath::new(Path::new(&folder).components().collect::<PathBuf>()),
        is_run: true,
        words: words.unwrap_or_else(|| return args.map(|word| return without_secret(&word)).collect()),
    };
    RAN.with_borrow_mut(|commands| commands.push(ran));
}

/// The equivalent of [`crate::worktree::remove`], and of [`crate::worktree::prune`]: git accepts a missing folder.
#[must_use = "it runs nothing: it only gives the commands"]
pub fn remove_worktree(
    project: &ProjectPath,
    folder: &WorktreePath,
) -> Vec<GitCommand> {
    let path = folder.to_string();
    return equivalent(
        &project.main_worktree(),
        &["worktree", "remove"],
        &[&path],
    );
}

/// The equivalent of [`reset::soft`].
#[must_use = "it runs nothing: it only gives the commands"]
pub fn reset(
    project: &ProjectPath,
    order: &reset::Order,
) -> Vec<GitCommand> {
    let id = order.target.to_string();
    match holder(project, &order.branch) {
        None => {
            return equivalent(
                &project.main_worktree(),
                &["branch", "--force"],
                &[order.branch.as_str(), &id],
            );
        }
        Some(folder) => return equivalent(&folder, &["reset", "--soft"], &[&id]),
    }
}

/// The equivalent of [`rewrite::apply`]. The user edits the list of an interactive rebase.
#[must_use = "it runs nothing: it only gives the commands"]
pub fn rewrite(
    project: &ProjectPath,
    order: &rewrite::Order,
) -> Vec<GitCommand> {
    let oldest = match &order.edit {
        Edit::Message { commit, .. } | Edit::MoveUp(commit) => format!("{commit}~1"),
        // The parent of the commit moves too
        Edit::MoveDown(commit) => format!("{commit}~2"),
        Edit::Revert { commit, .. } => {
            return on_branch(
                project,
                &order.branch,
                &["revert", &commit.to_string()],
            );
        }
        Edit::Squash { oldest, .. } => format!("{oldest}~1"),
    };
    return on_branch(
        project,
        &order.branch,
        &["rebase", "--interactive", &oldest],
    );
}

/// The equivalent of [`crate::settings::apply`].
#[must_use = "it runs nothing: it only gives the commands"]
pub fn set(
    project: &ProjectPath,
    change: &Change,
) -> Vec<GitCommand> {
    match change {
        Change::Create { at, name } => {
            return equivalent(
                &project.main_worktree(),
                &["branch"],
                &[name.as_str(), &at.to_string()],
            );
        }
        Change::Origin(url) => {
            let action = origin_action(project);
            return equivalent(
                &project.main_worktree(),
                &["remote", action, "origin"],
                &[&without_secret(url.as_str())],
            );
        }
        Change::Rename { from, to } => {
            return equivalent(
                &project.main_worktree(),
                &["branch", "--move"],
                &[from.as_str(), to.as_str()],
            );
        }
        Change::Upstream { branch, upstream } => {
            return upstream.as_ref().map_or_else(
                || {
                    return equivalent(
                        &project.main_worktree(),
                        &["branch", "--unset-upstream"],
                        &[branch.as_str()],
                    );
                },
                |name| return set_upstream(project, branch, name),
            );
        }
    }
}

/// The equivalent of [`stage::apply`].
#[must_use = "it runs nothing: it only gives the commands"]
pub fn stage(order: &stage::Order) -> Vec<GitCommand> {
    // `git restore --staged` fails before the first commit, and `git reset` without a path ends a merge
    let one = match order.action {
        Action::Stage => "add",
        Action::Unstage => "reset",
    };
    match &order.files {
        Files::All => {
            let all: &[&str] = match order.action {
                Action::Stage => &["add", "--all"],
                Action::Unstage => &["reset", "--", "."],
            };
            return equivalent(&order.worktree, all, &[]);
        }
        Files::One(file) => {
            let paths: Vec<String> = stage::paths_of(file).map(literal).collect();
            let mut words = vec![one, "--"];
            words.extend(paths.iter().map(String::as_str));
            return equivalent(&order.worktree, &words, &[]);
        }
    }
}

/// The equivalent of [`stash::run`] for a deletion: `git` runs for the others.
#[must_use = "it runs nothing: it only gives the commands"]
pub fn stash(
    project: &ProjectPath,
    order: &stash::Order,
) -> Vec<GitCommand> {
    let dropped = match order {
        stash::Order::Apply(..) | stash::Order::Create(..) => return Vec::new(),
        stash::Order::Drop(dropped) => dropped.oid,
    };
    return git::open_main(project)
        .ok()
        .and_then(|repo| return stash::position(&repo, dropped).ok().flatten())
        .map_or_default(|place| {
            let name = format!("stash@{{{place}}}");
            return equivalent(
                &project.main_worktree(),
                &["stash", "drop"],
                &[&name],
            );
        });
}

/// The command that brings a deleted stash back, for a shell.
#[must_use = "it runs nothing: it only gives the text of the command"]
pub fn store_stash(stash: &Stash) -> String {
    return format!(
        "git stash store -m {} {}",
        quoted(&stash.text),
        git::short_id(stash.oid)
    );
}

/// The equivalent of [`checkout::switch`].
#[must_use = "it runs nothing: it only gives the commands"]
pub fn switch(
    project: &ProjectPath,
    worktree: &WorktreePath,
    full: &RefName,
) -> Vec<GitCommand> {
    return target(project, full).map_or_default(|found| {
        let Target { create, local } = found;
        return match create {
            None => equivalent(worktree, &["switch"], &[local.as_str()]),
            Some(upstream) => equivalent(
                worktree,
                &["switch", "--track", "-c"],
                &[local.as_str(), upstream.short()],
            ),
        };
    });
}

/// The equivalent of [`tag::create`]. The creation on a remote runs `git`.
#[must_use = "it runs nothing: it only gives the commands"]
pub fn tag(
    project: &ProjectPath,
    order: &tag::Order,
) -> Vec<GitCommand> {
    if order.remote.is_some() {
        return Vec::new();
    }
    return equivalent(
        &project.main_worktree(),
        &["tag"],
        &[
            order.name.as_str(),
            &order.at.to_string(),
        ],
    );
}

/// Gives the commands that ran in this thread since the last call.
#[must_use = "the commands that it takes are lost without its value"]
pub fn take() -> Vec<GitCommand> {
    return RAN.take();
}

/// The equivalent of [`undo::apply`].
#[must_use = "it runs nothing: it only gives the commands"]
pub fn undo(
    project: &ProjectPath,
    order: &undo::Order,
) -> Vec<GitCommand> {
    let id = order.to.to_string();
    let mode = undo_mode(order.is_soft);
    match holder(project, &order.branch) {
        None => {
            return equivalent(
                &project.main_worktree(),
                &["branch", "--force"],
                &[order.branch.as_str(), &id],
            );
        }
        Some(folder) => return equivalent(&folder, &["reset", mode], &[&id]),
    }
}

/// One command that did not run. None when a name starts with `-`: `git` would read it as an option.
fn equivalent(
    folder: &WorktreePath,
    words: &[&str],
    names: &[&str],
) -> Vec<GitCommand> {
    if names.iter().any(|name| return name.starts_with('-')) {
        return Vec::new();
    }
    return vec![GitCommand {
        folder: folder.clone(),
        is_run: false,
        words: words
            .iter()
            .chain(names)
            .map(|word| return (*word).to_owned())
            .collect(),
    }];
}

/// The folder of the worktree that has the local branch.
fn holder(
    project: &ProjectPath,
    branch: &BranchName,
) -> Option<WorktreePath> {
    let repo = git::open_main(project).ok().or_none()?;
    return checkout::worktree_of(&repo, branch);
}

/// True for the full id of a commit.
fn is_id(word: &str) -> bool {
    return word.len() == 40 && word.chars().all(|letter| return letter.is_ascii_hexdigit());
}

/// True for a character that no shell changes.
const fn is_plain(letter: char) -> bool {
    return letter.is_ascii_alphanumeric()
        || matches!(
            letter,
            '%' | '+' | ',' | '-' | '.' | '/' | ':' | '=' | '@' | '_' | '~'
        );
}

/// The path for `git`, which reads some characters as a pattern.
fn literal(path: &RepoFilePath) -> String {
    let text = path.to_string();
    if text.starts_with(':') || text.contains(['*', '?', '[', '\\']) {
        return format!(":(literal){text}");
    }
    return text;
}

/// The upstream when it does not exist yet. None when it exists.
fn missing_upstream(
    project: &ProjectPath,
    name: &Upstream,
) -> Option<MissingUpstream> {
    let repo = git::open_main(project).ok().or_none()?;
    let exists = [BranchType::Local, BranchType::Remote]
        .into_iter()
        .any(|kind| return repo.find_branch(name.as_str(), kind).is_ok());
    if exists {
        return None;
    }
    let UpstreamName { branch, remote } = settings::parse_upstream(&repo, name.as_str()).or_none()?;
    return Some(MissingUpstream {
        merge: BranchName::new(branch).ok().or_none()?.full(),
        remote,
    });
}

/// A command in the worktree of the branch. Without one, the main worktree switches to the branch first.
fn on_branch(
    project: &ProjectPath,
    branch: &BranchName,
    words: &[&str],
) -> Vec<GitCommand> {
    match holder(project, branch) {
        None => {
            let mut commands = equivalent(
                &project.main_worktree(),
                &["switch"],
                &[branch.as_str()],
            );
            commands.extend(equivalent(
                &project.main_worktree(),
                words,
                &[],
            ));
            return commands;
        }
        Some(folder) => return equivalent(&folder, words, &[]),
    }
}

fn origin_action(project: &ProjectPath) -> &'static str {
    let has_origin = git::open_main(project).is_ok_and(|repo: Repository| return repo.find_remote("origin").is_ok());
    if has_origin {
        return "set-url";
    }
    return "add";
}

/// The word for a shell: between quotes when a character has a meaning there.
fn quoted(word: &str) -> String {
    // A shell replaces a `=` or a `~` at the start
    if !word.is_empty() && !word.starts_with(['=', '~']) && word.chars().all(is_plain) {
        return word.to_owned();
    }
    return format!("'{}'", word.replace('\'', r"'\''"));
}

/// The equivalent of a new upstream. `git branch` refuses one that does not exist yet: the config accepts it.
fn set_upstream(
    project: &ProjectPath,
    branch: &BranchName,
    name: &Upstream,
) -> Vec<GitCommand> {
    return missing_upstream(project, name).map_or_else(
        || {
            let option = format!("--set-upstream-to={name}");
            return equivalent(
                &project.main_worktree(),
                &["branch", &option],
                &[branch.as_str()],
            );
        },
        |MissingUpstream { merge, remote }| {
            let [remote_key, merge_key] = ["remote", "merge"].map(|key| return format!("branch.{branch}.{key}"));
            let mut commands = equivalent(
                &project.main_worktree(),
                &["config", &remote_key],
                &[remote.as_str()],
            );
            commands.extend(equivalent(
                &project.main_worktree(),
                &["config", &merge_key],
                &[merge.as_str()],
            ));
            return commands;
        },
    );
}

/// The name of a branch or of a tag without the start of its full name.
fn short_ref(full: &str) -> &str {
    return full
        .strip_prefix(LOCAL_PREFIX)
        .or_else(|| return full.strip_prefix(REMOTE_PREFIX))
        .or_else(|| return full.strip_prefix(TAG_PREFIX))
        .unwrap_or(full);
}

/// The word without the details for `git`: the ids are short, and the names of the branches too.
fn short_word(word: &str) -> String {
    if word.starts_with("--force-with-lease=") {
        return "--force-with-lease".to_owned();
    }
    if is_id(word) {
        return word.chars().take(8).collect();
    }
    match word.split_once('\n') {
        None => {}
        Some((first, _)) => return format!("{first}…"),
    }
    match word.split_once('~') {
        // An ancestor of a commit
        Some((id, rank)) if is_id(id) => return format!("{}~{rank}", short_word(id)),
        None | Some(_) => {}
    }
    match word.split_once(':') {
        // A push of a commit to a branch, or to a tag
        Some((source, name)) if is_id(source) => return short_ref(name).to_owned(),
        Some((source, name)) if name.starts_with(LOCAL_PREFIX) => {
            return format!(
                "{}:{}",
                short_ref(source),
                short_ref(name)
            );
        }
        None | Some(_) => return word.to_owned(),
    }
}

/// The branch of a switch, and the remote branch that creates it.
fn target(
    project: &ProjectPath,
    full: &RefName,
) -> Option<Target> {
    let repo = git::open_main(project).ok().or_none()?;
    return checkout::target(&repo, full).ok();
}

/// The option of `git reset` that undoes an action.
const fn undo_mode(is_soft: bool) -> &'static str {
    if is_soft {
        return "--soft";
    }
    return "--keep";
}

/// The full name of the upstream of a local branch.
fn upstream(
    project: &ProjectPath,
    branch: &BranchName,
) -> Option<RefName> {
    let repo = git::open_main(project).ok().or_none()?;
    let name = repo.branch_upstream_name(branch.full().as_str()).ok().or_none()?;
    return RefName::new(name.as_str().ok().or_none()?).ok();
}

/// The URL without its password. The user of an SSH URL stays: the URL does not work without it.
fn without_secret(word: &str) -> String {
    let has_only_user = word
        .strip_prefix("ssh://")
        .and_then(|rest| return rest.split('/').next())
        .and_then(|host| return host.rsplit_once('@'))
        .is_some_and(|(user, _)| return !user.contains(':'));
    if has_only_user {
        return word.to_owned();
    }
    return without_password(word);
}

#[cfg(test)]
mod tests {
    use crate::names::RemoteUrl;
    use git2::Signature;
    use tempfile::TempDir;

    use super::*;
    use crate::changes::ChangeKind;
    use crate::changes::ChangedFile;
    use crate::fixture::branch_name;
    use crate::fixture::ref_name;
    use crate::fixture::tag_name;
    use crate::squash::Skipped;

    const COMMIT_TEXT: &str = "0101010101010101010101010101010101010101";

    struct Shop {
        dir: TempDir,
        folder: PathBuf,
    }

    #[test]
    fn a_command_has_no_password() {
        let url = |text: &str| return without_secret(text);
        assert_eq!(
            url("https://ann:secret@example.invalid/a"),
            "https://example.invalid/a"
        );
        assert_eq!(
            url("https://secret@example.invalid/a"),
            "https://example.invalid/a"
        );
        assert_eq!(
            url("ssh://git@example.invalid/a"),
            "ssh://git@example.invalid/a"
        );
        assert_eq!(
            url("ssh://git:secret@example.invalid/a"),
            "ssh://example.invalid/a"
        );
        assert_eq!(
            url("git@example.invalid:a.git"),
            "git@example.invalid:a.git"
        );
    }

    #[test]
    fn a_command_that_ran_is_kept_one_time() {
        let mut command = Command::new("git");
        command.args([
            "-C",
            "/shop/",
            "-c",
            "http.lowSpeedLimit=1",
            "push",
            "--quiet",
        ]);
        command.args([
            &format!("--force-with-lease=refs/heads/feat/cart:{COMMIT_TEXT}"),
            "--",
            "origin",
            &format!("{COMMIT_TEXT}:refs/heads/feat/cart"),
        ]);
        record(&command, None);
        let ran = take();
        assert_eq!(ran.len(), 1);
        assert!(ran[0].is_run());
        assert_eq!(
            ran[0].short(),
            "git push --force-with-lease origin feat/cart"
        );
        assert_eq!(
            ran[0].full(),
            format!(
                "git -C /shop -c http.lowSpeedLimit=1 push --quiet \
                 --force-with-lease=refs/heads/feat/cart:{COMMIT_TEXT} -- origin {COMMIT_TEXT}:refs/heads/feat/cart"
            )
        );
        assert_eq!(take(), Vec::new(), "one time");
    }

    #[test]
    fn a_name_that_looks_like_an_option_gives_no_command() {
        assert_eq!(
            delete_branch(
                &ProjectPath::new("/shop"),
                &branch_name("--all")
            ),
            Vec::new()
        );
    }

    #[test]
    fn a_rebase_leaves_out_the_skipped_commits() {
        let id = Oid::from_bytes(&[1; 20]).unwrap();
        let mut plan = Plan {
            branch: branch_name("feat/cart"),
            onto: ref_name("refs/heads/shop"),
            onto_tip: id,
            pushed: 0,
            skipped: Vec::new(),
            tip: id,
            written: vec!["cart".to_owned()],
        };
        let shop = &ProjectPath::new("/shop");
        assert_eq!(
            rebase(shop, &plan)[0].short(),
            "git rebase shop feat/cart"
        );
        plan.skipped = vec![Skipped {
            into: id,
            oid: id,
            summary: "login form".to_owned(),
        }];
        assert_eq!(
            rebase(shop, &plan)[0].full(),
            format!("git -C /shop rebase --onto shop {COMMIT_TEXT} feat/cart")
        );
    }

    fn fulls(commands: &[GitCommand]) -> Vec<String> {
        return commands.iter().map(|command| return command.full()).collect();
    }

    fn id() -> Oid {
        return Oid::from_bytes(&[1; 20]).unwrap();
    }

    #[test]
    fn quoted_protects_the_word_from_the_shell() {
        assert_eq!(quoted("feat/cart"), "feat/cart");
        assert_eq!(quoted("$(touch a)"), "'$(touch a)'");
        assert_eq!(quoted("it's"), r"'it'\''s'");
        assert_eq!(quoted("=ls"), "'=ls'");
        assert_eq!(quoted(""), "''");
    }

    /// A repository whose worktree has `feat/cart`, with a free branch `fix` and `origin/new`.
    fn shop() -> Shop {
        let dir = TempDir::new().unwrap();
        let folder = dir.path().canonicalize().unwrap();
        let repo = Repository::init(&folder).unwrap();
        repo.set_head("refs/heads/feat/cart").unwrap();
        let tree = repo.find_tree(repo.index().unwrap().write_tree().unwrap()).unwrap();
        let ann = Signature::now("Ann", "ann@example.invalid").unwrap();
        let tip = repo
            .commit(
                Some("HEAD"),
                &ann,
                &ann,
                "one",
                &tree,
                &[],
            )
            .unwrap();
        repo.remote("origin", "https://example.invalid/a").unwrap();
        for name in [
            "refs/heads/fix",
            "refs/remotes/origin/fix",
            "refs/remotes/origin/new",
        ] {
            repo.reference(name, tip, false, "").unwrap();
        }
        repo.find_branch("fix", BranchType::Local)
            .unwrap()
            .set_upstream(Some("origin/fix"))
            .unwrap();
        return Shop { dir, folder };
    }

    fn shorts(commands: &[GitCommand]) -> Vec<String> {
        return commands.iter().map(|command| return command.short()).collect();
    }

    #[test]
    fn the_equivalents_depend_on_the_worktree_of_the_branch() {
        let Shop {
            dir: _dir,
            folder: shop,
        } = shop();
        assert_eq!(
            shorts(&pick(
                &ProjectPath::new(&shop),
                &[id()],
                &branch_name("feat/cart")
            )),
            ["git cherry-pick 01010101"]
        );
        assert_eq!(
            shorts(&pick(
                &ProjectPath::new(&shop),
                &[id(), id()],
                &branch_name("fix")
            )),
            [
                "git switch fix",
                "git cherry-pick 01010101 01010101"
            ]
        );
        let order = |branch: &str| {
            return reset::Order {
                branch: branch_name(branch),
                target: id(),
                tip: id(),
            };
        };
        assert_eq!(
            shorts(&reset(
                &ProjectPath::new(&shop),
                &order("feat/cart")
            )),
            ["git reset --soft 01010101"]
        );
        assert_eq!(
            shorts(&reset(
                &ProjectPath::new(&shop),
                &order("fix")
            )),
            ["git branch --force fix 01010101"]
        );
        assert_eq!(
            shorts(&forward(
                &ProjectPath::new(&shop),
                &branch_name("fix")
            )),
            ["git fetch . origin/fix:fix"]
        );
        assert_eq!(
            forward(
                &ProjectPath::new(&shop),
                &branch_name("feat/cart")
            ),
            Vec::new(),
            "no upstream"
        );
    }

    #[test]
    fn the_equivalents_of_a_switch_create_a_missing_branch() {
        let Shop {
            dir: _dir,
            folder: shop,
        } = shop();
        let cart = &ProjectPath::new("/shop cart");
        let branch = |full: &str| return Start::Branch(ref_name(full));
        assert_eq!(
            fulls(&switch(
                &ProjectPath::new(&shop),
                &cart.main_worktree(),
                &ref_name("refs/heads/fix")
            )),
            ["git -C '/shop cart' switch fix"]
        );
        assert_eq!(
            shorts(&switch(
                &ProjectPath::new(&shop),
                &cart.main_worktree(),
                &ref_name("refs/remotes/origin/fix")
            )),
            ["git switch fix"]
        );
        assert_eq!(
            shorts(&switch(
                &ProjectPath::new(&shop),
                &cart.main_worktree(),
                &ref_name("refs/remotes/origin/new")
            )),
            ["git switch --track -c new origin/new"]
        );
        assert_eq!(
            shorts(&add_worktree(
                &ProjectPath::new(&shop),
                &branch("refs/remotes/origin/new"),
                &cart.main_worktree()
            )),
            ["git worktree add --track -b new '/shop cart' origin/new"]
        );
        assert_eq!(
            shorts(&add_worktree(
                &ProjectPath::new(&shop),
                &branch("refs/heads/fix"),
                &cart.main_worktree()
            )),
            ["git worktree add '/shop cart' fix"]
        );
    }

    #[test]
    fn the_equivalents_of_the_actions_on_a_commit() {
        let Shop {
            dir: _dir,
            folder: shop,
        } = shop();
        let rewritten = |branch: &str, edit: Edit| {
            return shorts(&rewrite(
                &ProjectPath::new(&shop),
                &rewrite::Order {
                    branch: branch_name(branch),
                    edit,
                    tip: id(),
                },
            ));
        };
        assert_eq!(
            rewritten("feat/cart", Edit::MoveDown(id())),
            ["git rebase --interactive 01010101~2"]
        );
        let text = String::new();
        assert_eq!(
            rewritten(
                "fix",
                Edit::Revert { commit: id(), text }
            ),
            ["git switch fix", "git revert 01010101"]
        );
        let order = tag::Order {
            at: id(),
            name: tag_name("v1"),
            remote: None,
        };
        assert_eq!(
            shorts(&tag(&ProjectPath::new(&shop), &order)),
            ["git tag v1 01010101"]
        );
        let deletion = tag::Deletion {
            name: tag_name("v1"),
            remote: None,
        };
        assert_eq!(
            shorts(&delete_tag(
                &ProjectPath::new(&shop),
                &deletion
            )),
            ["git tag --delete v1"]
        );
        assert_eq!(
            short_word(&format!("{}:refs/tags/v1", id())),
            "v1"
        );
        let back = |branch: &str, is_soft: bool| {
            return shorts(&undo(
                &ProjectPath::new(&shop),
                &undo::Order {
                    branch: branch_name(branch),
                    from: id(),
                    is_soft,
                    to: id(),
                },
            ));
        };
        assert_eq!(
            back("feat/cart", false),
            ["git reset --keep 01010101"]
        );
        assert_eq!(
            back("feat/cart", true),
            ["git reset --soft 01010101"]
        );
        assert_eq!(
            back("fix", false),
            ["git branch --force fix 01010101"]
        );
        let start = Start::Commit {
            at: id(),
            name: branch_name("new"),
        };
        assert_eq!(
            shorts(&add_worktree(
                &ProjectPath::new(&shop),
                &start,
                &WorktreePath::new("/new")
            )),
            ["git worktree add -b new /new 01010101"]
        );
    }

    #[test]
    fn the_equivalents_of_the_settings_and_of_the_index() {
        let Shop {
            dir: _dir,
            folder: shop,
        } = shop();
        let one = |change: &Change| return shorts(&set(&ProjectPath::new(&shop), change)).concat();
        assert_eq!(
            one(&Change::Create {
                at: id(),
                name: branch_name("new")
            }),
            "git branch new 01010101"
        );
        assert_eq!(
            one(&Change::Origin(
                RemoteUrl::new("https://ann:secret@example.invalid/b").unwrap()
            )),
            "git remote set-url origin https://example.invalid/b"
        );
        let upstream = |name: Option<&str>| {
            return Change::Upstream {
                branch: branch_name("fix"),
                upstream: name.map(Upstream::new),
            };
        };
        assert_eq!(
            one(&upstream(Some("origin/new"))),
            "git branch --set-upstream-to=origin/new fix"
        );
        assert_eq!(
            shorts(&set(
                &ProjectPath::new(&shop),
                &upstream(Some("origin/later"))
            )),
            [
                "git config branch.fix.remote origin",
                "git config branch.fix.merge refs/heads/later"
            ],
            "not pushed yet"
        );
        assert_eq!(
            one(&upstream(None)),
            "git branch --unset-upstream fix"
        );
        let index = |action: Action, files: Files| {
            return shorts(&stage(&stage::Order {
                action,
                files,
                worktree: WorktreePath::new(shop.clone()),
            }))
            .concat();
        };
        let discarded = |effects: &[Effect]| {
            let files = effects
                .iter()
                .zip(["*.rs", "b.rs", "c.rs"])
                .map(|(effect, name)| {
                    return discard::File {
                        effect: *effect,
                        path: RepoFilePath::new(name),
                    };
                })
                .collect();
            return shorts(&discard(&discard::Order {
                files,
                worktree: WorktreePath::new(shop.clone()),
            }))
            .join(" ; ");
        };
        assert_eq!(
            discarded(&[Effect::Delete]),
            "git clean --force -- ':(literal)*.rs'"
        );
        assert_eq!(
            discarded(&[Effect::Staged]),
            "git restore -- ':(literal)*.rs'"
        );
        assert_eq!(
            discarded(&[
                Effect::LastCommit,
                Effect::Delete,
                Effect::Staged
            ]),
            "git clean --force -- b.rs ; git restore -- ':(literal)*.rs' c.rs",
            "one command for the new files, and one for the others"
        );
        let file = Files::One(ChangedFile {
            kind: ChangeKind::Renamed,
            old_path: Some(RepoFilePath::new("a")),
            path: RepoFilePath::new("*.rs"),
        });
        assert_eq!(
            index(Action::Stage, file),
            "git add -- ':(literal)*.rs' a"
        );
        assert_eq!(
            index(Action::Stage, Files::All),
            "git add --all"
        );
        assert_eq!(
            index(Action::Unstage, Files::All),
            "git reset -- ."
        );
    }
}
