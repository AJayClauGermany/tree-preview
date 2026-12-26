//! Suggests names that exist in place of one that does not.

use std::collections::{HashMap, HashSet};

use super::search::last_part;

/// How many names to suggest.
const MAX_NAMES: usize = 5;

/// How far a name in the files is from the wanted one, and how often it occurs.
type Found = HashMap<String, (usize, usize)>;

/// A name that was not found.
pub struct Wanted {
    /// In lower case and without underscores, since it is easy to be wrong
    /// about these.
    folded: Vec<char>,
}

impl Wanted {
    /// Takes a name or a regular expression that amounts to one.
    pub fn new(pattern: &str) -> Option<Self> {
        let name = pattern.trim_start_matches('^').trim_end_matches(['$', '(']);
        let name = name.replace("\\b", "").replace('\\', "");
        let name = last_part(&name);
        let folded = fold(name);
        let is_name = name.chars().all(|c| c.is_alphanumeric() || c == '_');
        (is_name && folded.len() >= 3).then_some(Wanted { folded })
    }

    /// How different a name is, if it is not too different to be meant.
    fn distance(&self, name: &str) -> Option<usize> {
        let (short, long) = (name.len().min(self.folded.len()), name.len());
        if long > 4 * self.folded.len() || short < 3 {
            return None;
        }
        let name = fold(name);
        let most = name.len().max(self.folded.len()) / 3;
        if name.len().abs_diff(self.folded.len()) <= most {
            let distance = edits(&name, &self.folded);
            if distance <= most {
                return Some(distance);
            }
        }
        let contains = |long: &[char], short: &[char]| {
            short.len() >= 4 && long.windows(short.len()).any(|part| part == short)
        };
        (contains(&name, &self.folded)
            || contains(&self.folded, &name) && 2 * name.len() >= self.folded.len())
        .then(|| most + name.len().abs_diff(self.folded.len()))
    }
}

fn fold(name: &str) -> Vec<char> {
    let letters = name.chars().filter(|c| *c != '_');
    letters.flat_map(char::to_lowercase).collect()
}

/// The number of letters to insert, remove or replace to get from `a` to `b`.
pub fn edits(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let replaced = diagonal + usize::from(x != y);
            diagonal = row[j + 1];
            row[j + 1] = replaced.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}

/// Finds the names in a file that are similar to a wanted one.
pub fn find(wanted: &[Wanted], source: &str) -> Found {
    let names: HashSet<&str> = source
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|name| !name.starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    let distance = |name: &str| wanted.iter().filter_map(|w| w.distance(name)).min();
    names
        .into_iter()
        .filter_map(|name| Some((name.to_owned(), (distance(name)?, 1))))
        .collect()
}

pub fn merge(mut a: Found, b: Found) -> Found {
    for (name, (distance, count)) in b {
        a.entry(name).or_insert((distance, 0)).1 += count;
    }
    a
}

/// The closest names, and among equally close ones the most common.
pub fn best(found: Found) -> Vec<String> {
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort_by(|(a, (a_distance, a_count)), (b, (b_distance, b_count))| {
        let order = a_distance.cmp(b_distance).then(b_count.cmp(a_count));
        order.then_with(|| a.cmp(b))
    });
    let names = found.into_iter().map(|(name, _)| name);
    names.take(MAX_NAMES).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typos_and_other_spellings_are_recognised() {
        let source = "fn parse_glob() { new_client(); ParseGlobs; client } fn unrelated() {}";
        let similar = |name: &str| best(find(&[Wanted::new(name).unwrap()], source));
        assert_eq!(similar("^parseGlob$"), ["parse_glob", "ParseGlobs"]);
        assert_eq!(similar("Foo.new_clinet"), ["new_client"]);
        assert_eq!(similar("client"), ["client", "new_client"]);
        assert!(similar("xyzzy").is_empty());
        assert!(Wanted::new("a|b").is_none() && Wanted::new("^x$").is_none());
    }
}
