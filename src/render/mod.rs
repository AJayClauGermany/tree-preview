//! Output formats.

mod html;
mod json;
mod meta;
mod text;
mod xml;

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::cli::{Format, Lines, Options};
use crate::color::Colors;
use crate::entry::{Entry, FileType, Omitted, Totals};
use crate::sys;
use meta::Names;

pub struct Renderer<'o> {
    opts: &'o Options,
    colors: Colors,
    names: Names,
    /// Whether names may contain non-ASCII characters, going by the locale.
    utf8_names: bool,
    now: i64,
    /// The path of the root that is being printed, as typed and in full.
    root_path: PathBuf,
    link_root: PathBuf,
}

impl<'o> Renderer<'o> {
    pub fn new(opts: &'o Options, colors: Colors) -> Self {
        let codeset = sys::codeset().to_ascii_lowercase();
        Renderer {
            opts,
            colors,
            names: Names::default(),
            utf8_names: matches!(codeset.as_str(), "utf-8" | "utf8"),
            now: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64),
            root_path: PathBuf::new(),
            link_root: PathBuf::new(),
        }
    }

    /// `unlisted` is what `--limit` has left out at the top level, while the
    /// totals are those of everything.
    pub fn render(
        &mut self,
        out: &mut impl Write,
        roots: &[Entry],
        totals: &Totals,
        unlisted: &Omitted,
    ) -> io::Result<()> {
        match self.opts.format {
            Format::Text => self.text(out, roots, totals, unlisted),
            Format::Json => self.json(out, roots, totals),
            Format::Xml => self.xml(out, roots, totals),
            Format::Html => self.html(out, roots, totals),
        }
    }
}

impl Renderer<'_> {
    /// The charset that was asked for, if not left to the locale.
    fn charset(&self) -> Option<OsString> {
        let charset = self.opts.charset.clone();
        charset.or_else(|| std::env::var_os("TREE_CHARSET"))
    }
}

impl Renderer<'_> {
    /// Indents a line of JSON or XML, with levels counted from 0.
    fn indent(&self, out: &mut impl Write, level: usize) -> io::Result<()> {
        if self.opts.lines == Lines::None {
            return Ok(());
        }
        let width = 4 - self.opts.compress - usize::from(self.opts.tight);
        write!(out, "{:width$}", "", width = (level + 1) * width)
    }

    fn counts_symbols(&self) -> bool {
        self.opts.outline.as_ref().is_some_and(|o| !o.summary)
    }

    /// What JSON and XML end lines with, which is nothing when made compact.
    fn newline(&self) -> &'static str {
        if self.opts.lines == Lines::None {
            ""
        } else {
            "\n"
        }
    }
}

/// How the JSON and XML formats name file types.
fn type_name(file_type: FileType) -> &'static str {
    match file_type {
        FileType::Dir => "directory",
        FileType::File => "file",
        FileType::Link => "link",
        FileType::Fifo => "fifo",
        FileType::Socket => "socket",
        FileType::Char => "char",
        FileType::Block => "block",
        FileType::Unknown => "unknown",
    }
}

/// The path shown for a child with `-f`.
fn join(parent: &[u8], name: &[u8]) -> Vec<u8> {
    let mut path = parent.to_vec();
    if !path.last().is_some_and(|&b| sys::is_separator(b)) {
        // Go on in the style that the user has started with.
        let slash = parent.contains(&b'/');
        path.push(if slash { b'/' } else { sys::SEPARATOR });
    }
    path.extend_from_slice(name);
    path
}

/// A root's name as shown with `-f`, without trailing slashes.
fn trim_slashes(name: &[u8]) -> &[u8] {
    let mut name = name;
    while let [rest @ .., last] = name
        && sys::is_separator(*last)
        && !rest.is_empty()
    {
        name = rest;
    }
    name
}
