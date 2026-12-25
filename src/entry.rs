//! The in-memory tree that the walker builds and the renderers print.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::outline::{Summary, Symbol};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileType {
    Dir,
    File,
    Link,
    Fifo,
    Socket,
    Char,
    Block,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Meta {
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub size: u64,
    pub inode: u64,
    pub device: u64,
    pub mtime: i64,
    pub ctime: i64,
    /// Whether it is marked as hidden, other than by its name.
    pub is_hidden: bool,
}

impl Meta {
    pub fn file_type(&self) -> FileType {
        match self.mode & 0o170000 {
            0o040000 => FileType::Dir,
            0o100000 => FileType::File,
            0o120000 => FileType::Link,
            0o010000 => FileType::Fifo,
            0o140000 => FileType::Socket,
            0o020000 => FileType::Char,
            0o060000 => FileType::Block,
            _ => FileType::Unknown,
        }
    }
}

#[derive(Debug)]
pub struct Link {
    pub target: OsString,
    /// What the link resolves to; `None` when it is broken.
    pub meta: Option<Meta>,
}

#[derive(Debug, Default)]
pub struct Entry {
    /// The name as displayed: a file name, or for roots the argument as typed.
    pub name: OsString,
    /// Where the file can be opened.
    pub path: PathBuf,
    pub file_type: FileType,
    pub meta: Meta,
    pub link: Option<Link>,
    pub children: Vec<Entry>,
    /// Why the children could not be listed.
    pub error: Option<String>,
    /// Notes from `.info` files, line by line.
    pub info: Vec<String>,
    /// How many directories `--condense` has merged into this one.
    pub condensed: usize,

    pub symbols: Vec<Symbol>,
    /// Whether this is a file that was looked into, even if nothing was found.
    pub is_outlined: bool,
    /// The first sentence of the documentation of the file, with `--doc`.
    pub doc: Option<String>,
    pub summary: Option<Summary>,
}

impl Entry {
    /// Whether this is a directory or a link to one.
    pub fn is_dir(&self) -> bool {
        self.file_type == FileType::Dir
            || self
                .link
                .as_ref()
                .and_then(|link| link.meta)
                .is_some_and(|meta| meta.file_type() == FileType::Dir)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub dirs: usize,
    pub files: usize,
    pub symbols: usize,
    pub size: u64,
}

impl Totals {
    pub fn of(roots: &[Entry]) -> Self {
        let mut totals = Totals::default();
        for root in roots {
            totals.size += root.meta.size;
            totals.add_children(root);
            match root.file_type {
                FileType::Unknown => {}
                // Like tree, only count a root once there is something in it,
                // be it too much to list.
                _ if !root.children.is_empty() || root.is_dir() && root.error.is_some() => {
                    totals.dirs += 1;
                }
                _ if root.is_dir() => {}
                _ => totals.files += 1,
            }
        }
        totals
    }

    fn add_children(&mut self, entry: &Entry) {
        self.symbols += entry.symbols.iter().map(Symbol::count).sum::<usize>();
        for child in &entry.children {
            if child.is_dir() {
                self.dirs += 1 + child.condensed;
            } else {
                self.files += 1;
            }
            self.add_children(child);
        }
    }
}
