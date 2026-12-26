//! Builds the tree of entries, from the filesystem or from a list of paths,
//! applying the listing and sorting options along the way.

use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::cli::{ListFormat, Options, SortBy};
use crate::entry::{Entry, FileType, Link, Meta};
use crate::info::InfoFile;
use crate::pattern::Pattern;
use crate::sys::{self, SortKey};

/// The rules of an ignore file.
struct Ignore {
    rules: Gitignore,
    /// Whether the rules are for absolute paths, since they come from above the
    /// directory that is being listed.
    is_above: bool,
}

pub struct Walker<'o> {
    opts: &'o Options,
    include: Vec<Pattern>,
    exclude: Vec<Pattern>,
    /// Ignore rules in effect, innermost last.
    ignores: Vec<Ignore>,
    /// The `.info` files in effect, innermost last.
    infos: Vec<InfoFile>,
    /// The directory being listed, as typed and as an absolute path.
    root: (PathBuf, PathBuf),
    /// Directories already listed, to avoid following links in circles.
    visited: HashSet<(u64, u64)>,
    root_device: u64,
    /// Whether to only count what the ignore files are about.
    is_counting: bool,
    is_in_ignored: bool,
    /// How many of the listed files `--gitignore` would leave out.
    pub ignored: Cell<usize>,
    pub listed: Cell<usize>,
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
            infos: Vec::new(),
            root: Default::default(),
            visited: HashSet::new(),
            root_device: 0,
            is_counting: opts.outline.is_some() && !opts.gitignore && opts.from_file.is_none(),
            is_in_ignored: false,
            ignored: Cell::new(0),
            listed: Cell::new(0),
        }
    }

    pub fn walk(&mut self, root: &OsStr) -> Entry {
        let mut entry = Entry {
            name: root.to_owned(),
            path: root.into(),
            ..Entry::default()
        };
        let root_meta = fs::symlink_metadata(root).ok();
        if let Some(format) = self.opts.from_file {
            match read_list(root) {
                Ok(list) => {
                    // What is shown is the file with the list, or for standard
                    // input the current directory.
                    if let Some(meta) = &root_meta {
                        entry.meta = sys::meta(&entry.path, meta);
                    }
                    entry.file_type = entry.meta.file_type();
                    entry.children = match format {
                        ListFormat::Paths => parse_paths(&list, self.opts.list_links),
                        ListFormat::Tabs => parse_tabs(&list, self.opts.list_links),
                    };
                }
                Err(_) => {
                    eprintln!(
                        "tree-preview: Error opening {} for reading.",
                        root.display()
                    );
                    entry.error = Some("error opening dir".into());
                    return entry;
                }
            }
        } else if let Some(meta) = root_meta {
            entry.meta = sys::meta(&entry.path, &meta);
            entry.file_type = entry.meta.file_type();
            let resolved = fs::metadata(root).ok();
            self.root_device = resolved
                .as_ref()
                .map_or(0, |m| sys::meta(&entry.path, m).device);
            let is_file = resolved.is_some_and(|m| !m.is_dir());
            if is_file && self.opts.outline.is_some() {
                // tree has nothing to say about plain files, but we do.
                return entry;
            }
        }

        let absolute = fs::canonicalize(root).unwrap_or_default();
        self.root = (entry.path.clone(), absolute);
        if (self.opts.gitignore || self.is_counting) && self.opts.from_file.is_none() {
            self.load_ignore_files_above();
        }
        for file in &self.opts.gitfiles {
            self.ignores.push(Ignore {
                rules: load_ignore_file(&entry.path, Path::new(file), true),
                is_above: false,
            });
        }
        for file in &self.opts.info_files {
            match InfoFile::load(Path::new(file), &entry.path) {
                Some(info) => self.infos.push(info),
                None => eprintln!("tree-preview: Could not load infofile"),
            }
        }
        if self.opts.info && self.opts.from_file.is_none() && !entry.path.join(".info").is_file() {
            self.infos.extend(InfoFile::above(&self.root.1));
        }
        self.list(&mut entry, 1, false);
        self.ignores.clear();
        self.infos.clear();
        entry
    }

    /// Finds the `.gitignore` files of the repository that the listed directory
    /// is somewhere inside of.
    fn load_ignore_files_above(&mut self) {
        let mut files = Vec::new();
        for dir in self.root.1.ancestors() {
            if dir != self.root.1 {
                files.push((dir, dir.join(".gitignore")));
            }
            // In worktrees and submodules it is a file.
            if dir.join(".git").exists() {
                files.push((dir, dir.join(".git/info/exclude")));
                break;
            }
        }
        // Outside of a repository, there may be none that apply.
        for (dir, file) in files.into_iter().rev() {
            if file.is_file() {
                self.ignores.push(Ignore {
                    rules: load_ignore_file(dir, &file, self.opts.gitignore),
                    is_above: true,
                });
            }
        }
    }

    /// Fills in the children of `dir`, which are `depth` levels deep.
    ///
    /// `is_matched` tells that `-P` does not apply to them, because it already
    /// matched a directory they are in.
    fn list(&mut self, dir: &mut Entry, depth: usize, is_matched: bool) {
        if self.level().is_some_and(|level| depth > level) {
            dir.children.clear();
            return;
        }
        let is_real = self.opts.from_file.is_none();
        let children = if is_real {
            if self.opts.follow_links
                && let Ok(meta) = fs::metadata(&dir.path)
            {
                let meta = sys::meta(&dir.path, &meta);
                self.visited.insert(sys::identity(&dir.path, &meta));
            }
            match read_dir(&dir.path) {
                Ok(children) => children,
                Err(_) => {
                    dir.error = Some("error opening dir".into());
                    return;
                }
            }
        } else {
            std::mem::take(&mut dir.children)
        };
        let is_matched = is_matched
            || self.opts.needs_full_tree()
                && (is_real || depth > 1)
                && self.is_included(&dir.path, true);

        let (ignores, infos) = (self.ignores.len(), self.infos.len());
        if (self.opts.gitignore || self.is_counting) && is_real {
            let file = dir.path.join(".gitignore");
            if file.is_file() {
                self.ignores.push(Ignore {
                    rules: load_ignore_file(&dir.path, &file, self.opts.gitignore),
                    is_above: false,
                });
            }
        }
        if self.opts.info && is_real {
            self.infos
                .extend(InfoFile::load(&dir.path.join(".info"), &dir.path));
        }
        let mut children: Vec<Entry> = children
            .into_iter()
            .filter(|child| self.is_listed(child, is_matched))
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
                if !self.infos.is_empty() {
                    child.info = self.info_for(child);
                }
                self.descend(child, depth, is_matched);
                if self.opts.condense {
                    condense(child);
                }
            }
            // Without files to go by, every directory would seem empty.
            if self.opts.prune && !self.opts.dirs_only {
                children.retain(|c| {
                    !c.is_dir()
                        || !c.children.is_empty()
                        || c.error.is_some()
                        || !self.include.is_empty()
                            && (self.opts.match_dirs || !is_real)
                            && self.is_included(Path::new(&c.name), true)
                });
            }
            dir.children = children;
        }
        self.ignores.truncate(ignores);
        self.infos.truncate(infos);
    }

    fn descend(&mut self, child: &mut Entry, depth: usize, is_matched: bool) {
        if !self.is_walkable(child) {
            return;
        }
        let meta = child.link.as_ref().and_then(|l| l.meta);
        // Not a problem where we would not go any deeper anyway.
        let is_deepest = self.level().is_some_and(|level| depth >= level);
        if let Some(target) = meta
            && !is_deepest
            && self.visited.contains(&sys::identity(&child.path, &target))
        {
            child.error = Some("recursive, not followed".into());
            return;
        }
        let device = meta.unwrap_or(child.meta).device;
        if self.opts.one_filesystem && device != self.root_device {
            return;
        }
        let was_in_ignored = self.is_in_ignored;
        self.is_in_ignored |= self.is_counting && self.is_ignored(child, true);
        self.list(child, depth + 1, is_matched);
        self.is_in_ignored = was_in_ignored;
    }

    /// How deep to go. A summary also describes the directories that are too
    /// deep to be listed, and so needs to know what is in them.
    fn level(&self) -> Option<usize> {
        let is_summary = self.opts.outline.as_ref().is_some_and(|o| o.summary);
        self.opts.level.filter(|_| !is_summary)
    }

    fn info_for(&self, entry: &Entry) -> Vec<String> {
        let relative = entry.path.strip_prefix(&self.root.0);
        let absolute = self.root.1.join(relative.unwrap_or(&entry.path));
        self.infos
            .iter()
            .rev()
            .find_map(|file| file.find(&entry.path, &absolute, entry.is_dir()))
            .unwrap_or_default()
    }

    fn is_included(&self, path: &Path, is_dir: bool) -> bool {
        matches_any(&self.include, path.as_os_str(), is_dir)
    }

    /// Whether to look for children in an entry.
    fn is_walkable(&self, entry: &Entry) -> bool {
        entry.file_type == FileType::Dir || self.opts.follow_links && entry.is_dir()
    }

    fn is_listed(&self, entry: &Entry, parent_matched: bool) -> bool {
        let o = self.opts;
        let is_dir = self.is_walkable(entry);
        // On Windows, names starting with a dot are nothing special.
        let is_hidden =
            entry.meta.is_hidden || !o.dos && entry.name.as_encoded_bytes().starts_with(b".");
        if is_hidden && !o.all {
            return false;
        }
        if o.dirs_only && !entry.is_dir() {
            return false;
        }
        let path = entry.path.as_os_str();
        if matches_any(&self.exclude, path, is_dir) || o.gitignore && self.is_ignored(entry, is_dir)
        {
            return false;
        }
        let is_listed = is_dir
            || parent_matched
            || self.include.is_empty()
            || self.is_included(&entry.path, is_dir);
        if self.is_counting && is_listed && !is_dir {
            let is_ignored = self.is_in_ignored || self.is_ignored(entry, is_dir);
            self.listed.update(|n| n + 1);
            self.ignored.update(|n| n + usize::from(is_ignored));
        }
        is_listed
    }

    fn is_ignored(&self, entry: &Entry, is_dir: bool) -> bool {
        for ignore in self.ignores.iter().rev() {
            let matched = if ignore.is_above {
                let Ok(relative) = entry.path.strip_prefix(&self.root.0) else {
                    continue;
                };
                ignore.rules.matched(self.root.1.join(relative), is_dir)
            } else {
                ignore.rules.matched(&entry.path, is_dir)
            };
            match matched {
                Match::Ignore(_) => return true,
                Match::Whitelist(_) => return false,
                Match::None => {}
            }
        }
        false
    }
}

/// Merges directories that only contain another directory with it.
fn condense(entry: &mut Entry) {
    while let [child] = &entry.children[..]
        && child.is_dir()
    {
        let child = entry.children.remove(0);
        entry.name.push(OsStr::new(std::path::MAIN_SEPARATOR_STR));
        entry.name.push(&child.name);
        entry.condensed += 1 + child.condensed;
        entry.path = child.path;
        entry.children = child.children;
        entry.error = child.error;
    }
}

fn matches_any(patterns: &[Pattern], path: &OsStr, is_dir: bool) -> bool {
    patterns.iter().any(|p| p.matches(path, is_dir))
}

fn load_ignore_file(base: &Path, file: &Path, reports: bool) -> Gitignore {
    let mut builder = GitignoreBuilder::new(base);
    if let Some(err) = builder.add(file)
        && reports
    {
        eprintln!("tree-preview: {err}");
    }
    builder.build().unwrap_or_else(|err| {
        if reports {
            eprintln!("tree-preview: {}: {err}", file.display());
        }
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
        let meta = sys::meta(&path, &meta);
        let file_type = meta.file_type();
        let link = (file_type == FileType::Link).then(|| Link {
            target: fs::read_link(&path).unwrap_or_default().into_os_string(),
            meta: fs::metadata(&path).ok().map(|m| sys::meta(&path, &m)),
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
fn read_list(file: &OsStr) -> io::Result<Vec<u8>> {
    if file == "." {
        let mut list = Vec::new();
        io::stdin().read_to_end(&mut list)?;
        Ok(list)
    } else {
        fs::read(file)
    }
}

/// A tree that entries can be looked up in while it is being built.
#[derive(Default)]
struct ListNode {
    entry: Entry,
    children: Vec<ListNode>,
    index: HashMap<OsString, usize>,
}

impl ListNode {
    fn child(&mut self, name: OsString, path: PathBuf) -> &mut ListNode {
        let i = *self.index.entry(name.clone()).or_insert_with(|| {
            self.children.push(ListNode {
                entry: Entry {
                    name,
                    path,
                    file_type: FileType::File,
                    ..Entry::default()
                },
                ..ListNode::default()
            });
            self.children.len() - 1
        });
        &mut self.children[i]
    }

    fn finish(mut self) -> Entry {
        self.entry.children = self.children.into_iter().map(ListNode::finish).collect();
        self.entry
    }
}

/// The lines of a list, each with the target of the link that it is, if any.
fn list_lines(list: &[u8], links: bool) -> impl Iterator<Item = (&[u8], Option<&[u8]>)> {
    const ARROW: &[u8] = b" -> ";
    list.split(|&b| b == b'\n').map(move |line| {
        let end = line.iter().rposition(|&b| b != b'\r');
        let line = &line[..end.map_or(0, |end| end + 1)];
        let arrow = line.windows(ARROW.len()).position(|part| part == ARROW);
        match arrow.filter(|_| links) {
            Some(at) => (&line[..at], Some(&line[at + ARROW.len()..])),
            None => (line, None),
        }
    })
}

fn set_link(entry: &mut Entry, target: &[u8]) {
    entry.file_type = FileType::Link;
    entry.link = Some(Link {
        target: sys::os_string(target.to_vec()),
        meta: Some(Meta::default()),
    });
}

/// Turns newline-separated paths into a tree of entries.
fn parse_paths(list: &[u8], links: bool) -> Vec<Entry> {
    let mut root = ListNode::default();
    for (line, target) in list_lines(list, links) {
        let mut node = &mut root;
        let mut end = 0;
        for part in line.split_inclusive(|&b| sys::is_separator(b)) {
            end += part.len();
            let (name, is_dir) = match part {
                [name @ .., last] if sys::is_separator(*last) => (name, true),
                name => (name, false),
            };
            if name.is_empty() || name == b"." {
                continue;
            }
            let path = sys::os_string(line[..end].to_vec()).into();
            node = node.child(sys::os_string(name.to_vec()), path);
            if is_dir {
                node.entry.file_type = FileType::Dir;
            }
        }
        if let Some(target) = target {
            set_link(&mut node.entry, target);
        }
    }
    root.finish().children
}

/// Turns names that are indented by tabs into a tree of entries.
fn parse_tabs(list: &[u8], links: bool) -> Vec<Entry> {
    let mut root = ListNode::default();
    // The names of the directories that lead to the previous line.
    let mut parents: Vec<OsString> = Vec::new();
    for (number, (line, target)) in list_lines(list, links).enumerate() {
        let depth = line.iter().take_while(|&&b| b == b'\t').count();
        let name = sys::os_string(line[depth..].to_vec());
        if line.is_empty() {
            continue;
        }
        if depth > parents.len() {
            eprintln!(
                "tree-preview: Orphaned file [{}] on line {}, check tab depth in file.",
                name.display(),
                number + 1
            );
            continue;
        }
        parents.truncate(depth);
        let mut node = &mut root;
        let mut path = PathBuf::new();
        for parent in &parents {
            path.push(parent);
            node = node.child(parent.clone(), path.clone());
        }
        if depth > 0 {
            node.entry.file_type = FileType::Dir;
        }
        node = node.child(name.clone(), path.join(&name));
        if let Some(target) = target {
            set_link(&mut node.entry, target);
        }
        parents.push(name);
    }
    root.finish().children
}

pub fn sort(entries: &mut Vec<Entry>, opts: &Options) {
    if opts.sort == SortBy::None {
        return;
    }
    let mut keyed: Vec<(SortKey, Entry)> = std::mem::take(entries)
        .into_iter()
        .map(|e| (SortKey::new(&e.name), e))
        .collect();
    keyed.sort_by(|(a_key, a), (b_key, b)| {
        let grouping = if opts.dirs_first {
            b.is_dir().cmp(&a.is_dir())
        } else if opts.files_first || opts.dos {
            a.is_dir().cmp(&b.is_dir())
        } else {
            Ordering::Equal
        };
        let order = match opts.sort {
            SortBy::Name | SortBy::None => Ordering::Equal,
            SortBy::Version => {
                compare_versions(a.name.as_encoded_bytes(), b.name.as_encoded_bytes())
            }
            SortBy::Size => b.meta.size.cmp(&a.meta.size),
            SortBy::Mtime => a.meta.mtime.cmp(&b.meta.mtime),
            SortBy::Ctime => a.meta.ctime.cmp(&b.meta.ctime),
        }
        .then_with(|| a_key.collate(b_key));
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
        let entries = parse_paths(
            b"src/main.rs\n./src/lib.rs\r\n\nempty/\n/abs/x\nsrc/lib.rs\nl -> t\n",
            true,
        );
        let names = |e: &[Entry]| e.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&entries), ["src", "empty", "abs", "l"]);
        assert_eq!(names(&entries[0].children), ["main.rs", "lib.rs"]);
        assert_eq!(entries[1].file_type, FileType::Dir);
        assert_eq!(entries[2].children[0].path, Path::new("/abs/x"));
        assert_eq!(entries[3].link.as_ref().unwrap().target, "t");
    }

    #[test]
    fn tabs_become_a_tree() {
        let entries = parse_tabs(b"src\n\tsub\n\t\tx.rs\n\ty.rs\n\t\t\torphan\nz\n", false);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].file_type, FileType::Dir);
        assert_eq!(entries[0].children[1].name, "y.rs");
        let x = &entries[0].children[0].children[0];
        assert_eq!(x.path, Path::new("src").join("sub").join("x.rs"));
    }
}
