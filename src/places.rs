//! Finds out which lines of which files `--at` is about, going by an argument
//! such as `src/main.rs:12` or by whatever another program has printed.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

/// The lines of a file that `--at` is about.
#[derive(Debug, Default)]
pub struct FileLines {
    pub named: Vec<usize>,
    /// Those that a diff changes. There are usually many, so that what they are
    /// part of is of more interest than each of them.
    pub changed: Vec<usize>,
}

/// Lines by file, with the files in the order they were first mentioned in.
#[derive(Debug, Default)]
pub struct Places {
    pub files: Vec<PathBuf>,
    pub lines: HashMap<PathBuf, FileLines>,
}

impl Places {
    /// Resolves the values of `--at`, where `-` stands for standard input.
    pub fn read(args: &[OsString]) -> Result<Places, String> {
        let mut places = Places::default();
        for arg in args {
            if arg == "-" {
                let mut text = Vec::new();
                io::stdin()
                    .read_to_end(&mut text)
                    .map_err(|err| format!("standard input: {err}"))?;
                places.scan(&String::from_utf8_lossy(&text));
                if places.files.is_empty() {
                    return Err("--at - found nothing like FILE:LINE in its input, \
                         or none of the files exist here"
                        .into());
                }
            } else {
                let arg = arg.to_string_lossy();
                let place = find(&arg, |path| path.is_file()).ok_or_else(|| {
                    match find(&arg, |_| true) {
                        Some((path, _)) => format!("{}: no such file", path.display()),
                        None => format!(
                            "Invalid --at `{arg}', must be FILE:LINE, or - to read \
                             the output of grep, a compiler or git diff"
                        ),
                    }
                })?;
                places.of(place.0).named.push(place.1);
            }
        }
        Ok(places)
    }

    /// The lines of a file.
    fn of(&mut self, path: PathBuf) -> &mut FileLines {
        if !self.lines.contains_key(&path) {
            self.files.push(path.clone());
        }
        self.lines.entry(path).or_default()
    }

    fn scan(&mut self, text: &str) {
        let mut known: HashMap<PathBuf, bool> = HashMap::new();
        let mut exists = |path: &Path| *known.entry(path.into()).or_insert_with(|| path.is_file());
        // The changed file, for as long as the text is a diff.
        let mut changed: Option<PathBuf> = None;
        // The next line of the hunk in the new version, and how many are left
        // of the old and the new one.
        let mut hunk = (0, 0usize, 0usize);
        for line in text.lines() {
            let (at, old, new) = &mut hunk;
            if *old > 0 || *new > 0 {
                let is_change = line.starts_with(['+', '-']);
                if is_change && let Some(path) = &changed {
                    self.of(path.clone()).changed.push(*at);
                }
                if !line.starts_with(['+', '\\']) {
                    *old = old.saturating_sub(1);
                }
                if !line.starts_with(['-', '\\']) {
                    *new = new.saturating_sub(1);
                    *at += 1;
                }
            } else if let Some(path) = line.strip_prefix("+++ ") {
                changed = changed_file(path);
            } else if let Some(found) = HUNK.captures(line) {
                let number = |i: usize| found.get(i).map_or(1, |n| n.as_str().parse().unwrap_or(0));
                hunk = (number(2).max(1), number(1), number(3));
            } else if let Some((path, line)) = find(line, &mut exists) {
                self.of(path).named.push(line);
            }
        }
    }
}

static HUNK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^@@ -\d+(?:,(\d+))? \+(\d+)(?:,(\d+))? @@").unwrap());

/// How programs write down a place, from the most to the least specific.
static FORMATS: LazyLock<[Regex; 3]> = LazyLock::new(|| {
    [
        // grep, most compilers and our own --flat, where names may have spaces.
        r"^(.+?):([0-9]+)(?:[-:]|$)",
        // Python.
        r#"File "(.+?)", line ([0-9]+)"#,
        // Somewhere in a line, as in the stack traces of most languages.
        r#"([^\s"'`()\[\]<>|]+?)[:(]([0-9]+)"#,
    ]
    .map(|format| Regex::new(format).unwrap())
});

/// The first place in a line whose file is acceptable.
fn find(text: &str, mut accept: impl FnMut(&Path) -> bool) -> Option<(PathBuf, usize)> {
    FORMATS.iter().find_map(|format| {
        format.captures_iter(text).find_map(|found| {
            let line = found[2].parse().ok().filter(|&line| line > 0)?;
            let path = PathBuf::from(&found[1]);
            accept(&path).then_some((path, line))
        })
    })
}

/// Finds a file named by a diff. Git names them from the top of the repository,
/// which may be above the current directory.
fn changed_file(name: &str) -> Option<PathBuf> {
    let name = name.split('\t').next()?.trim_end();
    let names = [name.split_once('/').map_or(name, |(_, rest)| rest), name];
    let mut above = PathBuf::new();
    for dir in std::env::current_dir().ok()?.ancestors() {
        if let Some(name) = names.iter().find(|name| dir.join(name).is_file()) {
            return Some(above.join(name));
        }
        if dir.join(".git").exists() {
            break;
        }
        above.push("..");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_found_in_all_sorts_of_output() {
        for (text, path, line) in [
            ("src/a.rs:12", "src/a.rs", 12),
            ("src/a.rs:12:5: error: no", "src/a.rs", 12),
            ("my file.c:3:int x = 1:2;", "my file.c", 3),
            ("a.rs:12-30: fn f()", "a.rs", 12),
            ("  --> src/a.rs:7:9", "src/a.rs", 7),
            ("  File \"x/y z.py\", line 40, in f", "x/y z.py", 40),
            ("    at f (/x/y.js:10:5)", "/x/y.js", 10),
            ("a.ts(4,2): error TS1005", "a.ts", 4),
            ("\t/go/x.go:99 +0x1d", "/go/x.go", 99),
        ] {
            let found = find(text, |p| p == Path::new(path));
            assert_eq!(found, Some((path.into(), line)), "{text}");
        }
        assert_eq!(find("nothing to see here", |_| true), None);
        assert_eq!(find("a.rs:0", |_| true), None);
    }
}
