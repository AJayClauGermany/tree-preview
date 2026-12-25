//! The default, human-readable format.

use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;

use super::{Renderer, join, trim_slashes};
use crate::cli::Lines;
use crate::entry::{Entry, FileType, Totals};
use crate::outline::Symbol;

/// The pieces that branches are drawn with.
struct Glyphs {
    /// Continues past an entry that has more siblings.
    vertical: &'static [u8],
    /// Continues past the last entry.
    blank: &'static [u8],
    middle: &'static [u8],
    last: &'static [u8],
}

const UNICODE: Glyphs = Glyphs {
    // The first two spaces are no-break spaces, as in tree.
    vertical: "│\u{a0}\u{a0} ".as_bytes(),
    blank: b"    ",
    middle: "├── ".as_bytes(),
    last: "└── ".as_bytes(),
};
const ASCII: Glyphs = Glyphs {
    vertical: b"|   ",
    blank: b"    ",
    middle: b"|-- ",
    last: b"`-- ",
};
/// Letters that are lines in the alternate character set.
const ANSI: Glyphs = Glyphs {
    vertical: b"x   ",
    blank: b"    ",
    middle: b"tqq ",
    last: b"mqq ",
};
const CP437: Glyphs = Glyphs {
    vertical: b"\xb3   ",
    blank: b"    ",
    middle: b"\xc3\xc4\xc4 ",
    last: b"\xc0\xc4\xc4 ",
};
const NONE: Glyphs = Glyphs {
    vertical: b"",
    blank: b"",
    middle: b"",
    last: b"",
};

impl Renderer<'_> {
    fn glyphs(&self) -> &'static Glyphs {
        match self.opts.lines {
            Lines::None => &NONE,
            Lines::Ansi => &ANSI,
            Lines::Cp437 => &CP437,
            Lines::Auto => {
                let utf8 = match self.charset() {
                    Some(c) => c.eq_ignore_ascii_case("utf-8") || c.eq_ignore_ascii_case("utf8"),
                    None => self.utf8_names,
                };
                if utf8 { &UNICODE } else { &ASCII }
            }
        }
    }

    pub(super) fn text(
        &mut self,
        out: &mut impl Write,
        roots: &[Entry],
        totals: &Totals,
    ) -> io::Result<()> {
        let glyphs = self.glyphs();
        for root in roots {
            let path = if self.opts.full_path {
                trim_slashes(root.name.as_bytes())
            } else {
                root.name.as_bytes()
            };
            self.entry(out, root, path, b"", b"")?;
            self.children(out, root, path, glyphs, &mut Vec::new())?;
        }
        if !self.opts.no_report {
            self.report(out, totals)?;
        }
        Ok(())
    }

    fn report(&self, out: &mut impl Write, totals: &Totals) -> io::Result<()> {
        let o = self.opts;
        writeln!(out)?;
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
        if o.outline.is_some() {
            write!(out, ", {}", plural(totals.symbols, "symbol", "symbols"))?;
        }
        writeln!(out)
    }

    fn children(
        &mut self,
        out: &mut impl Write,
        entry: &Entry,
        path: &[u8],
        glyphs: &Glyphs,
        prefix: &mut Vec<u8>,
    ) -> io::Result<()> {
        self.symbols(out, &entry.symbols, glyphs, prefix)?;
        for (i, child) in entry.children.iter().enumerate() {
            let is_last = i + 1 == entry.children.len();
            let child_path = join(path, child.name.as_bytes());
            let shown = if self.opts.full_path {
                &child_path
            } else {
                child.name.as_bytes()
            };
            let branch = if is_last { glyphs.last } else { glyphs.middle };
            self.entry(out, child, shown, prefix, branch)?;

            let length = prefix.len();
            prefix.extend_from_slice(if is_last {
                glyphs.blank
            } else {
                glyphs.vertical
            });
            self.children(out, child, &child_path, glyphs, prefix)?;
            prefix.truncate(length);
        }
        Ok(())
    }

    fn branch(&self, line: &mut Vec<u8>, prefix: &[u8], branch: &[u8]) {
        let is_ansi = self.opts.lines == Lines::Ansi && !branch.is_empty();
        if is_ansi {
            line.extend_from_slice(b"\x1b(0");
        }
        line.extend_from_slice(prefix);
        line.extend_from_slice(branch);
        if is_ansi {
            line.extend_from_slice(b"\x1b(B");
        }
    }

    fn entry(
        &mut self,
        out: &mut impl Write,
        entry: &Entry,
        shown: &[u8],
        prefix: &[u8],
        branch: &[u8],
    ) -> io::Result<()> {
        let mut line = Vec::new();
        let meta = self.meta_block(entry);
        if self.opts.meta_first {
            line.extend_from_slice(&meta);
        }
        self.branch(&mut line, prefix, branch);
        if !self.opts.meta_first {
            line.extend_from_slice(&meta);
        }

        self.name(&mut line, shown, self.colors.entry(entry));
        if let Some(link) = &entry.link {
            line.extend_from_slice(b" -> ");
            self.name(&mut line, link.target.as_bytes(), self.colors.target(entry));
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
        line.push(b'\n');
        out.write_all(&line)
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

    fn symbols(
        &self,
        out: &mut impl Write,
        symbols: &[Symbol],
        glyphs: &Glyphs,
        prefix: &mut Vec<u8>,
    ) -> io::Result<()> {
        let hide_lines = self.opts.outline.as_ref().is_some_and(|o| o.hide_lines);
        for (i, symbol) in symbols.iter().enumerate() {
            let is_last = i + 1 == symbols.len();
            let mut line = Vec::new();
            let branch = if is_last { glyphs.last } else { glyphs.middle };
            self.branch(&mut line, prefix, branch);
            // Source text may contain escape sequences; do not let them through.
            escape(&mut line, symbol.signature.as_bytes(), true, false, false);
            out.write_all(&line)?;
            if !hide_lines {
                let (dim, reset) = if self.colors.enabled() {
                    ("\x1b[2m", "\x1b[0m")
                } else {
                    ("", "")
                };
                let (start, end) = symbol.lines;
                if start == end {
                    write!(out, "  {dim}[{start}]{reset}")?;
                } else {
                    write!(out, "  {dim}[{start}-{end}]{reset}")?;
                }
            }
            writeln!(out)?;

            let length = prefix.len();
            prefix.extend_from_slice(if is_last {
                glyphs.blank
            } else {
                glyphs.vertical
            });
            self.symbols(out, &symbol.children, glyphs, prefix)?;
            prefix.truncate(length);
        }
        Ok(())
    }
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
