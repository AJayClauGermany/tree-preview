//! The wildcard patterns of `-P`, `-I` and `.info` files.
//!
//! `|` separates alternatives, `*` and `?` are the usual wildcards, `**` also
//! matches slashes, `[...]` is a character class (negated by `[^...]`), and a
//! trailing `/` restricts an alternative to directories.

use std::ffi::OsStr;

use crate::sys;

#[derive(Debug)]
pub struct Pattern {
    alternatives: Vec<Alternative>,
    ignore_case: bool,
}

#[derive(Debug)]
struct Alternative {
    glob: Vec<char>,
    dirs_only: bool,
}

impl Alternative {
    /// Whether it is about paths rather than just names.
    fn has_slash(&self) -> bool {
        self.glob.contains(&'/')
    }
}

impl Pattern {
    pub fn new(pattern: &OsStr, ignore_case: bool) -> Self {
        let alternatives = pattern
            .to_string_lossy()
            .split('|')
            .map(|alt| {
                let (glob, dirs_only) = match alt.strip_suffix('/') {
                    Some(glob) => (glob, true),
                    None => (alt, false),
                };
                Alternative {
                    glob: glob.chars().collect(),
                    dirs_only,
                }
            })
            .collect();
        Pattern {
            alternatives,
            ignore_case,
        }
    }

    /// Whether this matches the last part of a path, or for patterns with a
    /// slash any number of its last parts.
    pub fn matches(&self, path: &OsStr, is_dir: bool) -> bool {
        let mut path: Vec<char> = path.to_string_lossy().chars().collect();
        if cfg!(windows) {
            for c in &mut path {
                if u8::try_from(*c).is_ok_and(sys::is_separator) {
                    *c = '/';
                }
            }
        }
        while path.len() > 1 && path.last() == Some(&'/') {
            path.pop();
        }
        let parts = || (0..path.len()).filter(|&at| at == 0 || path[at - 1] == '/');
        let name = &path[parts().next_back().unwrap_or_default()..];
        self.alternatives.iter().any(|alt| {
            let matches = |text: &[char]| glob(&alt.glob, text, self.ignore_case);
            // An empty alternative matches everything, as in tree.
            (is_dir || !alt.dirs_only)
                && (alt.glob.is_empty()
                    || matches(name)
                    || alt.has_slash() && parts().any(|at| matches(&path[at..])))
        })
    }

    /// Whether this matches all of a path.
    pub fn matches_whole(&self, path: &str, is_dir: bool) -> bool {
        let path: Vec<char> = path.chars().collect();
        self.alternatives
            .iter()
            .any(|alt| (is_dir || !alt.dirs_only) && glob(&alt.glob, &path, self.ignore_case))
    }
}

fn same(a: char, b: char, ignore_case: bool) -> bool {
    a == b || ignore_case && a.to_lowercase().eq(b.to_lowercase())
}

/// Matching that keeps track of all the positions in the pattern that the text
/// so far can lead to, so that patterns such as `*a*a*a*b` stay cheap.
fn glob(pattern: &[char], text: &[char], ignore_case: bool) -> bool {
    let mut positions = vec![false; pattern.len() + 1];
    positions[0] = true;
    skip_stars(pattern, &mut positions, true);
    for (i, &c) in text.iter().enumerate() {
        let mut next = vec![false; pattern.len() + 1];
        for p in (0..pattern.len()).filter(|&p| positions[p]) {
            if pattern[p] == '*' {
                let crosses = pattern.get(p + 1) == Some(&'*') || p > 0 && pattern[p - 1] == '*';
                next[p] |= c != '/' || crosses;
            } else if let Some(after) = match_one(pattern, p, c, ignore_case) {
                next[after] = true;
            }
        }
        positions = next;
        let at_start = text[i] == '/';
        skip_stars(pattern, &mut positions, at_start);
    }
    positions[pattern.len()]
}

/// Stars may match nothing. At the start of a part of the path, so may `**/`.
fn skip_stars(pattern: &[char], positions: &mut [bool], at_start: bool) {
    for p in 0..pattern.len() {
        if !positions[p] || pattern[p] != '*' {
            continue;
        }
        positions[p + 1] = true;
        let is_part = p == 0 || pattern[p - 1] == '/';
        if at_start && is_part && pattern[p..].starts_with(&['*', '*', '/']) {
            positions[p + 3] = true;
        }
    }
}

/// Matches one character against the pattern element at `p`, returning the
/// index just past that element.
fn match_one(pattern: &[char], p: usize, c: char, ignore_case: bool) -> Option<usize> {
    match *pattern.get(p)? {
        '?' => (c != '/').then_some(p + 1),
        '\\' if p + 1 < pattern.len() => same(pattern[p + 1], c, ignore_case).then_some(p + 2),
        '[' => match match_class(&pattern[p + 1..], c, ignore_case) {
            Some((matched, len)) => matched.then_some(p + 1 + len),
            // Unterminated: take the bracket literally.
            None => (c == '[').then_some(p + 1),
        },
        literal => same(literal, c, ignore_case).then_some(p + 1),
    }
}

/// `class` starts just after the `[`. Returns whether `c` is in the class, and
/// the length of the class including the closing `]`.
fn match_class(class: &[char], c: char, ignore_case: bool) -> Option<(bool, usize)> {
    let negated = matches!(class.first(), Some('^' | '!'));
    let first = usize::from(negated);
    let mut i = first;
    let mut found = false;
    loop {
        let lo = *class.get(i)?;
        if lo == ']' && i > first {
            return Some((found != negated, i + 1));
        }
        if class.get(i + 1) == Some(&'-') && class.get(i + 2).is_some_and(|&hi| hi != ']') {
            let range = lo..=class[i + 2];
            found |= range.contains(&c)
                || ignore_case
                    && (c.to_lowercase().any(|c| range.contains(&c))
                        || c.to_uppercase().any(|c| range.contains(&c)));
            i += 3;
        } else {
            found |= same(lo, c, ignore_case);
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(pattern: &str, name: &str) -> bool {
        Pattern::new(OsStr::new(pattern), false).matches(OsStr::new(name), false)
    }

    #[test]
    fn wildcards() {
        assert!(m("*.rs", "main.rs"));
        assert!(!m("*.rs", "main.rs.bak"));
        assert!(m("a*b*c", "aXbXbc"));
        assert!(m("?.txt", "é.txt"));
        assert!(!m("?.txt", ".txt"));
        assert!(m("*", ""));
        assert!(!m("*a*a*a*a*a*a*a*b", &"a".repeat(200)));
    }

    #[test]
    fn classes() {
        assert!(m("[a-c]x", "bx"));
        assert!(!m("[^a-c]x", "bx"));
        assert!(m("[]]", "]"));
        assert!(m("[a", "[a"));
        assert!(m("[a-]", "-"));
        assert!(m(r"\*", "*") && !m(r"\*", "x"));
    }

    #[test]
    fn alternatives_and_directories() {
        assert!(m("*.c|*.h", "a.h"));
        assert!(!m("*.c|*.h", "a.rs"));
        assert!(m("a|", "anything"));
        let dir = Pattern::new(OsStr::new("target/"), false);
        assert!(dir.matches(OsStr::new("target"), true));
        assert!(!dir.matches(OsStr::new("target"), false));
    }

    #[test]
    fn paths() {
        assert!(m("src/*.rs", "a/src/x.rs"));
        assert!(!m("src/*.rs", "a/src/b/x.rs"));
        assert!(!m("rc/*.rs", "src/x.rs"));
        assert!(m("src/**/x.rs", "src/x.rs"));
        assert!(m("src/**/x.rs", "a/src/b/c/x.rs"));
        assert!(!m("src/**/x.rs", "src/b/yx.rs"));
        assert!(m("src/**", "src/b/c"));
        assert!(m("**/x", "x"));
        assert!(m("*.rs", "a/x.rs"));
        assert!(!m("a*", "a/x.rs"));
        assert!(m("a", "b/a/"));
    }

    #[test]
    fn ignoring_case() {
        let p = Pattern::new(OsStr::new("read*|[a-c]"), true);
        assert!(p.matches(OsStr::new("README"), false));
        assert!(p.matches(OsStr::new("B"), false));
    }
}
