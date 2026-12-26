//! The first sentence of documentation comments, for `--doc`.
//!
//! This works on lines of text rather than on syntax, since what documents what
//! is a matter of layout in nearly every language.

use std::fs;
use std::path::{Path, PathBuf};

use ast_grep_language::{Language, SupportLang};

use super::Symbol;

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

pub fn of_symbol(lang: SupportLang, lines: &[&str], symbol: &Symbol) -> Option<String> {
    let (start, end) = symbol.lines;
    if lang == SupportLang::Python
        && let Some(doc) = docstring_in(lines.get(start - 1..end)?)
    {
        return Some(doc);
    }
    let mut above = lines.get(..start - 1)?;
    // Attributes and decorators go between a definition and its documentation.
    while let Some((line, rest)) = above.split_last()
        && line.trim_start().starts_with(['@', '[']) | line.trim_start().starts_with("#[")
    {
        above = rest;
    }
    let block = comment_at_end(lang, above)?;
    first_sentence(block)
}

/// The documentation of a file as a whole, from the comment at its top.
pub fn of_file(lang: SupportLang, source: &str) -> Option<String> {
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
        if lang == SupportLang::Python && starts_docstring(line) {
            return docstring(&lines[at..]);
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
        let text = line.trim_start_matches(['/', '#', '-', ' ']);
        let is_note = ["go:", "+build", "TODO", "FIXME", "XXX"]
            .iter()
            .any(|start| text.starts_with(start));
        let is_legal = block.iter().any(|line| {
            let line = line.to_ascii_lowercase();
            ["copyright", "license", "spdx", "eslint", "generated"]
                .iter()
                .any(|word| line.contains(word))
        });
        if !is_legal
            && !is_note
            && let Some(doc) = first_sentence(block)
        {
            return Some(doc);
        }
    }
    None
}

/// How many files to try for a description of the directory they are in.
const MAX_TRIES: usize = 8;

/// The documentation of a directory, from the file most likely to have it.
pub fn of_dir(dir: &Path) -> Option<String> {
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
            of_file(lang, &source)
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
    if !markers(lang).contains(&"#") && first.starts_with("/*") {
        let end = lines.iter().position(|line| line.contains("*/"));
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
    let start = if last.ends_with("*/") && markers(lang) != ["#"] {
        lines
            .iter()
            .rposition(|line| line.trim_start().starts_with("/*"))?
    } else {
        let count = lines
            .iter()
            .rev()
            .take_while(|line| is_comment(lang, line))
            .count();
        lines.len() - count
    };
    (start < lines.len()).then(|| &lines[start..])
}

fn starts_docstring(line: &str) -> bool {
    let line = line.trim_start_matches(['r', 'R', 'u', 'U']);
    line.starts_with("\"\"\"") || line.starts_with("'''")
}

/// The docstring of a definition, whose signature may take up several lines.
fn docstring_in(lines: &[&str]) -> Option<String> {
    let mut depth = 0i32;
    for (i, line) in lines.iter().enumerate() {
        depth += line.matches(['(', '[', '{']).count() as i32;
        depth -= line.matches([')', ']', '}']).count() as i32;
        let code = line.split(" #").next().unwrap_or(line).trim_end();
        if depth <= 0 && code.ends_with(':') {
            let body = &lines[i + 1..];
            let first = body.iter().position(|line| !line.trim().is_empty())?;
            return docstring(&body[first..]);
        }
    }
    None
}

/// The first sentence of the docstring that `lines` start with.
fn docstring(lines: &[&str]) -> Option<String> {
    if !starts_docstring(lines.first()?.trim()) {
        return None;
    }
    let text = lines.join("\n");
    let text = text.trim_start().trim_start_matches(['r', 'R', 'u', 'U']);
    let (quote, text) = text.split_at(3);
    let text = &text[..text.find(quote)?];
    first_sentence(&text.trim().lines().collect::<Vec<_>>())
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
            assert_eq!(of_file(lang, source).as_deref(), expected, "{source}");
        }
    }
}
