//! The default, human-readable format.

use std::io::{self, Write};

use super::{Renderer, join, trim_slashes};
use crate::cli::Lines;
use crate::entry::{Entry, FileType, Omitted, Totals};
use crate::outline::{Kind, OutlineOptions, Symbol};
use crate::sys;

/// How many names `--summary` lists per file.
const MAX_NAMES: usize = 8;

/// The pieces that branches are drawn with.
#[derive(Default)]
pub(super) struct Glyphs {
    /// Continues past an entry that has more siblings.
    pub vertical: Vec<u8>,
    /// Continues past the last entry.
    pub blank: Vec<u8>,
    pub middle: Vec<u8>,
    pub last: Vec<u8>,
    /// In front of a single line of `--info`.
    note: &'static str,
    /// In front of the first, second, further and last of several lines.
    notes: [&'static str; 4],
}

/// A set of lines, by the character that each part of them starts with.
struct Style {
    vertical: &'static [u8],
    middle: &'static [u8],
    last: &'static [u8],
    dash: &'static [u8],
    /// What pads the vertical line, up to where the dashes end.
    space: &'static [u8],
    /// What to put around each piece.
    escape: (&'static [u8], &'static [u8]),
}

const PLAIN: (&[u8], &[u8]) = (b"", b"");
const UNICODE: Style = Style {
    vertical: "│".as_bytes(),
    middle: "├".as_bytes(),
    last: "└".as_bytes(),
    dash: "─".as_bytes(),
    // No-break spaces, as in tree.
    space: "\u{a0}".as_bytes(),
    escape: PLAIN,
};
const ASCII: Style = Style {
    vertical: b"|",
    middle: b"|",
    last: b"`",
    dash: b"-",
    space: b" ",
    escape: PLAIN,
};
/// Letters that are lines in the alternate character set.
const ANSI: Style = Style {
    vertical: b"x",
    middle: b"t",
    last: b"m",
    dash: b"q",
    space: b" ",
    escape: (b"\x1b(0", b"\x1b(B"),
};
const CP437: Style = Style {
    vertical: b"\xb3",
    middle: b"\xc3",
    last: b"\xc0",
    dash: b"\xc4",
    space: b" ",
    escape: PLAIN,
};
/// What the `tree` of Windows uses with `/A`.
const DOS_ASCII: Style = Style {
    middle: b"+",
    last: b"\\",
    ..ASCII
};

/// The charsets that share the line characters of code page 437.
const CP437_CHARSETS: &[&str] = &["437", "850", "852", "855", "863", "865", "866", "869"];

impl Renderer<'_> {
    fn style(&self) -> Style {
        let charset = self.charset().map(|c| c.to_string_lossy().to_lowercase());
        let is_cp437 = |charset: &str| {
            let number = charset.trim_start_matches("ibm").trim_start_matches("cp");
            CP437_CHARSETS.contains(&number) || charset == "ibm00858"
        };
        match (self.opts.lines, charset.as_deref()) {
            (Lines::Ansi, _) | (_, Some("ansi")) => ANSI,
            (Lines::Cp437, _) if self.can_print_bytes() => CP437,
            (Lines::Cp437, _) => UNICODE,
            (_, Some(charset)) if is_cp437(charset) && self.can_print_bytes() => CP437,
            (_, Some("utf-8" | "utf8")) => UNICODE,
            (_, None) if self.utf8_names => UNICODE,
            _ if self.opts.dos => DOS_ASCII,
            _ => ASCII,
        }
    }

    /// The console of Windows only takes Unicode, and does its own conversion.
    fn can_print_bytes(&self) -> bool {
        !cfg!(windows) || self.opts.output.is_some() || !sys::stdout_is_terminal()
    }

    /// `space` is what blank pieces consist of.
    pub(super) fn glyphs(&self, space: &str) -> Glyphs {
        if self.opts.lines == Lines::None {
            return Glyphs::default();
        }
        let style = self.style();
        let width = 2 - self.opts.compress;
        // Without dashes, it would look the same as a vertical line.
        let middle: &[u8] = if width == 0 && style.middle == b"|" {
            b"+"
        } else {
            style.middle
        };
        // The last column is empty, except that Windows extends the dashes.
        let has_gap = !self.opts.tight && !self.opts.dos;
        let extra = usize::from(self.opts.dos);
        let piece = |first: &[u8], fill: &[u8], gap: bool| {
            let mut piece = style.escape.0.to_vec();
            piece.extend_from_slice(first);
            piece.extend(fill.repeat(width + if gap { 0 } else { extra }));
            piece.extend_from_slice(style.escape.1);
            if gap && !self.opts.tight || has_gap {
                piece.extend_from_slice(space.as_bytes());
            }
            piece
        };
        let columns = width + 1 + usize::from(!self.opts.tight);
        let is_unicode = style.vertical == UNICODE.vertical;
        Glyphs {
            vertical: piece(style.vertical, style.space, true),
            blank: space.repeat(columns).into_bytes(),
            middle: piece(middle, style.dash, false),
            last: piece(style.last, style.dash, false),
            note: if is_unicode { " {" } else { " [" },
            notes: if is_unicode {
                [" ⎧", " ⎨", " ⎪", " ⎩"]
            } else {
                [" ["; 4]
            },
        }
    }

    pub(super) fn text(
        &mut self,
        out: &mut impl Write,
        roots: &[Entry],
        totals: &Totals,
        unlisted: &Omitted,
    ) -> io::Result<()> {
        if self.outline().is_some_and(|o| o.flat) {
            for root in roots {
                self.flat(out, root, self.outline().is_some_and(|o| o.hide_lines))?;
            }
            return Ok(());
        }
        let glyphs = self.glyphs(" ");
        for root in roots {
            let path = if self.opts.full_path {
                trim_slashes(root.name.as_encoded_bytes())
            } else {
                root.name.as_encoded_bytes()
            };
            self.root_path = root.path.clone();
            self.link_root = self.absolute_root(root);
            self.entry(out, root, path, b"", b"", &glyphs, true)?;
            self.children(out, root, path, &glyphs, &mut Vec::new())?;
        }
        if !unlisted.is_empty() {
            writeln!(out, "{}", and_more(unlisted))?;
        }
        if !self.opts.no_report && !self.opts.dos {
            writeln!(out)?;
            self.report(out, totals)?;
            if let Some(searched) = totals.searched_in_vain {
                write!(out, ": no matches in {searched} searched files")?;
            }
            writeln!(out)?;
        }
        Ok(())
    }

    fn outline(&self) -> Option<&OutlineOptions> {
        self.opts.outline.as_ref()
    }

    /// The totals, such as `1 directory, 2 files`.
    pub(super) fn report(&self, out: &mut impl Write, totals: &Totals) -> io::Result<()> {
        let o = self.opts;
        if o.du {
            if o.human {
                write!(
                    out,
                    "{} used in ",
                    super::meta::human_size(totals.size, o.si)
                )?;
            } else {
                write!(out, "{:12} bytes used in ", totals.size)?;
            }
        }
        let plural =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        write!(out, "{}", plural(totals.dirs, "directory", "directories"))?;
        if !o.dirs_only {
            write!(out, ", {}", plural(totals.files, "file", "files"))?;
        }
        if self.counts_symbols() {
            write!(out, ", {}", plural(totals.symbols, "symbol", "symbols"))?;
            if totals.files_without_symbols {
                write!(out, " in the files shown")?;
            }
        }
        Ok(())
    }

    fn children(
        &mut self,
        out: &mut impl Write,
        entry: &Entry,
        path: &[u8],
        glyphs: &Glyphs,
        prefix: &mut Vec<u8>,
    ) -> io::Result<()> {
        // Without anything next to it, it is part of the line of the entry.
        let is_shortened = !entry.omitted.is_empty() && !entry.is_closed();
        documentation(out, entry.doc.as_deref(), prefix)?;
        self.symbols(
            out,
            &entry.symbols,
            glyphs,
            prefix,
            entry.children.is_empty() && !is_shortened,
        )?;
        // Windows lists files first, and draws lines to directories only.
        let files = if self.opts.dos {
            entry.children.iter().take_while(|c| !c.is_dir()).count()
        } else {
            0
        };
        for (i, child) in entry.children.iter().enumerate() {
            let is_last = i + 1 == entry.children.len() && !is_shortened;
            let next = if is_last || i < files && files == entry.children.len() {
                &glyphs.blank
            } else {
                &glyphs.vertical
            };
            let branch = if i < files {
                next
            } else if is_last {
                &glyphs.last
            } else {
                &glyphs.middle
            };
            let child_path = join(path, child.name.as_encoded_bytes());
            let shown = if self.opts.full_path {
                &child_path
            } else {
                child.name.as_encoded_bytes()
            };
            self.entry(out, child, shown, prefix, branch, glyphs, is_last)?;

            let length = prefix.len();
            prefix.extend_from_slice(next);
            self.children(out, child, &child_path, glyphs, prefix)?;
            if i + 1 == files {
                out.write_all(prefix)?;
                writeln!(out)?;
            }
            prefix.truncate(length);
        }
        if is_shortened {
            out.write_all(prefix)?;
            out.write_all(&glyphs.last)?;
            writeln!(out, "{}", and_more(&entry.omitted))?;
        }
        Ok(())
    }

    #[expect(clippy::too_many_arguments)]
    fn entry(
        &mut self,
        out: &mut impl Write,
        entry: &Entry,
        shown: &[u8],
        prefix: &[u8],
        branch: &[u8],
        glyphs: &Glyphs,
        is_last: bool,
    ) -> io::Result<()> {
        let mut line = Vec::new();
        let meta = self.meta_block(entry);
        if self.opts.meta_first {
            line.extend_from_slice(&meta);
        }
        line.extend_from_slice(prefix);
        line.extend_from_slice(branch);
        if !self.opts.meta_first {
            line.extend_from_slice(&meta);
        }

        let is_known = entry.file_type != FileType::Unknown;
        let url = (self.opts.hyperlink.enabled && is_known).then(|| self.url(entry));
        let start_link = |line: &mut Vec<u8>| {
            if let Some(url) = &url {
                line.extend_from_slice(format!("\x1b]8;;{url}\x1b\\").as_bytes());
            }
        };
        let end_link = |line: &mut Vec<u8>| {
            if url.is_some() {
                line.extend_from_slice(b"\x1b]8;;\x1b\\");
            }
        };
        start_link(&mut line);
        self.name(&mut line, shown, self.colors.entry(entry));
        end_link(&mut line);
        if let Some(link) = &entry.link {
            line.extend_from_slice(b" -> ");
            start_link(&mut line);
            let color = self.colors.target(entry);
            self.name(&mut line, link.target.as_encoded_bytes(), color);
            end_link(&mut line);
        }
        if self.opts.classify {
            let (file_type, mode) = match &entry.link {
                Some(link) => match &link.meta {
                    Some(meta) => (meta.file_type(), meta.mode),
                    None => (FileType::File, 0),
                },
                None => (entry.file_type, entry.meta.mode),
            };
            line.extend_from_slice(match file_type {
                FileType::Dir => b"/",
                FileType::Link => b"@",
                FileType::Fifo => b"|",
                FileType::Socket => b"=",
                FileType::File if mode & 0o111 != 0 => b"*",
                _ => b"",
            });
        }
        if let Some(error) = &entry.error {
            line.extend_from_slice(b"  [");
            line.extend_from_slice(error.as_bytes());
            line.push(b']');
        }
        self.describe(&mut line, entry);
        line.push(b'\n');

        for (i, note) in entry.info.iter().enumerate() {
            if self.opts.meta_first {
                line.resize(line.len() + meta.len(), b' ');
            }
            line.extend_from_slice(prefix);
            if !branch.is_empty() {
                line.extend_from_slice(if is_last {
                    &glyphs.blank
                } else {
                    &glyphs.vertical
                });
            }
            let bracket = match (i, entry.info.len()) {
                (_, 1) => glyphs.note,
                (0, _) => glyphs.notes[0],
                (i, len) if i + 1 == len => glyphs.notes[3],
                (1, _) => glyphs.notes[1],
                _ => glyphs.notes[2],
            };
            line.extend_from_slice(format!("{bracket} {note}\n").as_bytes());
        }
        out.write_all(&line)
    }

    /// Appends what `--summary` and `--doc` have to say about a file.
    fn describe(&self, line: &mut Vec<u8>, entry: &Entry) {
        let mut text = String::new();
        if let Some(summary) = &entry.summary {
            let lines = summary.lines;
            text = format!("  ({lines} line{})", if lines == 1 { "" } else { "s" });
            let shown = summary.names.len().min(MAX_NAMES);
            if shown > 0 {
                text += "  ";
                text += &summary.names[..shown].join(", ");
            }
            if summary.names.len() > shown {
                text += &format!(", +{} more", summary.names.len() - shown);
            }
        }
        if entry.is_closed() && !entry.omitted.is_empty() {
            text += &format!("  [+{}]", entry.omitted);
        }
        if let Some(doc) = entry.doc.as_ref().filter(|doc| !doc.contains('\n')) {
            text += "  # ";
            text += doc;
        }
        escape(line, text.as_bytes(), true, false, false);
    }

    /// The absolute path of the root that is being printed, for `--hyperlink`.
    fn absolute_root(&self, root: &Entry) -> std::path::PathBuf {
        if !self.opts.hyperlink.enabled {
            return Default::default();
        }
        std::fs::canonicalize(&root.path).unwrap_or_default()
    }

    fn url(&self, entry: &Entry) -> String {
        let links = &self.opts.hyperlink;
        let scheme = links.scheme.as_deref().unwrap_or("file://");
        let authority = match &links.authority {
            Some(authority) => authority.clone(),
            None if cfg!(windows) => String::new(),
            None => sys::host_name(),
        };
        let mut path = self.link_root.as_os_str().as_encoded_bytes().to_vec();
        let relative = entry.path.strip_prefix(&self.root_path);
        let relative = relative.unwrap_or(&entry.path).as_os_str();
        if !relative.is_empty() || !path.ends_with(b"/") {
            path = join(&path, relative.as_encoded_bytes());
        }
        if cfg!(windows) {
            // From `\\?\C:\x` to `/C:/x`.
            let text = String::from_utf8_lossy(&path).replace('\\', "/");
            path = format!("/{}", text.trim_start_matches("//?/")).into();
        }
        let colon = if cfg!(windows) { "" } else { ":" };
        let authority = super::html::url_encode(authority.as_bytes());
        format!(
            "{scheme}{authority}{colon}{}",
            super::html::url_encode(&path)
        )
    }

    fn name(&self, line: &mut Vec<u8>, name: &[u8], color: Option<&str>) {
        let color = color.filter(|_| self.colors.enabled());
        if let Some(color) = color {
            line.extend_from_slice(format!("\x1b[{color}m").as_bytes());
        }
        if self.opts.quote {
            line.push(b'"');
        }
        if self.opts.raw_names {
            line.extend_from_slice(name);
        } else {
            escape(
                line,
                name,
                self.utf8_names,
                self.opts.quote,
                self.opts.question_marks,
            );
        }
        if self.opts.quote {
            line.push(b'"');
        }
        if color.is_some() {
            line.extend_from_slice(b"\x1b[0m");
        }
    }

    /// Prints one line per symbol, in the format of compilers and `grep -n`.
    /// With `--summary`, it is one per file.
    fn flat(&mut self, out: &mut impl Write, entry: &Entry, hide_lines: bool) -> io::Result<()> {
        let mut path = Vec::new();
        let shown = entry.path.as_os_str().as_encoded_bytes();
        let shown = match shown {
            [b'.', separator, rest @ ..] if sys::is_separator(*separator) => rest,
            _ => shown,
        };
        escape(&mut path, shown, true, false, false);
        if self.outline().is_some_and(|o| o.summary) {
            let mut line = path.clone();
            line.push(b':');
            let meta = self.meta_block(entry);
            if !meta.is_empty() {
                line.push(b' ');
                line.extend_from_slice(meta.trim_ascii_end());
            }
            self.describe(&mut line, entry);
            line.push(b'\n');
            out.write_all(&line)?;
            documentation(out, entry.doc.as_deref(), INDENT)?;
        }
        flat_symbols(out, &path, &entry.symbols, "", hide_lines)?;
        for child in &entry.children {
            self.flat(out, child, hide_lines)?;
        }
        Ok(())
    }

    /// `is_end` tells that nothing else follows on the same level.
    fn symbols(
        &self,
        out: &mut impl Write,
        symbols: &[Symbol],
        glyphs: &Glyphs,
        prefix: &mut Vec<u8>,
        is_end: bool,
    ) -> io::Result<()> {
        let hide_lines = self.outline().is_some_and(|o| o.hide_lines);
        let (dim, reset) = if self.colors.enabled() {
            ("\x1b[2m", "\x1b[0m")
        } else {
            ("", "")
        };
        for (i, symbol) in symbols.iter().enumerate() {
            let is_last = is_end && i + 1 == symbols.len();
            // What does not fit is mentioned last, or here if nothing does.
            let is_shortened = symbol.omitted > 0 && !symbol.children.is_empty();
            let mut line = prefix.clone();
            line.extend_from_slice(if is_last {
                &glyphs.last
            } else {
                &glyphs.middle
            });
            // Source text may contain escape sequences; do not let them through.
            escape(&mut line, symbol.title().as_bytes(), true, false, false);
            out.write_all(&line)?;
            if !hide_lines {
                write!(out, "  {dim}[{}]{reset}", line_range(symbol))?;
            }
            if let Some(doc) = symbol.doc.as_ref().filter(|doc| !doc.contains('\n')) {
                let mut text = Vec::new();
                escape(&mut text, doc.as_bytes(), true, false, false);
                write!(out, "  {dim}# ")?;
                out.write_all(&text)?;
                write!(out, "{reset}")?;
            }
            if symbol.omitted > 0 && !is_shortened {
                write!(out, "  [+{}]", omitted_symbols(symbol))?;
            }
            writeln!(out)?;

            let length = prefix.len();
            prefix.extend_from_slice(if is_last {
                &glyphs.blank
            } else {
                &glyphs.vertical
            });
            documentation(out, symbol.doc.as_deref(), prefix)?;
            body(out, symbol, prefix, hide_lines)?;
            self.symbols(out, &symbol.children, glyphs, prefix, !is_shortened)?;
            if is_shortened {
                out.write_all(prefix)?;
                out.write_all(&glyphs.last)?;
                writeln!(out, "{}", and_more(&omitted_symbols(symbol)))?;
            }
            prefix.truncate(length);
        }
        Ok(())
    }
}

fn omitted_symbols(symbol: &Symbol) -> Omitted {
    Omitted {
        symbols: symbol.omitted,
        ..Omitted::default()
    }
}

/// Stands in for the rest of the entries on a level.
fn and_more(omitted: &Omitted) -> String {
    format!("... and {omitted} more")
}

/// `12`, or `12-34`.
fn line_range(symbol: &Symbol) -> String {
    let (start, end) = symbol.lines;
    if start == end {
        start.to_string()
    } else {
        format!("{start}-{end}")
    }
}

/// What documentation starts with if there is no tree that it is a part of.
const INDENT: &[u8] = b"    ";

/// Prints documentation of several lines, for `--docs`. A single line is next to
/// what it is about instead.
fn documentation(out: &mut impl Write, doc: Option<&str>, prefix: &[u8]) -> io::Result<()> {
    let Some(doc) = doc.filter(|doc| doc.contains('\n')) else {
        return Ok(());
    };
    for text in doc.lines() {
        let mut line = prefix.to_vec();
        escape_all_but_tabs(&mut line, text);
        out.write_all(line.trim_ascii_end())?;
        writeln!(out)?;
    }
    Ok(())
}

fn escape_all_but_tabs(line: &mut Vec<u8>, text: &str) {
    for part in text.split_inclusive('\t') {
        let (text, tab) = match part.strip_suffix('\t') {
            Some(text) => (text, "\t"),
            None => (part, ""),
        };
        escape(line, text.as_bytes(), true, false, false);
        line.extend_from_slice(tab.as_bytes());
    }
}

/// Prints source code as it is, so that it can be copied from the output.
fn body(out: &mut impl Write, symbol: &Symbol, prefix: &[u8], hide_lines: bool) -> io::Result<()> {
    let Some(source) = &symbol.body else {
        return Ok(());
    };
    let width = symbol.lines.1.to_string().len();
    for (number, text) in (symbol.lines.0..).zip(source) {
        let mut line = prefix.to_vec();
        if !hide_lines {
            line.extend_from_slice(format!("{number:width$}| ").as_bytes());
        }
        escape_all_but_tabs(&mut line, text);
        line.push(b'\n');
        out.write_all(&line)?;
    }
    let (start, end) = symbol.lines;
    let shown = start + source.len();
    if shown <= end {
        out.write_all(prefix)?;
        writeln!(out, "... and lines {shown}-{end}")?;
    }
    Ok(())
}

fn flat_symbols(
    out: &mut impl Write,
    path: &[u8],
    symbols: &[Symbol],
    parent: &str,
    hide_lines: bool,
) -> io::Result<()> {
    for symbol in symbols {
        if !symbol.context {
            let mut line = path.to_vec();
            if !hide_lines {
                line.extend_from_slice(format!(":{}", line_range(symbol)).as_bytes());
            }
            line.extend_from_slice(b": ");
            escape(&mut line, symbol.title().as_bytes(), true, false, false);
            if !parent.is_empty() {
                let text = format!("  [in {parent}]");
                escape(&mut line, text.as_bytes(), true, false, false);
            }
            if let Some(doc) = symbol.doc.as_ref().filter(|doc| !doc.contains('\n')) {
                escape(
                    &mut line,
                    format!("  # {doc}").as_bytes(),
                    true,
                    false,
                    false,
                );
            }
            line.push(b'\n');
            out.write_all(&line)?;
            documentation(out, symbol.doc.as_deref(), INDENT)?;
            body(out, symbol, b"", hide_lines)?;
        }
        if symbol.kind != Kind::Match {
            let name = if parent.is_empty() {
                symbol.full_name()
            } else {
                format!("{parent}.{}", symbol.full_name())
            };
            flat_symbols(out, path, &symbol.children, &name, hide_lines)?;
        }
    }
    Ok(())
}

/// Appends `name` with unprintable characters replaced. In a UTF-8 locale tree
/// only escapes control characters and invalid bytes; in others it escapes the
/// way `ls -b` does, and question marks only stand in for non-ASCII bytes.
fn escape(line: &mut Vec<u8>, name: &[u8], utf8: bool, quoted: bool, question_marks: bool) {
    let octal = |line: &mut Vec<u8>, bytes: &[u8]| {
        for b in bytes {
            line.extend_from_slice(format!("\\{b:03o}").as_bytes());
        }
    };
    if utf8 {
        for chunk in name.utf8_chunks() {
            for c in chunk.valid().chars() {
                let mut buf = [0; 4];
                let bytes = c.encode_utf8(&mut buf).as_bytes();
                if !c.is_control() {
                    line.extend_from_slice(bytes);
                } else if question_marks {
                    line.push(b'?');
                } else {
                    octal(line, bytes);
                }
            }
            for b in chunk.invalid() {
                if question_marks {
                    line.push(b'?');
                } else {
                    octal(line, &[*b]);
                }
            }
        }
        return;
    }
    for &b in name {
        match b {
            b' ' if !quoted => line.extend_from_slice(b"\\ "),
            b'\\' => line.extend_from_slice(b"\\\\"),
            b'"' if quoted => line.extend_from_slice(b"\\\""),
            b' '..=b'~' => line.push(b),
            0x80.. if question_marks => line.push(b'?'),
            0x07 => line.extend_from_slice(b"\\a"),
            0x08 => line.extend_from_slice(b"\\b"),
            b'\t' => line.extend_from_slice(b"\\t"),
            b'\n' => line.extend_from_slice(b"\\n"),
            0x0b => line.extend_from_slice(b"\\v"),
            0x0c => line.extend_from_slice(b"\\f"),
            b'\r' => line.extend_from_slice(b"\\r"),
            _ => octal(line, &[b]),
        }
    }
}
