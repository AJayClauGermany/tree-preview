//! Builds the tree of entries, from the filesystem or from a list of paths,
//! applying the listing and sorting options along the way.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ffi::{CString, OsStr, OsString};
use std::fs;
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::cli::{Options, SortBy};
use crate::entry::{Entry, FileType, Link, Meta};
use crate::pattern::Pattern;
use crate::sys;

pub struct Walker<'o> {
    opts: &'o Options,
    include: Vec<Pattern>,
    exclude: Vec<Pattern>,
    /// Ignore rules in effect, innermost last.
    ignores: Vec<Gitignore>,
    /// Directories already listed, to avoid following links in circles.
    visited: HashSet<(u64, u64)>,
    root_device: u64,
}

impl<'o> Walker<'o> {
    pub fn new(opts: &'o Options) -> Self {
        let compile = |patterns: &[OsString]| {
            patterns
                .iter()
                .map(|p| Pattern::new(p, opts.ignore_case))
                .collect()
        };
        Walker {
            opts,
            include: compile(&opts.include),
            exclude: compile(&opts.exclude),
            ignores: Vec::new(),
            visited: HashSet::new(),
            root_device: 0,
        }
    }

    pub fn walk(&mut self, root: &OsStr) -> Entry {
        let mut entry = Entry {
            name: root.to_owned(),
            path: root.into(),
            ..Entry::default()
        };
        let root_meta = fs::symlink_metadata(root).ok();
        if self.opts.from_file {
            match read_paths(root) {
                Ok(list) => {
                    // What is shown is the file with the list, or for standard
                    // input the current directory.
                    entry.meta = root_meta.as_ref().map(Meta::from).unwrap_or_default();
                    entry.file_type = entry.meta.file_type();
                    entry.children = parse_paths(&list);
                }
                Err(_) => {
                    entry.error = Some("error opening dir".into());
                    return entry;
                }
            }
        } else if let Some(meta) = root_meta {
            entry.meta = Meta::from(&meta);
            entry.file_type = entry.meta.file_type();
            let resolved = fs::metadata(root).ok();
            self.root_device = resolved.as_ref().map_or(0, |m| Meta::from(m).device);
            let is_file = resolved.is_some_and(|m| !m.is_dir());
            if is_file && self.opts.outline.is_some() {
                // tree has nothing to say about plain files, but we do.
                return entry;
            }
        }

        for file in &self.opts.gitfiles {
            self.ignores
                .push(load_ignore_file(&entry.path, Path::new(file)));
        }
        self.list(&mut entry, 1, false);
        self.ignores.clear();
        entry
    }

    /// Fills in the children of `dir`, which are `depth` levels deep.
    fn list(&mut self, dir: &mut Entry, depth: usize, dir_matched: bool) {
        if self.opts.level.is_some_and(|level| depth > level) {
            dir.children.clear();
            return;
        }
        let children = if self.opts.from_file {
            std::mem::take(&mut dir.children)
        } else {
            if self.opts.follow_links
                && let Ok(meta) = fs::metadata(&dir.path)
            {
                let meta = Meta::from(&meta);
                self.visited.insert((meta.device, meta.inode));
            }
            match read_dir(&dir.path) {
                Ok(children) => children,
                Err(_) => {
                    dir.error = Some("error opening dir".into());
                    return;
                }
            }
        };

        let ignores = self.ignores.len();
        if self.opts.gitignore && !self.opts.from_file {
            let file = dir.path.join(".gitignore");
            if file.is_file() {
                self.ignores.push(load_ignore_file(&dir.path, &file));
            }
        }
        let mut children: Vec<Entry> = children
            .into_iter()
            .filter(|child| self.is_listed(child, depth, dir_matched))
            .collect();

        if let Some(limit) = self.opts.file_limit
            && children.len() > limit
        {
            dir.error = Some(format!(
                "{} entries exceeds filelimit, not opening dir",
                children.len()
            ));
        } else {
            sort(&mut children, self.opts);
            for child in &mut children {
                self.descend(child, depth);
            }
            // Without files to go by, every directory would seem empty.
            if self.opts.prune && !self.opts.dirs_only {
                children.retain(|c| !c.is_dir() || !c.children.is_empty());
            }
            dir.children = children;
        }
        self.ignores.truncate(ignores);
    }

    fn descend(&mut self, child: &mut Entry, depth: usize) {
        if !self.is_walkable(child) {
            return;
        }
        let meta = child.link.as_ref().and_then(|l| l.meta);
        if let Some(target) = meta
            && self.visited.contains(&(target.device, target.inode))
        {
            child.error = Some("recursive, not followed".into());
            return;
        }
        let device = meta.unwrap_or(child.meta).device;
        if self.opts.one_filesystem && device != self.root_device {
            return;
        }
        let matched = self.opts.match_dirs
            && !self.include.is_empty()
            && matches_any(&self.include, &child.name, true);
        self.list(child, depth + 1, matched);
    }

    /// Whether to look for children in an entry.
    fn is_walkable(&self, entry: &Entry) -> bool {
        entry.file_type == FileType::Dir || self.opts.follow_links && entry.is_dir()
    }

    fn is_listed(&self, entry: &Entry, depth: usize, parent_matched: bool) -> bool {
        let o = self.opts;
        let is_dir = self.is_walkable(entry);
        // tree lists the top level of --fromfile in full.
        let show_hidden = o.all || o.from_file && depth == 1;
        if !show_hidden && entry.name.as_bytes().starts_with(b".") {
            return false;
        }
        if o.dirs_only && !entry.is_dir() {
            return false;
        }
        if matches_any(&self.exclude, &entry.name, is_dir) || self.is_ignored(entry, is_dir) {
            return false;
        }
        is_dir
            || parent_matched
            || self.include.is_empty()
            || matches_any(&self.include, &entry.name, is_dir)
    }

    fn is_ignored(&self, entry: &Entry, is_dir: bool) -> bool {
        for rules in self.ignores.iter().rev() {
            match rules.matched(&entry.path, is_dir) {
                Match::Ignore(_) => return true,
                Match::Whitelist(_) => return false,
                Match::None => {}
            }
        }
        false
    }
}

fn matches_any(patterns: &[Pattern], name: &OsStr, is_dir: bool) -> bool {
    patterns.iter().any(|p| p.matches(name, is_dir))
}

fn load_ignore_file(base: &Path, file: &Path) -> Gitignore {
    let mut builder = GitignoreBuilder::new(base);
    if let Some(err) = builder.add(file) {
        eprintln!("tree-preview: {err}");
    }
    builder.build().unwrap_or_else(|err| {
        eprintln!("tree-preview: {}: {err}", file.display());
        Gitignore::empty()
    })
}

fn read_dir(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        let path = item.path();
        // The file may have been deleted since the directory was read.
        let Ok(meta) = item.metadata() else { continue };
        let meta = Meta::from(&meta);
        let file_type = meta.file_type();
        let link = (file_type == FileType::Link).then(|| Link {
            target: fs::read_link(&path).unwrap_or_default().into_os_string(),
            meta: fs::metadata(&path).ok().as_ref().map(Meta::from),
        });
        entries.push(Entry {
            name: item.file_name(),
            path,
            file_type,
            meta,
            link,
            ..Entry::default()
        });
    }
    Ok(entries)
}

/// Reads the `--fromfile` input, where `.` stands for standard input.
fn read_paths(file: &OsStr) -> io::Result<Vec<u8>> {
    if file == "." {
        let mut list = Vec::new();
        io::stdin().read_to_end(&mut list)?;
        Ok(list)
    } else {
        fs::read(file)
    }
}

/// Turns newline-separated paths into a tree of entries.
fn parse_paths(list: &[u8]) -> Vec<Entry> {
    #[derive(Default)]
    struct Node {
        entry: Entry,
        children: Vec<Node>,
        index: HashMap<OsString, usize>,
    }

    fn finish(mut node: Node) -> Entry {
        node.entry.children = node.children.into_iter().map(finish).collect();
        node.entry
    }

    let mut root = Node::default();
    for line in list.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let mut node = &mut root;
        let mut end = 0;
        for part in line.split_inclusive(|&b| b == b'/') {
            end += part.len();
            let is_dir = part.ends_with(b"/");
            let name = OsStr::from_bytes(part.strip_suffix(b"/").unwrap_or(part));
            if name.is_empty() {
                continue;
            }
            let i = *node.index.entry(name.to_owned()).or_insert_with(|| {
                node.children.push(Node {
                    entry: Entry {
                        name: name.to_owned(),
                        path: OsStr::from_bytes(&line[..end]).into(),
                        file_type: FileType::File,
                        ..Entry::default()
                    },
                    ..Node::default()
                });
                node.children.len() - 1
            });
            node = &mut node.children[i];
            if is_dir {
                node.entry.file_type = FileType::Dir;
            }
        }
    }
    finish(root).children
}

fn sort(entries: &mut Vec<Entry>, opts: &Options) {
    if opts.sort == SortBy::None {
        return;
    }
    let mut keyed: Vec<(CString, Entry)> = std::mem::take(entries)
        .into_iter()
        // File names cannot contain NUL, but lines read by --fromfile can.
        .map(|e| (CString::new(e.name.as_bytes()).unwrap_or_default(), e))
        .collect();
    keyed.sort_by(|(a_name, a), (b_name, b)| {
        let grouping = if opts.dirs_first {
            b.is_dir().cmp(&a.is_dir())
        } else if opts.files_first {
            a.is_dir().cmp(&b.is_dir())
        } else {
            Ordering::Equal
        };
        let order = match opts.sort {
            SortBy::Name | SortBy::None => Ordering::Equal,
            SortBy::Version => compare_versions(a_name.to_bytes(), b_name.to_bytes()),
            SortBy::Size => b.meta.size.cmp(&a.meta.size),
            SortBy::Mtime => a.meta.mtime.cmp(&b.meta.mtime),
            SortBy::Ctime => a.meta.ctime.cmp(&b.meta.ctime),
        }
        .then_with(|| sys::collate(a_name, b_name));
        grouping.then(if opts.reverse { order.reverse() } else { order })
    });
    entries.extend(keyed.into_iter().map(|(_, e)| e));
}

/// Orders embedded numbers by value, with the same rules as strverscmp(3):
/// digit runs with leading zeros are treated as fractions, so
/// `000 < 00 < 01 < 010 < 09 < 0 < 1 < 9 < 10`.
fn compare_versions(a: &[u8], b: &[u8]) -> Ordering {
    let common = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let digits_before = a[..common]
        .iter()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .count();
    let run = common - digits_before;
    let starts_number = |s: &[u8]| matches!(s.get(run), Some(b'1'..=b'9'));
    let digits_from = |s: &[u8]| {
        s[common..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count()
    };
    let (a_digits, b_digits) = (digits_from(a), digits_from(b));
    let bytes = a[common..].first().cmp(&b[common..].first());

    if starts_number(a) && starts_number(b) {
        // More digits is a larger number.
        return a_digits.cmp(&b_digits).then(bytes);
    }
    let all_zeros = digits_before > 0 && a[run..common].iter().all(|&c| c == b'0');
    if all_zeros && (a_digits > 0) != (b_digits > 0) {
        // `00` sorts before `0`.
        return b_digits.cmp(&a_digits);
    }
    bytes
}

/// Replaces directory sizes by the sum of their contents, for `--du`.
pub fn sum_sizes(entry: &mut Entry, opts: &Options) -> u64 {
    let below: u64 = entry.children.iter_mut().map(|c| sum_sizes(c, opts)).sum();
    entry.meta.size += below;
    if opts.sort == SortBy::Size {
        sort(&mut entry.children, opts);
    }
    entry.meta.size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_order_follows_strverscmp() {
        let order = [
            "000", "00", "01", "010", "09", "0", "1", "9", "10", "a", "a1", "a1b", "a2", "a10",
        ];
        for (i, a) in order.iter().enumerate() {
            for (j, b) in order.iter().enumerate() {
                assert_eq!(
                    compare_versions(a.as_bytes(), b.as_bytes()),
                    i.cmp(&j),
                    "{a} vs {b}"
                );
            }
        }
    }

    #[test]
    fn paths_become_a_tree() {
        let entries = parse_paths(b"src/main.rs\nsrc/lib.rs\r\n\nempty/\n/abs/x\nsrc/lib.rs\n");
        let names = |e: &[Entry]| e.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&entries), ["src", "empty", "abs"]);
        assert_eq!(names(&entries[0].children), ["main.rs", "lib.rs"]);
        assert_eq!(entries[1].file_type, FileType::Dir);
        assert_eq!(entries[2].children[0].path, Path::new("/abs/x"));
    }
}
