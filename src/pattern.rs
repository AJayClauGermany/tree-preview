//! The wildcard patterns of `-P` and `-I`.
//!
//! `|` separates alternatives, `*` and `?` are the usual wildcards, `[...]` is
//! a character class (negated by `[^...]`), and a trailing `/` restricts an
//! alternative to directories.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;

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

    pub fn matches(&self, name: &OsStr, is_dir: bool) -> bool {
        let name: Vec<char> = String::from_utf8_lossy(name.as_bytes()).chars().collect();
        self.alternatives.iter().any(|alt| {
            // An empty alternative matches everything, as in tree.
            (alt.glob.is_empty() || glob(&alt.glob, &name, self.ignore_case))
                && (is_dir || !alt.dirs_only)
        })
    }
}

fn same(a: char, b: char, ignore_case: bool) -> bool {
    a == b || ignore_case && a.to_lowercase().eq(b.to_lowercase())
}

/// Iterative matching that only ever backtracks to the last `*`, so that
/// patterns such as `*a*a*a*b` stay cheap.
fn glob(pattern: &[char], name: &[char], ignore_case: bool) -> bool {
    let (mut p, mut n) = (0, 0);
    let mut star = None;
    while n < name.len() {
        if pattern.get(p) == Some(&'*') {
            star = Some((p + 1, n));
            p += 1;
        } else if let Some(next) = match_one(pattern, p, name[n], ignore_case) {
            p = next;
            n += 1;
        } else if let Some((star_p, star_n)) = star {
            p = star_p;
            n = star_n + 1;
            star = Some((star_p, n));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// Matches one character against the pattern element at `p`, returning the
/// index just past that element.
fn match_one(pattern: &[char], p: usize, c: char, ignore_case: bool) -> Option<usize> {
    match *pattern.get(p)? {
        '?' => Some(p + 1),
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
    fn ignoring_case() {
        let p = Pattern::new(OsStr::new("read*|[a-c]"), true);
        assert!(p.matches(OsStr::new("README"), false));
        assert!(p.matches(OsStr::new("B"), false));
    }
}
