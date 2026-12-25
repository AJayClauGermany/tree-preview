//! Looks inside files and extracts their higher-level structure.
//!
//! Files are parsed with the tree-sitter grammars bundled by ast-grep. For
//! programming languages, [`code`] picks out the definitions; for markup,
//! [`headings`] does the same with headings. The result is a tree of
//! [`Symbol`]s which is then reduced to what the options ask for.

mod code;
mod headings;

use std::collections::HashMap;
use std::fs;
use std::ops::Range;
use std::path::Path;

use ast_grep_core::Pattern;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::{LanguageExt, SupportLang};
use rayon::prelude::*;
use regex::{Regex, RegexBuilder};

use crate::entry::{Entry, FileType};

type Node<'t> = ast_grep_core::Node<'t, StrDoc<SupportLang>>;

/// Languages with outline rules, by the names `--lang` takes.
const LANGS: &[(&[&str], &[SupportLang])] = &[
    (&["c"], &[SupportLang::C]),
    (&["cpp", "c++", "cc", "cxx"], &[SupportLang::Cpp]),
    (&["go", "golang"], &[SupportLang::Go]),
    (&["html"], &[SupportLang::Html]),
    (&["java"], &[SupportLang::Java]),
    (&["javascript", "js", "jsx"], &[SupportLang::JavaScript]),
    (&["markdown", "md"], &[SupportLang::Markdown]),
    (&["python", "py"], &[SupportLang::Python]),
    (&["rust", "rs"], &[SupportLang::Rust]),
    (
        &["typescript", "ts", "tsx"],
        &[SupportLang::TypeScript, SupportLang::Tsx],
    ),
];

pub const LANG_NAMES: &[&str] = &[
    "c",
    "cpp",
    "go",
    "html",
    "java",
    "javascript",
    "markdown",
    "python",
    "rust",
    "typescript",
];

pub fn parse_lang(name: &str) -> Option<&'static [SupportLang]> {
    LANGS
        .iter()
        .find(|(names, _)| names.iter().any(|n| n.eq_ignore_ascii_case(name)))
        .map(|(_, langs)| *langs)
}

fn is_markup(lang: SupportLang) -> bool {
    matches!(lang, SupportLang::Html | SupportLang::Markdown)
}

macro_rules! kinds {
    ($($variant:ident: $name:literal $(| $alias:literal)*,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Kind {
            $($variant,)*
            /// A match of `--ast` that is not itself a symbol.
            Match,
        }

        impl Kind {
            pub fn name(self) -> &'static str {
                match self {
                    $(Kind::$variant => $name,)*
                    Kind::Match => "match",
                }
            }

            /// The names that [`Kind::parse`] accepts, without aliases.
            pub fn names() -> Vec<&'static str> {
                vec![$($name),*]
            }

            pub fn parse(name: &str) -> Option<Kind> {
                match name.to_ascii_lowercase().as_str() {
                    $($name $(| $alias)* => Some(Kind::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

kinds! {
    Function: "function" | "fn" | "func" | "def",
    Method: "method",
    Class: "class",
    Struct: "struct",
    Union: "union",
    Enum: "enum",
    Interface: "interface",
    Trait: "trait",
    Impl: "impl",
    Module: "module" | "mod" | "namespace",
    Type: "type",
    Const: "const",
    Var: "var" | "let" | "static",
    Macro: "macro",
    Heading: "heading",
    Field: "field" | "property",
    Variant: "variant",
    Import: "import" | "use" | "include",
}

impl Kind {
    /// Kinds that are too numerous to show unless asked for.
    fn is_detail(self) -> bool {
        matches!(self, Kind::Field | Kind::Variant | Kind::Import)
    }

    /// Whether `--kind wanted` selects symbols of this kind.
    fn satisfies(self, wanted: Kind) -> bool {
        self == wanted || self == Kind::Method && wanted == Kind::Function
    }
}

#[derive(Debug)]
pub struct Symbol {
    pub kind: Kind,
    pub name: String,
    /// The definition without its body, on one line.
    pub signature: String,
    /// First and last line, counted from 1.
    pub lines: (usize, usize),
    pub children: Vec<Symbol>,
    /// Everything that belongs to the symbol, for placing `--ast` matches.
    extent: Range<usize>,
    /// The syntax node that defines the symbol.
    node: Range<usize>,
    /// Whether `--ast` matched the definition itself.
    matched: bool,
}

impl Symbol {
    /// The number of symbols in this subtree, including itself.
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(Symbol::count).sum::<usize>()
    }
}

#[derive(Debug, Default)]
pub struct OutlineOptions {
    pub kinds: Vec<Kind>,
    pub langs: Vec<SupportLang>,
    pub symbol: Option<String>,
    pub ast: Option<String>,
    pub detail: bool,
    pub depth: Option<usize>,
    pub hide_lines: bool,
}

/// [`OutlineOptions`] made ready for use.
pub struct Outliner<'o> {
    opts: &'o OutlineOptions,
    symbol: Option<Regex>,
    /// The `--ast` pattern as parsed by each language that can make sense of it.
    ast: Option<HashMap<SupportLang, Pattern>>,
}

impl<'o> Outliner<'o> {
    pub fn new(opts: &'o OutlineOptions, ignore_case: bool) -> Result<Self, String> {
        let symbol = match &opts.symbol {
            Some(pattern) => Some(
                RegexBuilder::new(pattern)
                    .case_insensitive(ignore_case)
                    .build()
                    .map_err(|err| format!("Invalid --symbol: {err}"))?,
            ),
            None => None,
        };
        let ast = match &opts.ast {
            Some(pattern) => Some(compile_pattern(pattern, &opts.langs)?),
            None => None,
        };
        Ok(Outliner { opts, symbol, ast })
    }

    /// Whether files without matching symbols should be left out.
    fn is_search(&self) -> bool {
        !self.opts.kinds.is_empty() || self.symbol.is_some() || self.ast.is_some()
    }

    /// Outlines all files below `roots`, dropping the ones that the options
    /// rule out. Returns whether every file could be read.
    pub fn run(&self, roots: &mut [Entry]) -> bool {
        let mut files = Vec::new();
        for root in roots.iter_mut() {
            collect_files(root, &mut files);
        }
        let ok = files
            .into_par_iter()
            .map(|entry| self.outline_entry(entry))
            // Not `all`, which would stop at the first failure.
            .reduce(|| true, |a, b| a && b);

        if self.is_search() || !self.opts.langs.is_empty() {
            for root in roots {
                self.drop_unmatched(root);
            }
        }
        ok
    }

    fn outline_entry(&self, entry: &mut Entry) -> bool {
        let Some(lang) = self.language(&entry.path) else {
            return true;
        };
        match fs::read(&entry.path) {
            Ok(source) => {
                entry.symbols = self.outline(lang, &String::from_utf8_lossy(&source));
                true
            }
            Err(err) => {
                eprintln!("tree-preview: {}: {err}", entry.path.display());
                false
            }
        }
    }

    /// The language to parse a file as, if it is one we are interested in.
    fn language(&self, path: &Path) -> Option<SupportLang> {
        use ast_grep_language::Language;

        let lang = SupportLang::from_path(path)?;
        if !LANGS.iter().any(|(_, langs)| langs.contains(&lang)) {
            return None;
        }
        // Headers may be either; the C++ grammar copes with both.
        let is_header = path.extension().is_some_and(|ext| ext == "h");
        let wanted = &self.opts.langs;
        let is_wanted = wanted.is_empty()
            || wanted.contains(&lang)
            || is_header && wanted.iter().any(|l| matches!(l, SupportLang::Cpp));
        is_wanted.then_some(if is_header { SupportLang::Cpp } else { lang })
    }

    fn drop_unmatched(&self, entry: &mut Entry) {
        entry.children.retain_mut(|child| {
            self.drop_unmatched(child);
            if self.is_search() {
                !child.symbols.is_empty() || !child.children.is_empty()
            } else {
                !child.children.is_empty()
                    || child.file_type == FileType::File && self.language(&child.path).is_some()
            }
        });
    }

    /// Extracts the symbols of one source file.
    pub fn outline(&self, lang: SupportLang, source: &str) -> Vec<Symbol> {
        let tree = lang.ast_grep(source);
        let root = tree.root();
        let mut symbols = if is_markup(lang) {
            headings::extract(lang, &root, source)
        } else {
            code::extract(lang, &root, source)
        };
        if let Some(pattern) = self.ast.as_ref().and_then(|ast| ast.get(&lang)) {
            for found in root.find_all(pattern) {
                add_match(&mut symbols, &found);
            }
        }
        self.filter(
            &mut symbols,
            self.symbol.is_none(),
            self.opts.kinds.is_empty(),
        );
        if let Some(depth) = self.opts.depth {
            truncate(&mut symbols, depth);
        }
        symbols
    }

    /// Keeps the symbols that satisfy the options, and their ancestors.
    ///
    /// `in_named` and `in_kind` tell whether an ancestor already satisfied
    /// `--symbol` and `--kind`, or the option was not given.
    fn filter(&self, symbols: &mut Vec<Symbol>, in_named: bool, in_kind: bool) {
        symbols.retain_mut(|s| {
            // Matches have no name or kind of their own; the symbols they are
            // in count instead.
            let is_match = s.kind == Kind::Match;
            let named = in_named
                || !is_match && self.symbol.as_ref().is_some_and(|re| re.is_match(&s.name));
            let wanted = self.opts.kinds.iter().any(|&k| s.kind.satisfies(k));
            self.filter(&mut s.children, named, in_kind || wanted);

            let kind_ok = if is_match {
                in_kind
            } else if self.opts.kinds.is_empty() {
                // Whatever was searched for is shown, even if it is a detail.
                !s.kind.is_detail() || self.opts.detail || s.matched
            } else {
                wanted
            };
            let ast_ok = self.ast.is_none() || is_match || s.matched;
            named && kind_ok && ast_ok || !s.children.is_empty()
        });
    }
}

fn collect_files<'e>(entry: &'e mut Entry, files: &mut Vec<&'e mut Entry>) {
    // Links are left alone, since their target is usually outlined already. A
    // root is the exception: it was asked for by name.
    let is_root_link =
        entry.file_type == FileType::Link && entry.link.is_none() && entry.path.is_file();
    if entry.file_type == FileType::File || is_root_link {
        files.push(entry);
    } else {
        for child in &mut entry.children {
            collect_files(child, files);
        }
    }
}

fn compile_pattern(
    pattern: &str,
    langs: &[SupportLang],
) -> Result<HashMap<SupportLang, Pattern>, String> {
    let mut compiled = HashMap::new();
    let mut last_error = None;
    for &lang in LANGS.iter().flat_map(|(_, langs)| *langs) {
        // Any text at all is valid markup, so it has to be asked for.
        let wanted = if langs.is_empty() {
            !is_markup(lang)
        } else {
            langs.contains(&lang)
        };
        if !wanted {
            continue;
        }
        match Pattern::try_new(pattern, lang) {
            Ok(p) if !p.has_error() => {
                compiled.insert(lang, p);
            }
            Ok(_) => {}
            Err(err) => last_error = Some(err.to_string()),
        }
    }
    if compiled.is_empty() {
        return Err(format!(
            "Invalid --ast pattern `{pattern}': {}",
            last_error.as_deref().unwrap_or("it is not valid syntax")
        ));
    }
    Ok(compiled)
}

/// Files a match under the innermost symbol that contains it, or marks the
/// symbols that it is a match of.
fn add_match(symbols: &mut Vec<Symbol>, found: &Node) {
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
    let container = symbols
        .iter_mut()
        .find(|s| s.kind != Kind::Match && contains(&s.extent, &range));
    match container {
        Some(symbol) => add_match(&mut symbol.children, found),
        None => {
            let text = found.text();
            let mut lines = text.trim().lines();
            let mut signature = lines.next().unwrap_or_default().trim_end().to_owned();
            if lines.next().is_some() {
                signature.push_str(" …");
            }
            let symbol = Symbol {
                kind: Kind::Match,
                name: String::new(),
                signature,
                lines: (found.start_pos().line() + 1, last_line(found)),
                children: Vec::new(),
                extent: range.clone(),
                node: range,
                matched: true,
            };
            // Keep source order among the symbols around it.
            let at = symbols.partition_point(|s| s.extent.start <= symbol.extent.start);
            symbols.insert(at, symbol);
        }
    }
}

/// The last line a node has text on, counted from 1.
fn last_line(node: &Node) -> usize {
    let (line, column) = node.end_pos().byte_point();
    // Nodes that include their newline end at the start of the next line.
    if column == 0 && line > node.start_pos().line() {
        line
    } else {
        line + 1
    }
}

fn truncate(symbols: &mut [Symbol], depth: usize) {
    for symbol in symbols {
        if depth <= 1 {
            symbol.children.clear();
        } else {
            truncate(&mut symbol.children, depth - 1);
        }
    }
}
