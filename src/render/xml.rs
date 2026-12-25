//! `-X`

use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;

use super::{Renderer, join, meta, trim_slashes, type_name};
use crate::entry::{Entry, Totals};
use crate::outline::Symbol;

impl Renderer<'_> {
    pub(super) fn xml(
        &mut self,
        out: &mut impl Write,
        roots: &[Entry],
        totals: &Totals,
    ) -> io::Result<()> {
        let charset = self
            .charset()
            .or_else(|| self.utf8_names.then(|| "UTF-8".into()));
        write!(out, "<?xml version=\"1.0\"")?;
        if let Some(charset) = charset {
            write!(out, " encoding=\"{}\"", escape(charset.as_bytes()))?;
        }
        writeln!(out, "?>")?;
        writeln!(out, "<tree>")?;
        for root in roots {
            let path = if self.opts.full_path {
                trim_slashes(root.name.as_bytes())
            } else {
                root.name.as_bytes()
            };
            self.xml_entry(out, root, path, path, 1)?;
        }
        if !self.opts.no_report {
            writeln!(out, "  <report>")?;
            if self.opts.du {
                writeln!(out, "    <size>{}</size>", totals.size)?;
            }
            writeln!(out, "    <directories>{}</directories>", totals.dirs)?;
            if !self.opts.dirs_only {
                writeln!(out, "    <files>{}</files>", totals.files)?;
            }
            if self.opts.outline.is_some() {
                writeln!(out, "    <symbols>{}</symbols>", totals.symbols)?;
            }
            writeln!(out, "  </report>")?;
        }
        writeln!(out, "</tree>")
    }

    fn xml_entry(
        &mut self,
        out: &mut impl Write,
        entry: &Entry,
        shown: &[u8],
        path: &[u8],
        depth: usize,
    ) -> io::Result<()> {
        let tag = type_name(entry.file_type);
        indent(out, depth)?;
        write!(out, "<{tag} name=\"{}\"", escape(shown))?;
        if let Some(link) = &entry.link {
            write!(out, " target=\"{}\"", escape(link.target.as_bytes()))?;
        }
        self.xml_meta(out, entry)?;
        write!(out, ">")?;
        if let Some(error) = &entry.error {
            write!(out, "<error>{}</error>", escape(error.as_bytes()))?;
        }
        if !entry.children.is_empty() || !entry.symbols.is_empty() {
            writeln!(out)?;
            for symbol in &entry.symbols {
                xml_symbol(out, symbol, depth + 1)?;
            }
            for child in &entry.children {
                let child_path = join(path, child.name.as_bytes());
                let shown = if self.opts.full_path {
                    &child_path
                } else {
                    child.name.as_bytes()
                };
                self.xml_entry(out, child, shown, &child_path, depth + 1)?;
            }
            indent(out, depth)?;
        }
        writeln!(out, "</{tag}>")
    }

    fn xml_meta(&mut self, out: &mut impl Write, entry: &Entry) -> io::Result<()> {
        if !self.has_meta() {
            return Ok(());
        }
        let o = self.opts;
        let m = &entry.meta;
        if o.inodes {
            write!(out, " inode=\"{}\"", m.inode)?;
        }
        if o.device {
            write!(out, " dev=\"{}\"", m.device)?;
        }
        if o.perms {
            write!(
                out,
                " mode=\"{:04o}\" prot=\"{}\"",
                m.mode & 0o7777,
                meta::permissions(m.mode)
            )?;
        }
        if o.user {
            let user = escape(self.names.user(m.uid).as_bytes());
            write!(out, " user=\"{user}\"")?;
        }
        if o.group {
            let group = escape(self.names.group(m.gid).as_bytes());
            write!(out, " group=\"{group}\"")?;
        }
        if o.size {
            write!(out, " size=\"{}\"", m.size)?;
        }
        if o.date {
            write!(out, " time=\"{}\"", escape(self.time(m).as_bytes()))?;
        }
        Ok(())
    }
}

fn xml_symbol(out: &mut impl Write, symbol: &Symbol, depth: usize) -> io::Result<()> {
    indent(out, depth)?;
    write!(
        out,
        "<symbol kind=\"{}\" name=\"{}\" signature=\"{}\" start=\"{}\" end=\"{}\">",
        symbol.kind.name(),
        escape(symbol.name.as_bytes()),
        escape(symbol.signature.as_bytes()),
        symbol.lines.0,
        symbol.lines.1,
    )?;
    if !symbol.children.is_empty() {
        writeln!(out)?;
        for child in &symbol.children {
            xml_symbol(out, child, depth + 1)?;
        }
        indent(out, depth)?;
    }
    writeln!(out, "</symbol>")
}

fn indent(out: &mut impl Write, depth: usize) -> io::Result<()> {
    write!(out, "{:width$}", "", width = depth * 2)
}

fn escape(bytes: &[u8]) -> String {
    let mut out = String::new();
    for c in String::from_utf8_lossy(bytes).chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Other control characters are not allowed in XML at all.
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => out.push('\u{fffd}'),
            c => out.push(c),
        }
    }
    out
}
