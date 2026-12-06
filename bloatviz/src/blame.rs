//! Ties each byte of a binary to the commit that last changed the source line it came from.
//!
//! Bloaty's `inlines` source labels bytes `path:line`. [`Blame::load`] runs `git blame` on every
//! path it finds in a checkout and records the commit behind each labelled line.

use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    num::NonZero,
    panic,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

use thiserror::Error;

/// A commit that last changed one or more source lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    /// Author time, in seconds since the Unix epoch.
    pub time: i64,
    /// The commit's abbreviated id.
    pub id: String,
    /// The first line of the commit message.
    pub summary: String,
}

/// The commit's date, abbreviated id and summary on one line.
impl std::fmt::Display for Commit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.id.bytes().all(|b| b == b'0') {
            return write!(f, "{} not committed yet", date(self.time));
        }
        write!(f, "{} {} {}", date(self.time), self.id, self.summary)
    }
}

/// The commit behind each `path:line` label that `git blame` could account for.
#[derive(Debug, Clone, Default)]
pub struct Blame<'l> {
    commits: Vec<Commit>,
    labels: HashMap<&'l str, Found>,
}

/// What blame found for one label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Origin<'b> {
    /// The commit that last changed the line.
    Commit(&'b Commit),
    /// The file is in the checkout, but git doesn't track it.
    Untracked,
    /// The path doesn't exist under the checkout.
    OutsideCheckout,
    /// The file has no such line, or git couldn't date the commit behind it.
    NoLine,
    /// The label isn't `path:line` with a line above 0.
    NotALine,
    /// The label wasn't passed to [`Blame::load`].
    Unknown,
}

/// [`Origin`], with the commit as an index into [`Blame::commits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    Commit(usize),
    Untracked,
    OutsideCheckout,
    NoLine,
    NotALine,
}

impl<'l> Blame<'l> {
    /// Blames every `path:line` label whose path is a file tracked in the checkout at `repo`, and
    /// records why the others weren't.
    ///
    /// A relative path is taken from `repo`. An absolute one counts only if it lies under `repo`.
    /// Fails if `git ls-files`, or `git blame` on a tracked file, fails.
    pub fn load(
        repo: &Path,
        labels: impl IntoIterator<Item = &'l str>,
    ) -> Result<Self, BlameError> {
        let inside = git()
            .arg("-C")
            .arg(repo)
            .args(["rev-parse", "--is-inside-work-tree"])
            .output()
            .map_err(BlameError::Git)?;
        let answer = String::from_utf8_lossy(&inside.stdout);
        if !inside.status.success() || answer.trim() != "true" {
            let stderr = String::from_utf8_lossy(&inside.stderr);
            let reason = match stderr.trim() {
                "" => format!("git says '{}'", answer.trim()),
                stderr => stderr.to_owned(),
            };
            return Err(BlameError::NotARepo(repo.to_owned(), reason));
        }
        let root = repo
            .canonicalize()
            .map_err(|e| BlameError::Repo(repo.to_owned(), e))?;
        let mut files = Files::new(&root)?;
        let places = labels
            .into_iter()
            .map(|label| (label, files.place(label)))
            .collect::<Vec<_>>();
        let texts = in_parallel(&files.paths, |path| {
            run_git(&root, &["blame", "--porcelain"], Some(path))
        });
        let mut blame = Self::default();
        let mut ids = HashMap::new();
        let lines = texts
            .into_iter()
            .map(|text| Ok(parse_porcelain(&text?, &mut blame.commits, &mut ids)))
            .collect::<Result<Vec<_>, BlameError>>()?;
        for (label, place) in places {
            let found = match place {
                Place::Line { file, line } => lines[file]
                    .get(line - 1)
                    .copied()
                    .flatten()
                    .map_or(Found::NoLine, Found::Commit),
                Place::Settled(found) => found,
            };
            blame.labels.insert(label, found);
        }
        Ok(blame)
    }

    /// What blame found for `label`.
    #[must_use]
    pub fn origin(&self, label: &str) -> Origin<'_> {
        match self.labels.get(label) {
            Some(Found::Commit(i)) => Origin::Commit(&self.commits[*i]),
            Some(Found::Untracked) => Origin::Untracked,
            Some(Found::OutsideCheckout) => Origin::OutsideCheckout,
            Some(Found::NoLine) => Origin::NoLine,
            Some(Found::NotALine) => Origin::NotALine,
            None => Origin::Unknown,
        }
    }

    /// The commit behind `label`, if it was blamed.
    #[must_use]
    pub fn get(&self, label: &str) -> Option<&Commit> {
        match self.origin(label) {
            Origin::Commit(commit) => Some(commit),
            _ => None,
        }
    }

    /// Whether no label was blamed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.labels.values().any(|f| matches!(f, Found::Commit(_)))
    }
}

#[cfg(test)]
impl<'l> Blame<'l> {
    /// Blames each label on its own commit, made at the given time.
    pub(crate) fn from_times(labels: &[(&'l str, i64)]) -> Self {
        let mut blame = Self::default();
        for &(label, time) in labels {
            blame
                .labels
                .insert(label, Found::Commit(blame.commits.len()));
            blame.commits.push(Commit {
                time,
                id: format!("{:07}", blame.commits.len()),
                summary: label.to_owned(),
            });
        }
        blame
    }
}

/// `git blame` couldn't be run on the checkout.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum BlameError {
    /// The `git` executable couldn't be run.
    #[error("couldn't run git")]
    Git(#[source] std::io::Error),
    /// The path given isn't inside a git work tree, for the reason given.
    #[error("'{}' isn't inside a git work tree: {}", .0.display(), .1)]
    NotARepo(PathBuf, String),
    /// The checkout's path couldn't be resolved.
    #[error("couldn't resolve '{}'", .0.display())]
    Repo(PathBuf, #[source] std::io::Error),
    /// A git command failed.
    #[error("`git {command}` failed: {stderr}")]
    Failed {
        /// The git subcommand and its arguments.
        command: String,
        /// What git wrote to stderr.
        stderr: String,
    },
}

fn split_label(label: &str) -> Option<(&str, usize)> {
    let (path, line) = label.rsplit_once(':')?;
    let line = line.parse().ok().filter(|&l| l > 0)?;
    Some((path, line))
}

/// The files labels name, each listed once, however many ways labels spell its path.
struct Files<'r, 'l> {
    root: &'r Path,
    tracked: HashSet<PathBuf>,
    by_path: HashMap<&'l str, File>,
    by_file: HashMap<PathBuf, usize>,
    /// The tracked files to blame, relative to `root`.
    paths: Vec<PathBuf>,
}

impl<'r, 'l> Files<'r, 'l> {
    fn new(root: &'r Path) -> Result<Self, BlameError> {
        let tracked = run_git(root, &["ls-files", "-z"], None)?
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .collect();
        Ok(Self {
            root,
            tracked,
            by_path: HashMap::new(),
            by_file: HashMap::new(),
            paths: Vec::new(),
        })
    }

    /// Where `label` points, adding its file to [`Files::paths`] if it needs blaming.
    fn place(&mut self, label: &'l str) -> Place {
        let Some((path, line)) = split_label(label) else {
            return Place::Settled(Found::NotALine);
        };
        match self.file(path) {
            File::Untracked => Place::Settled(Found::Untracked),
            File::OutsideCheckout => Place::Settled(Found::OutsideCheckout),
            File::Tracked(file) => Place::Line { file, line },
        }
    }

    fn file(&mut self, path: &'l str) -> File {
        if let Some(&file) = self.by_path.get(path) {
            return file;
        }
        let file = match resolve(self.root, path) {
            None => File::OutsideCheckout,
            Some(rel) if !self.tracked.contains(&rel) => File::Untracked,
            Some(rel) => File::Tracked(match self.by_file.entry(rel) {
                Entry::Occupied(e) => *e.get(),
                Entry::Vacant(e) => {
                    self.paths.push(e.key().clone());
                    *e.insert(self.paths.len() - 1)
                }
            }),
        };
        self.by_path.insert(path, file);
        file
    }
}

/// Where a label points, before blame runs.
enum Place {
    /// A line of the file at this index in [`Files::paths`].
    Line { file: usize, line: usize },
    /// Blame has nothing to say about it.
    Settled(Found),
}

/// Where a label's path leads.
#[derive(Debug, Clone, Copy)]
enum File {
    /// The index of the file in [`Files::paths`].
    Tracked(usize),
    Untracked,
    OutsideCheckout,
}

/// At most this many `git blame` processes run at once.
const WORKERS: usize = 8;

/// `job` applied to each item, a few items at a time, in the items' order.
fn in_parallel<T: Sync, R: Send>(items: &[T], job: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = thread::available_parallelism()
        .map_or(1, NonZero::get)
        .min(WORKERS)
        .min(items.len());
    let next = AtomicUsize::new(0);
    let mut results = items.iter().map(|_| None).collect::<Vec<_>>();
    thread::scope(|scope| {
        let handles = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else { break };
                        done.push((i, job(item)));
                    }
                    done
                })
            })
            .collect::<Vec<_>>();
        for handle in handles {
            match handle.join() {
                Ok(done) => {
                    for (i, result) in done {
                        results[i] = Some(result);
                    }
                }
                Err(payload) => panic::resume_unwind(payload),
            }
        }
    });
    results.into_iter().flatten().collect()
}

/// `path` relative to `root`, after resolving symlinks, `.` and `..`, if it exists under `root`.
fn resolve(root: &Path, path: &str) -> Option<PathBuf> {
    let full = root.join(path).canonicalize().ok()?;
    full.strip_prefix(root).ok().map(Path::to_path_buf)
}

/// The `git` command. Tests run it without the user's and the system's config.
fn git() -> Command {
    let mut git = Command::new("git");
    if cfg!(test) {
        git.env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
    }
    git
}

/// Runs git in `root` on `path`, if given, and returns what it printed.
fn run_git(root: &Path, args: &[&str], path: Option<&Path>) -> Result<String, BlameError> {
    let mut command = git();
    command.arg("-C").arg(root).args(args);
    if let Some(path) = path {
        command.arg("--").arg(path);
    }
    let out = command.output().map_err(BlameError::Git)?;
    if !out.status.success() {
        let mut command = args.join(" ");
        if let Some(path) = path {
            command = format!("{command} {}", path.display());
        }
        return Err(BlameError::Failed {
            command,
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Each line's index into `commits`, by line number from 1, adding commits not yet in `ids`.
///
/// Lines whose commit has no valid author time are left out.
fn parse_porcelain(
    text: &str,
    commits: &mut Vec<Commit>,
    ids: &mut HashMap<String, usize>,
) -> Vec<Option<usize>> {
    let mut lines = Vec::new();
    let mut current = None;
    let mut undated = HashSet::new();
    for row in text.lines() {
        if row.starts_with('\t') {
            continue;
        }
        let mut words = row.split(' ');
        let first = words.next().unwrap_or_default();
        if matches!(first.len(), 40 | 64) && first.bytes().all(|b| b.is_ascii_hexdigit()) {
            let Some(line) = words.nth(1).and_then(|n| n.parse::<usize>().ok()) else {
                continue;
            };
            if line == 0 {
                continue;
            }
            let index = *ids.entry(first.to_owned()).or_insert_with(|| {
                undated.insert(commits.len());
                commits.push(Commit {
                    time: 0,
                    id: first[..7].to_owned(),
                    summary: String::new(),
                });
                commits.len() - 1
            });
            if lines.len() < line {
                lines.resize(line, None);
            }
            lines[line - 1] = Some(index);
            current = Some(index);
        } else if let Some(index) = current {
            if let Some(time) = row.strip_prefix("author-time ") {
                if let Ok(time) = time.parse() {
                    commits[index].time = time;
                    undated.remove(&index);
                }
            } else if let Some(summary) = row.strip_prefix("summary ") {
                summary.clone_into(&mut commits[index].summary);
            }
        }
    }
    for line in &mut lines {
        if line.is_some_and(|i| undated.contains(&i)) {
            *line = None;
        }
    }
    lines
}

/// The UTC date, as `YYYY-MM-DD`, of a time in seconds since the Unix epoch.
fn date(unix: i64) -> String {
    // Howard Hinnant's civil_from_days: https://howardhinnant.github.io/date_algorithms.html
    let z = unix.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    #[test]
    fn porcelain_gives_each_line_its_commit() {
        let text = format!(
            "{B} 1 2 1\nauthor-time 200\nsummary second\nfilename f\n\tlet b;\n\
             {A} 1 1 1\nauthor-time 100\nsummary first\nfilename f\n\tlet a;\n\
             {A} 2 3 1\nfilename f\n\tlet c;\n"
        );
        let mut commits = Vec::new();
        let lines = parse_porcelain(&text, &mut commits, &mut HashMap::new());
        let ids = lines
            .iter()
            .map(|l| commits[l.unwrap()].id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(ids, ["aaaaaaa", "bbbbbbb", "aaaaaaa"]);
        assert_eq!(commits[lines[0].unwrap()].time, 100);
        assert_eq!(commits[lines[1].unwrap()].summary, "second");
    }

    #[test]
    fn lines_without_a_valid_author_time_are_left_out() {
        let text = format!(
            "{A} 1 1 1\nauthor-time soon\nsummary bad\n\tx\n\
             {B} 2 2 1\nsummary no time\n\ty\n"
        );
        let lines = parse_porcelain(&text, &mut Vec::new(), &mut HashMap::new());
        assert_eq!(lines, [None, None]);
    }

    #[test]
    fn porcelain_reuses_commits_seen_in_earlier_files() {
        let mut commits = Vec::new();
        let mut ids = HashMap::new();
        parse_porcelain(&format!("{A} 1 1 1\n\tx\n"), &mut commits, &mut ids);
        let lines = parse_porcelain(&format!("{A} 1 1 1\n\ty\n"), &mut commits, &mut ids);
        assert_eq!(commits.len(), 1);
        assert_eq!(lines, [Some(0)]);
    }

    #[test]
    fn uncommitted_lines_say_so() {
        let commit = Commit {
            time: 0,
            id: "0000000".to_owned(),
            summary: "Version of f from f".to_owned(),
        };
        assert_eq!(commit.to_string(), "1970-01-01 not committed yet");
    }

    #[test]
    fn labels_need_a_path_and_a_line_above_zero() {
        assert_eq!(split_label("src/cli.rs:12"), Some(("src/cli.rs", 12)));
        assert_eq!(split_label("src/cli.rs:0"), None);
        assert_eq!(split_label("[section .text]"), None);
    }

    #[test]
    fn absolute_paths_must_lie_under_the_checkout() {
        let root = &Path::new(env!("CARGO_MANIFEST_DIR"))
            .canonicalize()
            .unwrap();
        let inside = root.join("Cargo.toml");
        assert_eq!(
            resolve(root, inside.to_str().unwrap()),
            Some(PathBuf::from("Cargo.toml"))
        );
        assert_eq!(
            resolve(root, "./Cargo.toml"),
            Some(PathBuf::from("Cargo.toml"))
        );
        assert_eq!(
            resolve(root, "src/../Cargo.toml"),
            Some(PathBuf::from("Cargo.toml"))
        );
        assert_eq!(resolve(root, "/etc/hostname"), None);
        assert_eq!(resolve(root, "no/such/file.rs"), None);
    }

    #[test]
    fn dates_are_utc_calendar_days() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(-86_400), "1969-12-31");
        assert_eq!(date(951_782_400), "2000-02-29");
        assert_eq!(date(1_733_443_200 + 86_399), "2024-12-06");
    }

    #[test]
    fn parallel_results_keep_the_items_order() {
        let items = (0..100).collect::<Vec<u64>>();
        let squares = in_parallel(&items, |n| n * n);
        assert_eq!(squares, items.iter().map(|n| n * n).collect::<Vec<_>>());
        assert!(in_parallel(&[] as &[u8], |_| ()).is_empty());
    }

    #[test]
    #[should_panic(expected = "job 7")]
    fn a_panicking_job_panics_the_caller() {
        in_parallel(&(0..20).collect::<Vec<_>>(), |&n| {
            assert_ne!(n, 7, "job {n}")
        });
    }

    /// A git repository in a temporary directory, removed when dropped.
    struct Repo(PathBuf);

    impl Repo {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("bloatviz-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let repo = Self(dir);
            repo.git(&["init", "-q"], "@0 +0000");
            repo
        }

        fn git(&self, args: &[&str], time: &str) {
            let ok = git()
                .arg("-C")
                .arg(&self.0)
                .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
                .args(args)
                .env("GIT_AUTHOR_DATE", time)
                .env("GIT_COMMITTER_DATE", time)
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok, "git {args:?} failed");
        }

        fn commit(&self, file: &str, contents: &str, message: &str, time: &str) {
            std::fs::write(self.0.join(file), contents).unwrap();
            self.git(&["add", file], time);
            self.git(&["commit", "-qm", message], time);
        }
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn blames_tracked_lines_in_a_checkout() {
        let repo = Repo::new("blame");
        repo.commit("a.rs", "one\ntwo\n", "first", "@100 +0000");
        repo.commit("a.rs", "one\nTWO\n", "second", "@86500 +0000");
        repo.commit("b.rs", "three\n", "third", "@172900 +0000");
        std::fs::write(repo.0.join("untracked.rs"), "x\n").unwrap();

        let labels = [
            "a.rs:1",
            "b.rs:1",
            "a.rs:2",
            "a.rs:9",
            "untracked.rs:1",
            "nowhere.rs:1",
            "[section .text]",
        ];
        let blame = Blame::load(&repo.0, labels).unwrap();

        assert_eq!(blame.get("a.rs:1").unwrap().summary, "first");
        assert_eq!(blame.get("b.rs:1").unwrap().summary, "third");
        assert!(
            blame
                .get("a.rs:2")
                .unwrap()
                .to_string()
                .starts_with("1970-01-02 ")
        );
        assert_eq!(blame.origin("a.rs:9"), Origin::NoLine);
        assert_eq!(blame.origin("untracked.rs:1"), Origin::Untracked);
        assert_eq!(blame.origin("nowhere.rs:1"), Origin::OutsideCheckout);
        assert_eq!(blame.origin("[section .text]"), Origin::NotALine);
        assert_eq!(blame.origin("never.rs:1"), Origin::Unknown);
        assert!(blame.get("a.rs:9").is_none());
        assert!(!blame.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn blames_a_file_through_a_symlink() {
        let repo = Repo::new("blame-link");
        repo.commit("a.rs", "one\n", "first", "@100 +0000");
        std::os::unix::fs::symlink(&repo.0, repo.0.join("link")).unwrap();
        let through = format!("{}/link/a.rs:1", repo.0.display());
        let blame = Blame::load(&repo.0, [through.as_str(), "./a.rs:1"]).unwrap();
        assert_eq!(blame.get(&through).unwrap().summary, "first");
        assert_eq!(blame.get("./a.rs:1").unwrap().summary, "first");
    }

    #[test]
    fn a_failing_blame_is_an_error() {
        let repo = Repo::new("blame-fail");
        repo.commit("a.rs", "one\n", "first", "@100 +0000");
        repo.git(&["config", "blame.ignoreRevsFile", "missing"], "@0 +0000");

        let result = Blame::load(&repo.0, ["a.rs:1"]);
        let Err(BlameError::Failed { command, stderr }) = result else {
            panic!("expected a git failure, got {result:?}");
        };
        assert_eq!(command, "blame --porcelain a.rs");
        assert!(stderr.contains("missing"), "{stderr}");
    }

    #[test]
    fn a_directory_outside_git_is_an_error() {
        let err = Blame::load(Path::new("/"), []).unwrap_err();
        let BlameError::NotARepo(_, reason) = err else {
            panic!("expected NotARepo, got {err:?}");
        };
        assert!(reason.contains("not a git repository"), "{reason}");
    }

    #[test]
    fn the_git_directory_is_not_a_work_tree() {
        let repo = Repo::new("blame-git-dir");
        let err = Blame::load(&repo.0.join(".git"), []).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!(
                "'{}' isn't inside a git work tree: git says 'false'",
                repo.0.join(".git").display()
            )
        );
    }
}
