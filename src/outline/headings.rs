//! Outlines of markup, based on headings.

use std::iter::Peekable;
use std::ops::Range;

use ast_grep_language::SupportLang;

use super::{Kind, Node, Symbol};

struct Heading {
    level: usize,
    range: Range<usize>,
    line: usize,
    text: String,
}

pub fn extract(lang: SupportLang, root: &Node, source: &str) -> Vec<Symbol> {
    let mut headings = Vec::new();
    if lang == SupportLang::Markdown {
        markdown(root, &mut headings);
    } else {
        html(root, source, &mut headings);
    }

    let last_line = source.lines().count();
    let mut symbols = Vec::new();
    let mut headings = headings.into_iter().peekable();
    nest(&mut headings, 0, lang, &mut symbols);
    close(&mut symbols, source.len(), last_line);
    symbols
}

/// Moves headings deeper than `level` into `symbols`.
fn nest(
    headings: &mut Peekable<impl Iterator<Item = Heading>>,
    level: usize,
    lang: SupportLang,
    symbols: &mut Vec<Symbol>,
) {
    while let Some(h) = headings.next_if(|h| h.level > level) {
        let signature = if lang == SupportLang::Markdown {
            format!("{} {}", "#".repeat(h.level), h.text)
        } else {
            format!("<h{}> {}", h.level, h.text)
        };
        let mut symbol = Symbol {
            kind: Kind::Heading,
            name: h.text,
            decorators: Vec::new(),
            signature: signature.trim_end().to_owned(),
            lines: (h.line, h.line),
            first_line: h.line,
            children: Vec::new(),
            context: false,
            doc: None,
            body: None,
            omitted: 0,
            owner: None,
            is_detail: false,
            extent: h.range.clone(),
            node: h.range,
            matched: false,
        };
        nest(headings, h.level, lang, &mut symbol.children);
        symbols.push(symbol);
    }
}

/// Extends each heading until just before the next one, or to `end`.
fn close(symbols: &mut [Symbol], end: usize, end_line: usize) {
    let mut next = (end, end_line);
    for symbol in symbols.iter_mut().rev() {
        symbol.extent.end = next.0;
        symbol.lines.1 = next.1.max(symbol.lines.0);
        close(&mut symbol.children, next.0, next.1);
        next = (symbol.extent.start, symbol.lines.0.saturating_sub(1));
    }
}

fn markdown(node: &Node, out: &mut Vec<Heading>) {
    for child in node.named_children() {
        let kind = child.kind();
        match kind.as_ref() {
            // Only top-level sections nest; headings in quotes and lists are
            // not part of the document's structure.
            "section" => markdown(&child, out),
            "atx_heading" | "setext_heading" => {
                let marker = child.children().find_map(|c| {
                    let kind = c.kind();
                    let level = kind
                        .strip_prefix("atx_h")
                        .or_else(|| kind.strip_prefix("setext_h"))?;
                    level.chars().next()?.to_digit(10)
                });
                let content = child
                    .children()
                    .find(|c| matches!(c.kind().as_ref(), "inline" | "paragraph"));
                out.push(Heading {
                    level: marker.unwrap_or(1) as usize,
                    range: child.range(),
                    line: child.start_pos().line() + 1,
                    text: content.map_or(String::new(), |c| {
                        c.text().split_whitespace().collect::<Vec<_>>().join(" ")
                    }),
                });
            }
            _ => {}
        }
    }
}

fn html(root: &Node, source: &str, out: &mut Vec<Heading>) {
    for node in root.dfs().filter(|n| n.kind() == "element") {
        let Some(level) = heading_level(&node) else {
            continue;
        };
        out.push(Heading {
            level,
            range: node.range(),
            line: node.start_pos().line() + 1,
            text: html_text(&node, source),
        });
    }
}

fn heading_level(element: &Node) -> Option<usize> {
    let tag = element.child(0).filter(|t| t.kind() == "start_tag")?;
    let name = tag.children().find(|c| c.kind() == "tag_name")?;
    match name.text().as_bytes() {
        [b'h' | b'H', level @ b'1'..=b'6'] => Some(usize::from(level - b'0')),
        _ => None,
    }
}

/// The text content of an element, on one line.
fn html_text(element: &Node, source: &str) -> String {
    let mut text = String::new();
    let mut previous_end = None;
    for node in element.dfs() {
        let kind = node.kind();
        if kind != "text" && kind != "entity" {
            continue;
        }
        let range = node.range();
        let is_space = |b: Option<&u8>| b.is_some_and(u8::is_ascii_whitespace);
        if let Some(end) = previous_end
            && (is_space(source.as_bytes().get(end))
                || is_space(source.as_bytes().get(range.start - 1)))
        {
            text.push(' ');
        }
        previous_end = Some(range.end);
        let content = node.text();
        text.push_str(match content.as_ref() {
            "&amp;" => "&",
            "&lt;" => "<",
            "&gt;" => ">",
            "&quot;" => "\"",
            "&#39;" | "&apos;" => "'",
            "&nbsp;" => " ",
            other => other,
        });
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
