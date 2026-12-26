//! `-X`

use std::io::{self, Write};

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
            write!(out, " encoding=\"{}\"", escape(charset.as_encoded_bytes()))?;
        }
        let newline = self.newline();
        write!(out, "?>{newline}<tree>{newline}")?;
        for root in roots {
            let path = if self.opts.full_path {
                trim_slashes(root.name.as_encoded_bytes())
            } else {
                root.name.as_encoded_bytes()
            };
            self.xml_entry(out, root, path, path, 0)?;
        }
        if !self.opts.no_report {
            let mut counts = Vec::new();
            if self.opts.du {
                counts.push(("size", totals.size));
            }
            counts.push(("directories", totals.dirs as u64));
            if !self.opts.dirs_only {
                counts.push(("files", totals.files as u64));
            }
            if self.counts_symbols() {
                counts.push(("symbols", totals.symbols as u64));
            }
            self.indent(out, 0)?;
            write!(out, "<report>{newline}")?;
            for (name, count) in counts {
                self.indent(out, 1)?;
                write!(out, "<{name}>{count}</{name}>{newline}")?;
            }
            self.indent(out, 0)?;
            write!(out, "</report>{newline}")?;
        }
        write!(out, "</tree>{newline}")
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
        let newline = self.newline();
        self.indent(out, depth)?;
        write!(out, "<{tag} name=\"{}\"", escape(shown))?;
        if !entry.info.is_empty() {
            write!(
                out,
                " info=\"{}\"",
                escape(entry.info.join("\n").as_bytes())
            )?;
        }
        if let Some(link) = &entry.link {
            write!(
                out,
                " target=\"{}\"",
                escape(link.target.as_encoded_bytes())
            )?;
        }
        self.xml_meta(out, entry)?;
        if let Some(doc) = &entry.doc {
            write!(out, " doc=\"{}\"", attribute(doc))?;
        }
        if let Some(summary) = &entry.summary {
            let names = escape(summary.names.join(", ").as_bytes());
            write!(out, " lines=\"{}\" symbols=\"{names}\"", summary.lines)?;
        }
        if !entry.omitted.is_empty() {
            write!(out, " omitted=\"{}\"", entry.omitted)?;
        }
        write!(out, ">")?;
        if let Some(error) = &entry.error {
            write!(out, "<error>{}</error>", escape(error.as_bytes()))?;
        }
        if !entry.children.is_empty() || !entry.symbols.is_empty() {
            write!(out, "{newline}")?;
            for symbol in &entry.symbols {
                self.xml_symbol(out, symbol, depth + 1)?;
            }
            for child in &entry.children {
                let child_path = join(path, child.name.as_encoded_bytes());
                let shown = if self.opts.full_path {
                    &child_path
                } else {
                    child.name.as_encoded_bytes()
                };
                self.xml_entry(out, child, shown, &child_path, depth + 1)?;
            }
            self.indent(out, depth)?;
        }
        write!(out, "</{tag}>{newline}")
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
            let user = escape(self.names.user(m.uid).as_encoded_bytes());
            write!(out, " user=\"{user}\"")?;
        }
        if o.group {
            let group = escape(self.names.group(m.gid).as_encoded_bytes());
            write!(out, " group=\"{group}\"")?;
        }
        if o.size {
            write!(out, " size=\"{}\"", m.size)?;
        }
        if o.date {
            write!(out, " time=\"{}\"", escape(self.time(m).as_encoded_bytes()))?;
        }
        Ok(())
    }

    fn xml_symbol(&self, out: &mut impl Write, symbol: &Symbol, depth: usize) -> io::Result<()> {
        let newline = self.newline();
        self.indent(out, depth)?;
        write!(
            out,
            "<symbol kind=\"{}\" name=\"{}\" signature=\"{}\" start=\"{}\" end=\"{}\"",
            symbol.kind.name(),
            escape(symbol.name.as_bytes()),
            escape(symbol.signature.as_bytes()),
            symbol.lines.0,
            symbol.lines.1,
        )?;
        if !symbol.decorators.is_empty() {
            let decorators = escape(symbol.decorators.join(" ").as_bytes());
            write!(out, " decorators=\"{decorators}\"")?;
        }
        if symbol.context {
            write!(out, " context=\"true\"")?;
        }
        if let Some(doc) = &symbol.doc {
            write!(out, " doc=\"{}\"", attribute(doc))?;
        }
        if symbol.omitted > 0 {
            write!(out, " omitted=\"{}\"", symbol.omitted)?;
        }
        write!(out, ">")?;
        if let Some(body) = &symbol.body {
            write!(out, "<body>{}</body>", escape(body.join("\n").as_bytes()))?;
        }
        if !symbol.children.is_empty() {
            write!(out, "{newline}")?;
            for child in &symbol.children {
                self.xml_symbol(out, child, depth + 1)?;
            }
            self.indent(out, depth)?;
        }
        write!(out, "</symbol>{newline}")
    }
}

/// Several lines of text as the value of an attribute, where parsers would
/// otherwise turn them into one.
fn attribute(text: &str) -> String {
    escape(text.as_bytes()).replace('\n', "&#10;")
}

pub(super) fn escape(bytes: &[u8]) -> String {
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
