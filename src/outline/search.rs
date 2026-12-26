//! Finding places inside of code, for `--ast`, `--refs`, `--grep` and `--at`.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use ast_grep_core::Pattern;
use ast_grep_language::{Language, LanguageExt, SupportLang};
use regex::Regex;

use super::{Kind, LANGS, Node, Symbol, is_permissive, last_line};

/// Longer lines, as in minified code, are cut down to the match.
const MAX_LINE: usize = 200;

/// Parses an `--ast` pattern as each of the languages.
pub fn compile(
    pattern: &str,
    langs: &[SupportLang],
) -> Result<HashMap<SupportLang, Vec<Pattern>>, String> {
    let mut compiled = HashMap::new();
    let mut last_error = None;
    for &lang in LANGS.iter().flat_map(|(_, langs)| *langs) {
        let wanted = if langs.is_empty() {
            !is_permissive(lang)
        } else {
            langs.contains(&lang)
        };
        if !wanted {
            continue;
        }
        let mut patterns = Vec::new();
        match Pattern::try_new(pattern, lang) {
            Ok(p) if !p.has_error() => patterns.push(p),
            Ok(_) => {}
            Err(err) => last_error = Some(err.to_string()),
        }
        patterns.extend(in_function(pattern, lang));
        if !patterns.is_empty() {
            compiled.insert(lang, patterns);
        }
    }
    if compiled.is_empty() {
        return Err(format!(
            "Invalid --ast pattern `{pattern}': {}. It has to be complete code, \
             such as a whole call or statement",
            last_error
                .as_deref()
                .unwrap_or("it is not valid syntax")
                .trim_end_matches('.')
        ));
    }
    Ok(compiled)
}

/// Parses a pattern as part of a function.
///
/// The same text can mean something else at the top level of a file: there, Go
/// takes `http.Error` for a type and C takes `free($P)` for a declaration, so
/// that the pattern would never match an expression.
fn in_function(pattern: &str, lang: SupportLang) -> Option<Pattern> {
    let (before, after) = match lang {
        SupportLang::Go => ("package p\nfunc _() {\n_ = ", "\n}"),
        SupportLang::C | SupportLang::Cpp => ("void f() {\n", ";\n}"),
        SupportLang::Java | SupportLang::CSharp => ("class C { void f() {\n", ";\n} }"),
        SupportLang::Dart => ("void f() {\n", ";\n}"),
        SupportLang::Php => ("<?php\n", ";"),
        SupportLang::Solidity => ("contract C { function f() {\n", ";\n} }"),
        SupportLang::Rust => ("fn f() {\n", ";\n}"),
        SupportLang::Zig => ("fn f() void {\n_ = ", ";\n}"),
        _ => return None,
    };
    let context = format!("{before}{pattern}{after}");
    // Preprocessing replaces `$` by something of another length.
    let start = lang.pre_process_pattern(before).len();
    let end = start + lang.pre_process_pattern(pattern).len();
    let source = lang.pre_process_pattern(&context);
    let tree = lang.ast_grep(source.as_ref());
    let root = tree.root();
    let node = root
        .dfs()
        .find(|n| n.is_named() && n.range() == (start..end))?;
    if node.is_leaf() || node.dfs().any(|n| n.is_error() || n.is_missing()) {
        return None;
    }
    // The pattern is found again by its kind, so that has to be unambiguous.
    let first = root.dfs().find(|n| n.kind_id() == node.kind_id())?;
    if first.range() != node.range() {
        return None;
    }
    Pattern::contextual(&context, &node.kind(), lang)
        .ok()
        .filter(|p| !p.has_error())
}

/// Adds the matches of any of the patterns.
pub fn add_matches(symbols: &mut Vec<Symbol>, root: &Node, patterns: &[Pattern], source: &str) {
    let mut seen = HashSet::new();
    for pattern in patterns {
        for found in root.find_all(pattern) {
            if seen.insert(found.range()) {
                add(symbols, &found, None, source);
            }
        }
    }
}

/// The `c` of `a.b.c`, `a::b::c` or `a->c`.
pub fn last_part(name: &str) -> &str {
    name.rsplit(['.', ':', '>']).next().unwrap_or(name)
}

/// Adds the places where one of the names is mentioned in code, as opposed to in
/// strings and comments.
pub fn add_refs(symbols: &mut Vec<Symbol>, root: &Node, names: &[String], source: &str) {
    // Compare the last part of qualified names first, as it is a node.
    let names: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), last_part(name)))
        .collect();
    let mut pending = vec![root.clone()];
    while let Some(node) = pending.pop() {
        if is_text(&node.kind()) {
            continue;
        }
        let range = node.range();
        let text = &source[range.clone()];
        if !names.iter().any(|(_, last)| text.contains(last)) {
            continue;
        }
        // Some names, such as the `$x` of PHP, consist of a sigil and a name.
        let is_name = names.iter().any(|(full, last)| {
            text == *last && (full == last || source[..range.end].ends_with(full))
        });
        if is_name && node.is_named() {
            add(symbols, &node, Some(text), source);
            continue;
        }
        let at = pending.len();
        pending.extend(node.children());
        pending[at..].reverse();
    }
}

/// Whether a kind of node holds text rather than code. Strings may still have
/// code interpolated into them, so only their literal parts count.
fn is_text(kind: &str) -> bool {
    kind.contains("comment")
        || kind.contains("haddock")
        || matches!(
            kind,
            "string_content"
                | "string_fragment"
                | "string_literal_content"
                | "string_value"
                | "escape_sequence"
                | "template_chars"
                | "heredoc_content"
                | "heredoc_body"
                | "raw_string"
                | "line_str_text"
                | "quoted_content"
                | "text"
        )
}

/// Files a match under the innermost symbol that contains it, or marks the
/// symbols that it is a match of. `name` is what was searched for, if a name.
fn add(symbols: &mut Vec<Symbol>, found: &Node, name: Option<&str>, source: &str) {
    let range = found.range();
    let contains = |outer: &Range<usize>, inner: &Range<usize>| {
        outer.start <= inner.start && inner.end <= outer.end
    };
    let mut is_definition = false;
    for symbol in symbols.iter_mut().filter(|s| s.kind != Kind::Match) {
        if contains(&range, &symbol.node) {
            symbol.matched = true;
            is_definition = true;
        }
    }
    if is_definition {
        return;
    }
    let line = found.start_pos().line() + 1;
    let container = symbols
        .iter_mut()
        .find(|s| s.kind != Kind::Match && contains(&s.extent, &range));
    if let Some(symbol) = container {
        // Mentions that the signature already shows are not repeated below it.
        if let Some(name) = name
            && (symbol.first_line..=symbol.lines.0).contains(&line)
            && has_word(&symbol.title(), name)
        {
            mark(symbol, line, &range, source);
        } else {
            add(&mut symbol.children, found, name, source);
        }
        return;
    }
    let lines = (line, last_line(found));
    let text = whole_line(source, &range, lines.0 != lines.1);
    insert(symbols, name.unwrap_or_default(), text, lines, range);
}

/// Adds a place in the code among the symbols around it.
fn insert(
    symbols: &mut Vec<Symbol>,
    name: &str,
    signature: String,
    lines: (usize, usize),
    range: Range<usize>,
) {
    if symbols
        .iter()
        .any(|s| s.kind == Kind::Match && s.lines == lines)
    {
        return;
    }
    let symbol = Symbol {
        kind: Kind::Match,
        name: name.to_owned(),
        decorators: Vec::new(),
        signature,
        lines,
        first_line: lines.0,
        children: Vec::new(),
        context: false,
        doc: None,
        body: None,
        omitted: 0,
        owner: None,
        is_detail: false,
        extent: range.clone(),
        node: range,
        matched: true,
    };
    // Keep source order.
    let at = symbols.partition_point(|s| s.extent.start <= symbol.extent.start);
    symbols.insert(at, symbol);
}

/// A line that `--grep` or `--at` is about.
pub struct Line {
    /// Counted from 1.
    pub number: usize,
    /// What was found on it, or for `--at` all of it.
    pub range: Range<usize>,
    /// Whether to show the definition that it is in, rather than the line.
    pub wants_container: bool,
    /// Whether it was asked for by its number, whatever is on it.
    pub is_numbered: bool,
}

/// The lines that match, like grep would list them.
pub fn matching_lines(source: &str, pattern: &Regex) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (i, line) in source.split_inclusive('\n').enumerate() {
        let text = line.strip_suffix('\n').unwrap_or(line);
        let text = text.strip_suffix('\r').unwrap_or(text);
        if let Some(found) = pattern.find(text) {
            lines.push(Line {
                number: i + 1,
                range: start + found.start()..start + found.end(),
                wants_container: false,
                is_numbered: false,
            });
        }
        start += line.len();
    }
    lines
}

/// The lines with these numbers. Those past the end are left out.
pub fn numbered_lines(source: &str, numbers: &[usize], wants_container: bool) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (i, line) in source.split_inclusive('\n').enumerate() {
        if numbers.contains(&(i + 1)) {
            let indent = line.len() - line.trim_start().len();
            let end = line.trim_end().len();
            lines.push(Line {
                number: i + 1,
                range: start + indent.min(end)..start + end,
                wants_container,
                is_numbered: true,
            });
        }
        start += line.len();
    }
    lines
}

/// Files a line under the innermost symbol that it is part of.
pub fn add_line(symbols: &mut Vec<Symbol>, line: &Line, source: &str) {
    let is_inside = |s: &Symbol| s.first_line <= line.number && line.number <= s.lines.1;
    let container = symbols
        .iter_mut()
        .filter(|s| s.kind != Kind::Match && is_inside(s))
        .filter(|s| !(line.wants_container && s.is_detail))
        .min_by_key(|s| s.lines.1 - s.lines.0);
    let Some(symbol) = container else {
        // Neighbours are taken together, unless they are to be told apart.
        let above = symbols.iter_mut().find(|s| {
            s.kind == Kind::Match && s.lines.1 + 1 == line.number && line.wants_container
        });
        if let Some(above) = above {
            if above.lines.0 == above.lines.1 {
                above.signature.push_str(" …");
            }
            above.lines.1 = line.number;
            above.extent.end = line.range.end;
            return;
        }
        if line.wants_container && line.range.is_empty() {
            return;
        }
        let text = whole_line(source, &line.range, false);
        let lines = (line.number, line.number);
        return insert(symbols, "", text, lines, line.range.clone());
    };
    let is_leaf = symbol.children.iter().all(|s| s.is_detail);
    if line.wants_container && is_leaf {
        symbol.matched = true;
    } else if line.number <= symbol.lines.0
        && (line.is_numbered || symbol.title().contains(&source[line.range.clone()]))
    {
        mark(symbol, line.number, &line.range, source);
    } else {
        add_line(&mut symbol.children, line, source);
    }
}

/// Marks a symbol as found by the line that it starts on, or that one of its
/// decorators is on.
fn mark(symbol: &mut Symbol, line: usize, range: &Range<usize>, source: &str) {
    symbol.matched = true;
    // What it is defined as is of interest too, like in any other use.
    let has_value = matches!(symbol.kind, Kind::Const | Kind::Var | Kind::Field);
    if has_value && symbol.lines == (line, line) {
        let text = whole_line(source, range, false);
        symbol.decorators.retain(|d| !text.contains(d));
        symbol.signature = text;
    }
}

fn has_word(text: &str, word: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(at, _)| {
        !text[..at].ends_with(is_part) && !text[at + word.len()..].starts_with(is_part)
    })
}

/// The line that a match starts on, which tells more than the match alone.
fn whole_line(source: &str, range: &Range<usize>, is_longer: bool) -> String {
    let start = source[..range.start].rfind('\n').map_or(0, |at| at + 1);
    let end = source[range.start..]
        .find('\n')
        .map_or(source.len(), |at| range.start + at);
    let mut line = source[start..end].trim();
    if line.len() > MAX_LINE {
        line = source[range.start..range.end.min(end)].trim();
    }
    let mut text: String = line.chars().take(MAX_LINE).collect();
    if is_longer || text.len() < line.len() {
        text.push_str(" …");
    }
    text
}
