//! `-H`

use std::io::{self, Write};
use std::path::Path;

use super::xml::escape;
use super::{Renderer, join, trim_slashes};
use crate::cli::ColorWhen;
use crate::entry::{Entry, FileType, Totals};
use crate::outline::Symbol;

const SPACE: &str = "&nbsp;";

const STYLE: &str = "\
  body { font-family: monospace, sans-serif; color: black; }
  a { text-decoration: none; }
  a:hover { text-decoration: underline; background-color: yellow; }
  .NORM { color: black; }
  .FIFO { color: purple; }
  .DIR { color: blue; }
  .SOCK { color: fuchsia; }
  .EXEC { color: green; }
  .SYMBOL { color: dimgray; }
";

impl Renderer<'_> {
    pub(super) fn html(
        &mut self,
        out: &mut impl Write,
        roots: &[Entry],
        totals: &Totals,
    ) -> io::Result<()> {
        let title = self.opts.html.title.as_deref().unwrap_or("Directory Tree");
        let title = escape(title.as_bytes());
        match &self.opts.html.intro {
            Some(file) => copy(out, file.as_ref())?,
            None => {
                let charset = self
                    .charset()
                    .or_else(|| self.utf8_names.then(|| "UTF-8".into()));
                let charset = charset.unwrap_or_else(|| "iso-8859-1".into());
                write!(
                    out,
                    "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"{}\">\n\
                     <title>{title}</title>\n<style>\n{STYLE}</style>\n</head>\n\
                     <body>\n<h1>{title}</h1>\n<p>\n",
                    escape(charset.as_encoded_bytes()),
                )?;
            }
        }
        let glyphs = self.glyphs(SPACE);
        for root in roots {
            let path = if self.opts.full_path {
                trim_slashes(root.name.as_encoded_bytes())
            } else {
                root.name.as_encoded_bytes()
            };
            // Links can start below the listed directory instead of above it.
            let skipped = if self.opts.html.strip_root {
                path.len()
            } else {
                0
            };
            self.html_entry(out, root, path, path, skipped, b"", b"")?;
            self.html_children(out, root, path, skipped, &glyphs, &mut Vec::new())?;
        }
        if !self.opts.no_report {
            write!(out, "<br><br><p>\n\n")?;
            self.report(out, totals)?;
            write!(out, "\n\n</p>\n")?;
        }
        match &self.opts.html.outro {
            Some(file) => copy(out, file.as_ref()),
            None => writeln!(out, "</body>\n</html>"),
        }
    }

    fn html_children(
        &mut self,
        out: &mut impl Write,
        entry: &Entry,
        path: &[u8],
        skipped: usize,
        glyphs: &super::text::Glyphs,
        prefix: &mut Vec<u8>,
    ) -> io::Result<()> {
        html_symbols(
            out,
            &entry.symbols,
            glyphs,
            prefix,
            entry.children.is_empty(),
        )?;
        for (i, child) in entry.children.iter().enumerate() {
            let is_last = i + 1 == entry.children.len();
            let branch = if is_last {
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
            self.html_entry(out, child, shown, &child_path, skipped, prefix, branch)?;
            let length = prefix.len();
            prefix.extend_from_slice(if is_last {
                &glyphs.blank
            } else {
                &glyphs.vertical
            });
            self.html_children(out, child, &child_path, skipped, glyphs, prefix)?;
            prefix.truncate(length);
        }
        Ok(())
    }

    #[expect(clippy::too_many_arguments)]
    fn html_entry(
        &mut self,
        out: &mut impl Write,
        entry: &Entry,
        shown: &[u8],
        path: &[u8],
        skipped: usize,
        prefix: &[u8],
        branch: &[u8],
    ) -> io::Result<()> {
        let meta = self.meta_block(entry);
        let meta = String::from_utf8_lossy(meta.trim_ascii_end()).replace(' ', SPACE);
        let meta = if meta.is_empty() {
            meta
        } else {
            format!("{meta}{}", SPACE.repeat(4))
        };
        let mut line = Vec::new();
        if self.opts.meta_first {
            line.extend_from_slice(meta.as_bytes());
        }
        line.push(b'\t');
        line.extend_from_slice(prefix);
        line.extend_from_slice(branch);
        if !self.opts.meta_first {
            line.extend_from_slice(meta.as_bytes());
        }

        let mut tag = String::from("<a");
        let is_known = entry.file_type != FileType::Unknown;
        if is_known && self.opts.color == ColorWhen::Always {
            tag += &format!(" class=\"{}\"", class(entry));
        }
        if !entry.info.is_empty() {
            tag += &format!(" title=\"{}\"", escape(entry.info.join("\n").as_bytes()));
        }
        if is_known && !self.opts.html.no_links {
            let base = escape(self.opts.html.base.as_bytes());
            let mut url = url_encode(&path[skipped..]);
            if cfg!(windows) {
                url = url.replace("%5C", "/");
            }
            let slash = if entry.is_dir() { "/" } else { "" };
            tag += &format!(" href=\"{base}{url}{slash}\"");
        }
        line.extend_from_slice(format!("{tag}>{}</a>", escape(shown)).as_bytes());
        if let Some(error) = &entry.error {
            line.extend_from_slice(format!("  [{error}]").as_bytes());
        }
        if !entry.omitted.is_empty() {
            line.extend_from_slice(format!("  [+{}]", entry.omitted).as_bytes());
        }
        line.extend_from_slice(b"<br>\n");
        out.write_all(&line)
    }
}

fn html_symbols(
    out: &mut impl Write,
    symbols: &[Symbol],
    glyphs: &super::text::Glyphs,
    prefix: &mut Vec<u8>,
    is_end: bool,
) -> io::Result<()> {
    for (i, symbol) in symbols.iter().enumerate() {
        let is_last = is_end && i + 1 == symbols.len();
        write!(out, "\t")?;
        out.write_all(prefix)?;
        out.write_all(if is_last {
            &glyphs.last
        } else {
            &glyphs.middle
        })?;
        let (start, end) = symbol.lines;
        let signature = escape(symbol.signature.as_bytes());
        writeln!(
            out,
            "<span class=\"SYMBOL\">{signature}  [{start}-{end}]</span><br>"
        )?;
        let length = prefix.len();
        prefix.extend_from_slice(if is_last {
            &glyphs.blank
        } else {
            &glyphs.vertical
        });
        html_symbols(out, &symbol.children, glyphs, prefix, true)?;
        prefix.truncate(length);
    }
    Ok(())
}

fn class(entry: &Entry) -> &'static str {
    let meta = match &entry.link {
        Some(link) => link.meta.unwrap_or_default(),
        None => entry.meta,
    };
    match meta.file_type() {
        _ if entry.is_dir() => "DIR",
        _ if meta.mode & 0o111 != 0 => "EXEC",
        FileType::Fifo => "FIFO",
        FileType::Socket => "SOCK",
        _ => "NORM",
    }
}

/// Copies a file that was given to replace the start or end of the page.
fn copy(out: &mut impl Write, file: &Path) -> io::Result<()> {
    let text = std::fs::read(file)
        .map_err(|err| io::Error::new(err.kind(), format!("{}: {err}", file.display())))?;
    out.write_all(&text)
}

/// Encodes a path for use in a URL.
pub(super) fn url_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for &b in bytes {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) || cfg!(windows) && b == b':' {
            out.push(b.into());
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
