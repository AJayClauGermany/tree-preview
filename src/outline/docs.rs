//! Documentation comments, for `--doc` and `--docs`.
//!
//! This works on lines of text rather than on syntax, since what documents what
//! is a matter of layout in nearly every language.

use std::fs;
use std::path::{Path, PathBuf};

use ast_grep_language::{Language, SupportLang};

use super::{Kind, Symbol};

const MAX_LENGTH: usize = 120;

/// What lines of comments start with.
fn markers(lang: SupportLang) -> &'static [&'static str] {
    match lang {
        SupportLang::Python
        | SupportLang::Ruby
        | SupportLang::Bash
        | SupportLang::Elixir
        | SupportLang::Yaml
        | SupportLang::Nix => &["#"],
        SupportLang::Hcl => &["#", "//"],
        SupportLang::Haskell | SupportLang::Lua => &["--"],
        SupportLang::Json | SupportLang::Html | SupportLang::Markdown => &[],
        _ => &["//"],
    }
}

/// What starts and ends comments of several lines.
fn delimiters(lang: SupportLang) -> Option<(&'static str, &'static str)> {
    match lang {
        SupportLang::Haskell => Some(("{-", "-}")),
        SupportLang::Lua => Some(("--[[", "]]")),
        _ if markers(lang).contains(&"#") && lang != SupportLang::Hcl => None,
        _ => Some(("/*", "*/")),
    }
}

/// Which part of the documentation to show.
#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Sentence,
    All,
}

pub fn of_symbol(lang: SupportLang, lines: &[&str], symbol: &Symbol, part: Part) -> Option<String> {
    let (start, end) = symbol.lines;
    let inside = lines.get(start - 1..end)?;
    let documented = match lang {
        SupportLang::Python => docstring_in(inside, part),
        SupportLang::Elixir if symbol.kind == Kind::Module => moduledoc_in(inside, part),
        SupportLang::Elixir => elixir_doc(lines.get(..start - 1)?, part),
        _ => None,
    };
    if documented.is_some() {
        return documented;
    }
    // Decorators usually go between a definition and its documentation, but
    // may also come before both.
    let blocks = [start, symbol.first_line].map(|start| comments_above(lang, &lines[..start - 1]));
    let mut blocks = blocks.into_iter().flatten().flatten();
    let first = blocks.next()?;
    let block = if is_documentation(lang, first) {
        first
    } else {
        blocks.find(|b| is_documentation(lang, b)).unwrap_or(first)
    };
    excerpt(lang, block, part)
}

/// The comments right above a definition, starting with the closest one.
fn comments_above<'a>(lang: SupportLang, mut above: &'a [&'a str]) -> Option<Vec<&'a [&'a str]>> {
    let mut blocks = Vec::new();
    loop {
        while let Some((line, rest)) = above.split_last()
            && line.trim_start().starts_with(['@', '[']) | line.trim_start().starts_with("#[")
        {
            above = rest;
        }
        let Some(block) = comment_at_end(lang, above) else {
            return (!blocks.is_empty()).then_some(blocks);
        };
        above = &above[..above.len() - block.len()];
        blocks.push(block);
    }
}

/// Whether a line is of the kind of comment that is only for documentation,
/// which many languages have next to the ordinary kind.
fn is_doc_line(lang: SupportLang, line: &str) -> bool {
    let line = line.trim_start();
    match lang {
        SupportLang::Haskell => line.starts_with("-- |") || line.starts_with("{-|"),
        SupportLang::Lua => line.starts_with("---") || line.starts_with("--[[-"),
        _ if markers(lang).contains(&"//") => {
            line.starts_with("///") && !line.starts_with("////")
                || line.starts_with("//!")
                || line.starts_with("/**") && !line.starts_with("/**/")
                || line.starts_with("/*!")
        }
        _ => false,
    }
}

fn is_documentation(lang: SupportLang, block: &[&str]) -> bool {
    block.iter().any(|line| is_doc_line(lang, line))
}

/// Whether a line is an instruction to a tool.
fn is_directive(line: &str) -> bool {
    let text = line
        .trim_start()
        .trim_start_matches(['/', '#', '-', '*', ' ']);
    [
        "go:",
        "+build",
        "nolint",
        "eslint-",
        "@ts-",
        "prettier-",
        "noqa",
        "pylint:",
        "type: ignore",
        "rubocop:",
    ]
    .iter()
    .any(|start| text.starts_with(start))
}

/// Whether a comment is for those who work on the code, not those who use it.
fn is_note(block: &[&str]) -> bool {
    let text = block.first().map_or("", |line| line.trim_start());
    let text = text.trim_start_matches(['/', '#', '-', '*', ' ']);
    ["TODO", "FIXME", "XXX", "HACK", "SAFETY"]
        .iter()
        .any(|start| text.starts_with(start))
}

/// What a comment says.
fn excerpt(lang: SupportLang, block: &[&str], part: Part) -> Option<String> {
    let opening = delimiters(lang).map(|(start, _)| start);
    let is_long = opening.is_some_and(|start| block[0].trim_start().starts_with(start));
    let is_mixed = !is_long && is_documentation(lang, block);
    let lines: Vec<&str> = block
        .iter()
        .copied()
        // In Lua and Haskell, only the first line is special.
        .filter(|line| !is_mixed || !line.trim_start().starts_with("//") || is_doc_line(lang, line))
        .filter(|line| !is_directive(line))
        .collect();
    if lines.is_empty() || is_note(&lines) {
        return None;
    }
    match part {
        Part::Sentence => first_sentence(&lines),
        Part::All if is_long => all_of(uncomment_block(lang, &lines)),
        Part::All => all_of(lines.iter().map(|line| uncomment(line)).collect()),
    }
}

/// Removes the marker of a comment that ends with the line, and the space that
/// usually follows. Go has a tab there instead if the line is code.
fn uncomment(line: &str) -> &str {
    let line = line.trim();
    let text = if let Some(text) = line.strip_prefix("//") {
        text.strip_prefix(['/', '!']).unwrap_or(text)
    } else if line.starts_with('#') {
        let text = line.trim_start_matches('#');
        text.strip_prefix(':').unwrap_or(text)
    } else {
        let text = line.trim_start_matches('-');
        text.strip_prefix(" |").unwrap_or(text)
    };
    text.strip_prefix(' ').unwrap_or(text)
}

/// Removes what surrounds a comment of several lines, and any stars that its
/// lines start with.
fn uncomment_block<'a>(lang: SupportLang, block: &[&'a str]) -> Vec<&'a str> {
    let (opening, closing) = delimiters(lang).unwrap_or_default();
    let mut lines = block.to_vec();
    if let Some(last) = lines.last_mut() {
        let end = last.rfind(closing).unwrap_or(last.len());
        *last = last[..end].trim_end_matches('*');
    }
    if let Some(first) = lines.first_mut() {
        let text = first.trim_start();
        let text = text.strip_prefix(opening).unwrap_or(text);
        *first = text.trim_start_matches(['*', '!', '|', '-']).trim();
    }
    let rest = lines.get(1..).unwrap_or_default();
    let mut filled = rest.iter().filter(|line| !line.trim().is_empty());
    if filled.all(|line| line.trim_start().starts_with('*')) {
        for line in lines.iter_mut().skip(1) {
            let text = line.trim_start();
            let text = text.strip_prefix('*').unwrap_or(text);
            *line = text.strip_prefix(' ').unwrap_or(text);
        }
    }
    let indent = common_indent(&lines[1..]);
    for line in lines.iter_mut().skip(1) {
        *line = line.get(indent..).unwrap_or_default();
    }
    lines
}

fn common_indent(lines: &[&str]) -> usize {
    let filled = lines.iter().filter(|line| !line.trim().is_empty());
    filled
        .map(|line| line.len() - line.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0)
}

/// Puts the lines of a text together, which keep their layout.
fn all_of(mut lines: Vec<&str>) -> Option<String> {
    let is_rule = |line: &&str| line.chars().all(|c| " \t-=*/#~_".contains(c));
    lines.retain(|line| !matches!(line.trim(), "<summary>" | "</summary>"));
    let start = lines.iter().position(|line| !is_rule(line))?;
    let end = lines.iter().rposition(|line| !is_rule(line))?;
    let lines = &lines[start..=end];
    // The first line of a block has been stripped of its indentation already.
    let indent = common_indent(lines);
    let lines: Vec<_> = lines
        .iter()
        .map(|line| line.get(indent..).unwrap_or_default().trim_end())
        .collect();
    let text = lines.join("\n");
    let text = text.replace("<summary>", "").replace("</summary>", "");
    text.contains(|c: char| c.is_alphabetic()).then_some(text)
}

/// The documentation of a file as a whole, from the comment at its top.
pub fn of_file(lang: SupportLang, source: &str, part: Part) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at].trim();
        if line.is_empty()
            || line.starts_with("#!")
            || line.starts_with("<?php")
            || line.starts_with("{-#")
            || line.starts_with("# frozen_string_literal")
            || line.starts_with("# -*-")
        {
            at += 1;
            continue;
        }
        if lang == SupportLang::Elixir && line.starts_with("defmodule ") {
            return moduledoc_in(&lines[at..], part);
        }
        if lang == SupportLang::Python && starts_docstring(line) {
            return docstring(&lines[at..], part);
        }
        let length = comment_at_start(lang, &lines[at..]);
        if length == 0 {
            return None;
        }
        let block = &lines[at..at + length];
        at += length;
        // Rust and Zig tell the two apart, so that this documents what follows.
        if matches!(lang, SupportLang::Rust | SupportLang::Zig)
            && !line.starts_with("//!")
            && !line.starts_with("/*!")
        {
            continue;
        }
        // Rust and Zig have a place of their own for such things.
        let is_legal = !line.starts_with("//!")
            && block.iter().any(|line| {
                let line = line.to_ascii_lowercase();
                ["copyright", "license", "spdx", "eslint", "generated"]
                    .iter()
                    .any(|word| line.contains(word))
            });
        if !is_legal && let Some(doc) = excerpt(lang, block, part) {
            return Some(doc);
        }
    }
    None
}

/// How many files to try for a description of the directory they are in.
const MAX_TRIES: usize = 8;

/// The documentation of a directory, from the file most likely to have it.
pub fn of_dir(dir: &Path, part: Part) -> Option<String> {
    let name = dir.file_name()?.to_string_lossy().replace('-', "_");
    let mut files: Vec<(usize, PathBuf)> = Vec::new();
    for (dir, is_source) in [(dir.to_owned(), false), (dir.join("src"), true)] {
        for file in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = file.path();
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let rank = match stem.to_ascii_lowercase().as_str() {
                "lib" | "mod" | "__init__" | "doc" | "index" | "package-info" => 0,
                "main" => 1,
                _ if *stem == *name => 1,
                "readme" if !is_source => 2,
                _ if is_source => continue,
                stem if stem.contains("test") => 4,
                _ => 3,
            };
            files.push((rank, path));
        }
    }
    files.retain(|(_, path)| SupportLang::from_path(path).is_some());
    files.sort();
    files.iter().take(MAX_TRIES).find_map(|(_, path)| {
        let lang = SupportLang::from_path(path)?;
        let source = fs::read(path).ok()?;
        let source = String::from_utf8_lossy(&source);
        if lang == SupportLang::Markdown {
            of_readme(&source)
        } else {
            of_file(lang, &source, part)
        }
    })
}

/// The first sentence of prose, after headings, badges and the like.
fn of_readme(source: &str) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let is_prose = |line: &&str| line.trim_start().starts_with(|c: char| c.is_alphanumeric());
    let start = lines.iter().position(is_prose)?;
    first_sentence(&lines[start..])
}

fn is_comment(lang: SupportLang, line: &str) -> bool {
    let line = line.trim_start();
    markers(lang).iter().any(|m| line.starts_with(m)) && !line.starts_with("#[")
}

/// How many of the first lines are a single comment.
fn comment_at_start(lang: SupportLang, lines: &[&str]) -> usize {
    let first = lines[0].trim_start();
    if let Some((opening, closing)) = delimiters(lang)
        && first.starts_with(opening)
    {
        let end = lines.iter().position(|line| line.contains(closing));
        return end.map_or(lines.len(), |end| end + 1);
    }
    lines
        .iter()
        .take_while(|line| is_comment(lang, line))
        .count()
}

/// The comment that `lines` end with.
fn comment_at_end<'a>(lang: SupportLang, lines: &'a [&'a str]) -> Option<&'a [&'a str]> {
    let last = lines.last()?.trim();
    if let Some((opening, closing)) = delimiters(lang)
        && last.ends_with(closing)
        && !is_comment(lang, last)
    {
        let start = lines
            .iter()
            .rposition(|line| line.trim_start().starts_with(opening))?;
        let block = &lines[start..];
        // It may also be a remark at the end of a line of code, in which case
        // this is some other comment.
        let is_one = block[..block.len() - 1]
            .iter()
            .all(|line| !line.contains(closing));
        return is_one.then_some(block);
    }
    let count = lines
        .iter()
        .rev()
        .take_while(|line| is_comment(lang, line))
        .count();
    (count > 0).then(|| &lines[lines.len() - count..])
}

/// The `@doc` above a function in Elixir, which there is code.
fn elixir_doc(above: &[&str], part: Part) -> Option<String> {
    let mut end = above.len();
    while end > 0 {
        let line = above[end - 1].trim();
        if line == "\"\"\"" {
            let start = above[..end - 1]
                .iter()
                .rposition(|l| l.contains("\"\"\""))?;
            let is_doc = above[start].trim_start().starts_with("@doc ");
            if is_doc || !above[start].trim_start().starts_with('@') {
                return is_doc.then(|| heredoc(&above[start..end], part)).flatten();
            }
            end = start;
            continue;
        }
        if line.starts_with("@doc ") {
            return heredoc(&above[end - 1..end], part);
        }
        if line.is_empty() || line == "end" || line.starts_with("def") {
            return None;
        }
        end -= 1;
    }
    None
}

/// The `@moduledoc` of a module in Elixir.
fn moduledoc_in(lines: &[&str], part: Part) -> Option<String> {
    let first = lines[1..].iter().position(|line| !line.trim().is_empty())?;
    let lines = &lines[1 + first..];
    let is_doc = lines[0].trim_start().starts_with("@moduledoc ");
    is_doc.then(|| heredoc(lines, part)).flatten()
}

/// The text of `@doc "text"`, where `lines` start with that.
fn heredoc(lines: &[&str], part: Part) -> Option<String> {
    let (_, text) = lines[0].split_once('"')?;
    let Some(rest) = text.strip_prefix("\"\"") else {
        return first_sentence(&[text.trim_end().trim_end_matches('"')]);
    };
    if !rest.trim().is_empty() {
        return None;
    }
    let end = lines[1..].iter().position(|l| l.trim() == "\"\"\"")?;
    prose(&lines[1..=end], part)
}

/// Text that is not in a comment.
fn prose(lines: &[&str], part: Part) -> Option<String> {
    match part {
        Part::Sentence => first_sentence(lines),
        Part::All => all_of(lines.to_vec()),
    }
}

fn starts_docstring(line: &str) -> bool {
    let line = line.trim_start_matches(['r', 'R', 'u', 'U']);
    line.starts_with("\"\"\"") || line.starts_with("'''")
}

/// The docstring of a definition, whose signature may take up several lines.
fn docstring_in(lines: &[&str], part: Part) -> Option<String> {
    let mut depth = 0i32;
    for (i, line) in lines.iter().enumerate() {
        depth += line.matches(['(', '[', '{']).count() as i32;
        depth -= line.matches([')', ']', '}']).count() as i32;
        let code = line.split(" #").next().unwrap_or(line).trim_end();
        if depth <= 0 && code.ends_with(':') {
            let body = &lines[i + 1..];
            let first = body.iter().position(|line| !line.trim().is_empty())?;
            return docstring(&body[first..], part);
        }
    }
    None
}

/// The text of the docstring that `lines` start with.
fn docstring(lines: &[&str], part: Part) -> Option<String> {
    if !starts_docstring(lines.first()?.trim()) {
        return None;
    }
    let text = lines.join("\n");
    let text = text.trim_start().trim_start_matches(['r', 'R', 'u', 'U']);
    let (quote, text) = text.split_at(3);
    let text = &text[..text.find(quote)?];
    let mut lines: Vec<&str> = text.trim().lines().collect();
    // Only the first line is not indented.
    let indent = common_indent(lines.get(1..).unwrap_or_default());
    for line in lines.iter_mut().skip(1) {
        *line = line.get(indent..).unwrap_or_default();
    }
    prose(&lines, part)
}

/// The first sentence, or the first paragraph if that is shorter, without
/// comment markers.
fn first_sentence(lines: &[&str]) -> Option<String> {
    let mut text = String::new();
    for line in lines {
        let line = line
            .trim()
            .trim_end_matches("*/")
            .trim_start_matches(['/', '*', '#', '!', '-', '|', ';', ' '])
            .replace("<summary>", "")
            .replace("</summary>", "");
        let line = line.trim();
        // Tags such as `@param` come after the description.
        if line.is_empty() || line.starts_with(['@', '\\']) {
            if text.is_empty() {
                continue;
            }
            break;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(line);
        if let Some(end) = text.find(". ") {
            text.truncate(end + 1);
            break;
        }
    }
    if !text.contains(|c: char| c.is_alphabetic()) {
        return None;
    }
    if text.chars().count() > MAX_LENGTH {
        text = text.chars().take(MAX_LENGTH).collect();
        let end = text.rfind(' ').unwrap_or(text.len());
        text.truncate(end);
        text.push('…');
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_described_by_their_first_real_comment() {
        for (lang, source, expected) in [
            (
                SupportLang::Go,
                "// Copyright X. All rights reserved.\n\n//go:build js\n\n// HTTP server. More.\n\npackage x\n",
                Some("HTTP server."),
            ),
            (SupportLang::Go, "// TODO: split\n\npackage x\n", None),
            (
                SupportLang::Rust,
                "/*!\nWalks\ndirectories.\n\nMore.\n*/\nfn a() {}\n",
                Some("Walks directories."),
            ),
            (SupportLang::Rust, "/// Of a.\nfn a() {}\n", None),
            (
                SupportLang::Python,
                "#!/usr/bin/env python\n\"\"\"Runs it.\"\"\"\n",
                Some("Runs it."),
            ),
        ] {
            assert_eq!(
                of_file(lang, source, Part::Sentence).as_deref(),
                expected,
                "{source}"
            );
        }
    }
}
