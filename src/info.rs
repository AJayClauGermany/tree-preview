//! `.info` files, which annotate the files next to and below them.
//!
//! They consist of one or more patterns on a line each, followed by lines that
//! start with a tab and hold the text about whatever matches the patterns.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use crate::pattern::Pattern;

pub struct InfoFile {
    /// What the patterns are relative to.
    base: PathBuf,
    notes: Vec<Note>,
}

#[derive(Default)]
struct Note {
    patterns: Vec<Pattern>,
    text: Vec<String>,
}

impl InfoFile {
    pub fn load(file: &Path, base: &Path) -> Option<Self> {
        let source = fs::read(file).ok()?;
        Some(InfoFile {
            base: base.to_owned(),
            notes: parse(&String::from_utf8_lossy(&source)),
        })
    }

    /// The nearest one in the directories above `dir`, which is absolute.
    pub fn above(dir: &Path) -> Option<Self> {
        dir.ancestors()
            .skip(1)
            .find_map(|dir| InfoFile::load(&dir.join(".info"), dir))
    }

    /// The text about a file, given its path in the listing and in full.
    pub fn find(&self, path: &Path, absolute: &Path, is_dir: bool) -> Option<Vec<String>> {
        let relative = path
            .strip_prefix(&self.base)
            .or_else(|_| absolute.strip_prefix(&self.base))
            .ok()?;
        let relative = relative.to_string_lossy().replace('\\', "/");
        self.notes
            .iter()
            .find(|note| {
                let mut patterns = note.patterns.iter();
                patterns.any(|p| p.matches_whole(&relative, is_dir))
            })
            .map(|note| note.text.clone())
    }
}

fn parse(source: &str) -> Vec<Note> {
    let mut notes: Vec<Note> = Vec::new();
    let mut note = Note::default();
    for line in source.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if let Some(text) = line.strip_prefix('\t') {
            note.text.push(text.trim_end().to_owned());
            continue;
        }
        if !note.text.is_empty() {
            notes.push(std::mem::take(&mut note));
        }
        let pattern = line.trim_end().trim_start_matches('/');
        note.patterns.push(Pattern::new(OsStr::new(pattern), false));
    }
    notes.push(note);
    // Text before the first pattern belongs to nothing.
    notes.retain(|note| !note.patterns.is_empty() && !note.text.is_empty());
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_apply_to_patterns() {
        let file = InfoFile {
            base: "p".into(),
            notes: parse("# comment\n\torphan\na.c\nsub/*.c\n\tone\n\ttwo\n\nd/\n\tdir\n"),
        };
        let find = |path: &str, is_dir| file.find(Path::new(path), Path::new("/"), is_dir);
        assert_eq!(find("p/a.c", false).unwrap(), ["one", "two"]);
        assert_eq!(find("p/sub/x.c", false).unwrap(), ["one", "two"]);
        assert_eq!(find("p/x/a.c", false), None);
        assert_eq!(find("p/d", true).unwrap(), ["dir"]);
        assert_eq!(find("p/d", false), None);
    }
}
