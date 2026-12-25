//! `-J`

use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;

use super::{Renderer, join, meta, trim_slashes, type_name};
use crate::entry::{Entry, Totals};
use crate::outline::Symbol;

impl Renderer<'_> {
    pub(super) fn json(
        &mut self,
        out: &mut impl Write,
        roots: &[Entry],
        totals: &Totals,
    ) -> io::Result<()> {
        writeln!(out, "[")?;
        for (i, root) in roots.iter().enumerate() {
            let path = if self.opts.full_path {
                trim_slashes(root.name.as_bytes())
            } else {
                root.name.as_bytes()
            };
            self.json_entry(out, root, path, path, 1)?;
            writeln!(out, "{}", if i + 1 < roots.len() { "," } else { "" })?;
        }
        if !self.opts.no_report {
            writeln!(out, ",")?;
            write!(out, "  {{\"type\":\"report\"")?;
            if self.opts.du {
                write!(out, ",\"size\":{}", totals.size)?;
            }
            write!(out, ",\"directories\":{}", totals.dirs)?;
            if !self.opts.dirs_only {
                write!(out, ",\"files\":{}", totals.files)?;
            }
            if self.opts.outline.is_some() {
                write!(out, ",\"symbols\":{}", totals.symbols)?;
            }
            writeln!(out, "}}")?;
        } else {
            writeln!(out)?;
        }
        writeln!(out, "]")
    }

    fn json_entry(
        &mut self,
        out: &mut impl Write,
        entry: &Entry,
        shown: &[u8],
        path: &[u8],
        depth: usize,
    ) -> io::Result<()> {
        indent(out, depth)?;
        write!(
            out,
            "{{\"type\":\"{}\",\"name\":{}",
            type_name(entry.file_type),
            string(shown)
        )?;
        if let Some(link) = &entry.link {
            write!(out, ",\"target\":{}", string(link.target.as_bytes()))?;
        }
        self.json_meta(out, entry)?;

        if entry.children.is_empty() && entry.symbols.is_empty() && entry.error.is_none() {
            return write!(out, "}}");
        }
        write!(out, ",\"contents\":[")?;
        let mut first = true;
        if let Some(error) = &entry.error {
            write!(out, "{{\"error\": {}}}", string(error.as_bytes()))?;
            first = false;
        }
        for symbol in &entry.symbols {
            separate(out, &mut first)?;
            json_symbol(out, symbol, depth + 1)?;
        }
        for child in &entry.children {
            separate(out, &mut first)?;
            let child_path = join(path, child.name.as_bytes());
            let shown = if self.opts.full_path {
                &child_path
            } else {
                child.name.as_bytes()
            };
            self.json_entry(out, child, shown, &child_path, depth + 1)?;
        }
        writeln!(out)?;
        indent(out, depth)?;
        write!(out, "]}}")
    }

    fn json_meta(&mut self, out: &mut impl Write, entry: &Entry) -> io::Result<()> {
        if !self.has_meta() {
            return Ok(());
        }
        let o = self.opts;
        let m = &entry.meta;
        if o.inodes {
            write!(out, ",\"inode\":{}", m.inode)?;
        }
        if o.device {
            write!(out, ",\"dev\":{}", m.device)?;
        }
        if o.perms {
            write!(
                out,
                ",\"mode\":\"{:04o}\",\"prot\":\"{}\"",
                m.mode & 0o7777,
                meta::permissions(m.mode)
            )?;
        }
        if o.user {
            let user = string(self.names.user(m.uid).as_bytes());
            write!(out, ",\"user\":{user}")?;
        }
        if o.group {
            let group = string(self.names.group(m.gid).as_bytes());
            write!(out, ",\"group\":{group}")?;
        }
        if o.human {
            write!(
                out,
                ",\"size\":\"{}\"",
                meta::human_size(m.size, o.si).trim()
            )?;
        } else if o.size {
            write!(out, ",\"size\":{}", m.size)?;
        }
        if o.date {
            write!(out, ",\"time\":{}", string(self.time(m).as_bytes()))?;
        }
        Ok(())
    }
}

fn json_symbol(out: &mut impl Write, symbol: &Symbol, depth: usize) -> io::Result<()> {
    indent(out, depth)?;
    write!(
        out,
        "{{\"type\":\"symbol\",\"kind\":\"{}\",\"name\":{},\"signature\":{},\"start\":{},\"end\":{}",
        symbol.kind.name(),
        string(symbol.name.as_bytes()),
        string(symbol.signature.as_bytes()),
        symbol.lines.0,
        symbol.lines.1,
    )?;
    if !symbol.children.is_empty() {
        write!(out, ",\"contents\":[")?;
        let mut first = true;
        for child in &symbol.children {
            separate(out, &mut first)?;
            json_symbol(out, child, depth + 1)?;
        }
        writeln!(out)?;
        indent(out, depth)?;
        write!(out, "]")?;
    }
    write!(out, "}}")
}

fn separate(out: &mut impl Write, first: &mut bool) -> io::Result<()> {
    let comma = if std::mem::take(first) { "" } else { "," };
    writeln!(out, "{comma}")
}

fn indent(out: &mut impl Write, depth: usize) -> io::Result<()> {
    write!(out, "{:width$}", "", width = depth * 2)
}

/// A quoted JSON string. Bytes that are not UTF-8 cannot be represented and
/// become U+FFFD.
fn string(bytes: &[u8]) -> String {
    let mut out = String::from("\"");
    for c in String::from_utf8_lossy(bytes).chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
