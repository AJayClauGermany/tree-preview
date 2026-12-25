//! Looks inside files and extracts their higher-level structure.
//!
//! Files are parsed with the tree-sitter grammars bundled by ast-grep. For
//! programming languages, [`code`] picks out the definitions; for markup,
//! [`headings`] does the same with headings. The result is a tree of
//! [`Symbol`]s which is then reduced to what the options ask for.

mod code;
mod docs;
mod headings;
mod languages;
mod search;

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::ops::Range;
use std::path::Path;

use ast_grep_core::Pattern;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::{Language, LanguageExt, SupportLang};
use rayon::prelude::*;
use regex::{Regex, RegexBuilder};

use crate::entry::{Entry, FileType};

type Node<'t> = ast_grep_core::Node<'t, StrDoc<SupportLang>>;

/// Languages with outline rules, by the names `--lang` takes.
const LANGS: &[(&[&str], &[SupportLang])] = &[
    (&["bash", "sh", "shell", "zsh"], &[SupportLang::Bash]),
    (&["c"], &[SupportLang::C]),
    (&["cpp", "c++", "cc", "cxx"], &[SupportLang::Cpp]),
    (&["csharp", "cs", "c#"], &[SupportLang::CSharp]),
    (&["css"], &[SupportLang::Css]),
    (&["dart"], &[SupportLang::Dart]),
    (&["elixir", "ex", "exs"], &[SupportLang::Elixir]),
    (&["go", "golang"], &[SupportLang::Go]),
    (&["haskell", "hs"], &[SupportLang::Haskell]),
    (&["hcl", "terraform", "tf"], &[SupportLang::Hcl]),
    (&["html"], &[SupportLang::Html]),
    (&["java"], &[SupportLang::Java]),
    (&["javascript", "js", "jsx"], &[SupportLang::JavaScript]),
    (&["json"], &[SupportLang::Json]),
    (&["kotlin", "kt"], &[SupportLang::Kotlin]),
    (&["lua"], &[SupportLang::Lua]),
    (&["markdown", "md"], &[SupportLang::Markdown]),
    (&["nix"], &[SupportLang::Nix]),
    (&["php"], &[SupportLang::Php]),
    (&["python", "py"], &[SupportLang::Python]),
    (&["ruby", "rb"], &[SupportLang::Ruby]),
    (&["rust", "rs"], &[SupportLang::Rust]),
    (&["scala"], &[SupportLang::Scala]),
    (&["solidity", "sol"], &[SupportLang::Solidity]),
    (&["swift"], &[SupportLang::Swift]),
    (
        &["typescript", "ts", "tsx"],
        &[SupportLang::TypeScript, SupportLang::Tsx],
    ),
    (&["yaml", "yml"], &[SupportLang::Yaml]),
    (&["zig"], &[SupportLang::Zig]),
];

/// The names that [`parse_lang`] accepts, without aliases.
pub fn lang_names() -> Vec<&'static str> {
    LANGS.iter().map(|(names, _)| names[0]).collect()
}

pub fn parse_lang(name: &str) -> Option<&'static [SupportLang]> {
    LANGS
        .iter()
        .find(|(names, _)| names.iter().any(|n| n.eq_ignore_ascii_case(name)))
        .map(|(_, langs)| *langs)
}

fn is_markup(lang: SupportLang) -> bool {
    matches!(lang, SupportLang::Html | SupportLang::Markdown)
}

/// Whether nearly any text is valid syntax, so that `--ast` patterns meant for
/// other languages would match by accident.
fn is_permissive(lang: SupportLang) -> bool {
    is_markup(lang)
        || matches!(
            lang,
            SupportLang::Css | SupportLang::Json | SupportLang::Yaml
        )
}

/// Recognises scripts without an extension by their first line.
fn lang_of_shebang(source: &[u8]) -> Option<SupportLang> {
    let line = source.strip_prefix(b"#!")?.split(|&b| b == b'\n').next()?;
    let line = std::str::from_utf8(line).ok()?;
    let mut words = line
        .split_whitespace()
        .map(|word| word.rsplit('/').next().unwrap_or(word))
        // `env` may be given options and variables before the program.
        .skip_while(|word| *word == "env" || word.starts_with('-') || word.contains('='));
    let program = words.next()?;
    match program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.') {
        "sh" | "bash" | "zsh" | "ksh" | "dash" => Some(SupportLang::Bash),
        "python" => Some(SupportLang::Python),
        "node" | "bun" => Some(SupportLang::JavaScript),
        "deno" | "ts-node" | "tsx" => Some(SupportLang::TypeScript),
        "ruby" => Some(SupportLang::Ruby),
        "php" => Some(SupportLang::Php),
        "lua" | "luajit" => Some(SupportLang::Lua),
        "elixir" => Some(SupportLang::Elixir),
        _ => None,
    }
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
    Block: "block",
    Key: "key",
    Rule: "rule",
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
    /// Only listed for what is inside it; not itself what was asked for.
    pub context: bool,
    /// The first sentence of the documentation, with `--doc`.
    pub doc: Option<String>,
    /// The source code, line by line, with `--body`.
    pub body: Option<Vec<String>>,
    /// The type that a method belongs to, where it is not defined inside it.
    owner: Option<String>,
    /// Too numerous to show unless asked for.
    is_detail: bool,
    /// Everything that belongs to the symbol, for placing matches.
    extent: Range<usize>,
    /// The syntax node that defines the symbol.
    node: Range<usize>,
    /// Whether `--ast` or `--refs` matched the definition itself.
    matched: bool,
}

impl Symbol {
    /// The name, below that of the type it belongs to if known.
    pub fn full_name(&self) -> String {
        match &self.owner {
            Some(owner) if !self.name.contains(['.', ':']) => format!("{owner}.{}", self.name),
            _ => self.name.clone(),
        }
    }

    /// The number of symbols in this subtree that were asked for.
    pub fn count(&self) -> usize {
        usize::from(!self.context) + self.children.iter().map(Symbol::count).sum::<usize>()
    }
}

/// What `--summary` says about a file.
#[derive(Debug)]
pub struct Summary {
    pub lines: usize,
    /// Names of what is defined at the top level, most telling first.
    pub names: Vec<String>,
}

#[derive(Debug, Default)]
pub struct OutlineOptions {
    pub kinds: Vec<Kind>,
    pub langs: Vec<SupportLang>,
    pub symbol: Option<String>,
    pub signature: Option<String>,
    pub ast: Option<String>,
    pub refs: Vec<String>,
    pub detail: bool,
    pub depth: Option<usize>,
    pub hide_lines: bool,
    pub doc: bool,
    pub body: bool,
    pub summary: bool,
    pub flat: bool,
}

impl OutlineOptions {
    /// Whether files without matching symbols should be left out.
    pub fn is_search(&self) -> bool {
        !self.kinds.is_empty()
            || self.symbol.is_some()
            || self.signature.is_some()
            || self.finds_uses()
    }

    /// Whether to look for places in the code rather than for definitions.
    fn finds_uses(&self) -> bool {
        self.ast.is_some() || !self.refs.is_empty()
    }
}

/// How a run of the [`Outliner`] went.
pub struct Outcome {
    /// Whether every file could be read.
    pub ok: bool,
    /// How many files were parsed.
    pub searched: usize,
}

/// [`OutlineOptions`] made ready for use.
pub struct Outliner<'o> {
    opts: &'o OutlineOptions,
    symbol: Option<Regex>,
    signature: Option<Regex>,
    /// The `--ast` pattern as parsed by each language that can make sense of it.
    ast: Option<HashMap<SupportLang, Vec<Pattern>>>,
}

impl<'o> Outliner<'o> {
    pub fn new(opts: &'o OutlineOptions, ignore_case: bool) -> Result<Self, String> {
        if opts.body && !opts.is_search() {
            return Err(
                "--body needs --symbol, --kind, --signature or --ast to say what to print".into(),
            );
        }
        if opts.summary && (opts.is_search() || opts.flat) {
            return Err("--summary cannot be combined with --flat or a search".into());
        }
        let regex = |option: &str, pattern: &Option<String>| match pattern {
            Some(pattern) => RegexBuilder::new(pattern)
                .case_insensitive(ignore_case)
                .build()
                .map(Some)
                .map_err(|err| format!("Invalid --{option}: {err}")),
            None => Ok(None),
        };
        let ast = match &opts.ast {
            Some(pattern) => Some(search::compile(pattern, &opts.langs)?),
            None => None,
        };
        Ok(Outliner {
            opts,
            symbol: regex("symbol", &opts.symbol)?,
            signature: regex("signature", &opts.signature)?,
            ast,
        })
    }

    /// Outlines all files below `roots`, dropping the ones that the options
    /// rule out.
    pub fn run(&self, roots: &mut Vec<Entry>) -> Outcome {
        let mut files = Vec::new();
        for root in roots.iter_mut() {
            collect_files(root, &mut files);
        }
        let outcome = files
            .into_par_iter()
            .map(|entry| self.outline_entry(entry))
            .reduce(
                || Outcome {
                    ok: true,
                    searched: 0,
                },
                |a, b| Outcome {
                    ok: a.ok && b.ok,
                    searched: a.searched + b.searched,
                },
            );

        if self.opts.is_search() || !self.opts.langs.is_empty() {
            for root in roots.iter_mut() {
                self.drop_unmatched(root);
            }
            // Of several arguments, only show the ones with something in them.
            let is_empty = |root: &Entry| {
                root.error.is_none() && root.symbols.is_empty() && root.children.is_empty()
            };
            if self.opts.is_search() && !roots.iter().all(is_empty) {
                roots.retain(|root| !is_empty(root));
            }
        }
        outcome
    }

    fn outline_entry(&self, entry: &mut Entry) -> Outcome {
        let mut outcome = Outcome {
            ok: true,
            searched: 0,
        };
        let by_name = SupportLang::from_path(&entry.path);
        if by_name.is_some_and(|lang| !self.is_wanted(lang, &entry.path))
            || by_name.is_none() && entry.path.extension().is_some()
        {
            return outcome;
        }
        let source = match by_name {
            Some(_) => fs::read(&entry.path),
            // Do not read all of what may be a large binary file.
            None => read_script(&entry.path),
        };
        match source {
            Ok(source) => {
                let Some(lang) = by_name.or_else(|| lang_of_shebang(&source)) else {
                    return outcome;
                };
                if by_name.is_some() || self.is_wanted(lang, &entry.path) {
                    let is_header = entry.path.extension().is_some_and(|ext| ext == "h");
                    // Headers may be either; the C++ grammar copes with both.
                    let lang = if is_header { SupportLang::Cpp } else { lang };
                    self.fill_in(entry, lang, &String::from_utf8_lossy(&source));
                    outcome.searched = 1;
                }
            }
            Err(err) => {
                eprintln!("tree-preview: {}: {err}", entry.path.display());
                outcome.ok = false;
            }
        }
        outcome
    }

    fn fill_in(&self, entry: &mut Entry, lang: SupportLang, source: &str) {
        entry.is_outlined = true;
        let mut symbols = self.outline(lang, source);
        if self.opts.doc || self.opts.summary {
            entry.doc = docs::of_file(lang, source);
        }
        if self.opts.summary {
            entry.summary = Some(Summary {
                lines: source.lines().count(),
                names: telling_names(&symbols),
            });
            symbols.clear();
        }
        entry.symbols = symbols;
    }

    /// Whether files in this language are to be looked into.
    fn is_wanted(&self, lang: SupportLang, path: &Path) -> bool {
        let wanted = &self.opts.langs;
        LANGS.iter().any(|(_, langs)| langs.contains(&lang))
            && (wanted.is_empty()
                || wanted.contains(&lang)
                || path.extension().is_some_and(|ext| ext == "h")
                    && wanted.contains(&SupportLang::Cpp))
    }

    fn drop_unmatched(&self, entry: &mut Entry) {
        entry.children.retain_mut(|child| {
            self.drop_unmatched(child);
            !child.children.is_empty()
                || if self.opts.is_search() {
                    !child.symbols.is_empty()
                } else {
                    child.is_outlined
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
        if let Some(patterns) = self.ast.as_ref().and_then(|ast| ast.get(&lang)) {
            search::add_matches(&mut symbols, &root, patterns, source);
        }
        if !self.opts.refs.is_empty() {
            search::add_refs(&mut symbols, &root, &self.opts.refs, source);
        }
        let is_named = self.symbol.is_none() && self.signature.is_none();
        self.filter(&mut symbols, None, is_named, self.opts.kinds.is_empty());
        if let Some(depth) = self.opts.depth {
            truncate(&mut symbols, depth);
        }
        if self.opts.doc || self.opts.body {
            let lines: Vec<&str> = source.lines().collect();
            self.annotate(&mut symbols, lang, &lines);
        }
        symbols
    }

    /// Whether what is inside of the symbols that were searched for is left out.
    fn is_strict(&self) -> bool {
        let is_list = self.opts.flat || self.signature.is_some();
        is_list && self.opts.kinds.is_empty() && !self.opts.finds_uses()
    }

    /// Whether a symbol satisfies `--symbol` and `--signature`.
    fn is_named(&self, symbol: &Symbol, parent: Option<&str>) -> bool {
        if let Some(re) = &self.signature
            && !re.is_match(&symbol.signature)
        {
            return false;
        }
        self.symbol.as_ref().is_none_or(|re| {
            // `Foo::bar` defined outside of `Foo` can be found as `bar` too.
            let last = symbol.name.rsplit(['.', ':']).next().unwrap_or_default();
            let owner = symbol.owner.as_deref();
            re.is_match(&symbol.name)
                || re.is_match(last)
                || !self.is_strict() && owner.is_some_and(|owner| re.is_match(owner))
                || owner.or(parent).is_some_and(|owner| {
                    re.is_match(&format!("{owner}.{last}"))
                        || re.is_match(&format!("{owner}::{last}"))
                })
        })
    }

    /// Keeps the symbols that satisfy the options, and their ancestors.
    ///
    /// `in_named` and `in_kind` tell whether an ancestor already satisfied
    /// `--symbol` and `--kind`, or the option was not given.
    fn filter(
        &self,
        symbols: &mut Vec<Symbol>,
        parent: Option<&str>,
        in_named: bool,
        in_kind: bool,
    ) {
        symbols.retain_mut(|s| {
            // Matches have no name or kind of their own; the symbols they are
            // in count instead.
            let is_match = s.kind == Kind::Match;
            let has_name = !is_match && self.is_named(s, parent);
            let named = in_named || has_name;
            let wanted = self.opts.kinds.iter().any(|&k| s.kind.satisfies(k));
            self.filter(&mut s.children, Some(&s.name), named, in_kind || wanted);

            let kind_ok = if is_match {
                in_kind
            } else if self.opts.kinds.is_empty() {
                // Whatever was searched for is shown, even if it is a detail.
                !s.is_detail || self.opts.detail || s.matched || !in_named && named
            } else {
                wanted || self.opts.detail && s.is_detail && in_kind
            };
            let use_ok = !self.opts.finds_uses() || s.matched;
            let is_asked_for = if self.is_strict() { has_name } else { named };
            s.context = !(is_asked_for && kind_ok && use_ok);
            !s.context || !s.children.is_empty()
        });
    }

    /// Adds documentation and source code.
    fn annotate(&self, symbols: &mut [Symbol], lang: SupportLang, lines: &[&str]) {
        for symbol in symbols {
            if self.opts.doc && symbol.kind != Kind::Match {
                symbol.doc = docs::of_symbol(lang, lines, symbol);
            }
            // The place of a use is already shown in full, unless it is longer.
            let (start, end) = symbol.lines;
            let is_shown = symbol.kind == Kind::Match && start == end;
            if self.opts.body && !symbol.context && !is_shown {
                let end = end.min(lines.len());
                let body = lines.get(start - 1..end).unwrap_or_default();
                symbol.body = Some(body.iter().map(|&line| line.to_owned()).collect());
                // They are part of the source.
                symbol.children.clear();
            }
            self.annotate(&mut symbol.children, lang, lines);
        }
    }
}

/// Reads a file, but only if it starts like a script.
fn read_script(path: &Path) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let mut source = Vec::new();
    file.by_ref().take(2).read_to_end(&mut source)?;
    if source == b"#!" {
        file.read_to_end(&mut source)?;
    }
    Ok(source)
}

/// Types say most about a file, then functions, then everything else.
fn telling_names(symbols: &[Symbol]) -> Vec<String> {
    // A namespace around everything does not say much by itself.
    let mut defined = symbols.iter().filter(|s| s.kind != Kind::Import).peekable();
    if let Some(module) = defined.peek().map(|s| &s.name)
        && defined.all(|s| s.kind == Kind::Module && s.name == *module)
    {
        let inner = symbols.iter().flat_map(|s| telling_names(&s.children));
        return std::iter::once(module.clone()).chain(inner).collect();
    }
    let rank = |kind: Kind| match kind {
        Kind::Class
        | Kind::Struct
        | Kind::Union
        | Kind::Enum
        | Kind::Interface
        | Kind::Trait
        | Kind::Heading
        | Kind::Block
        | Kind::Key => Some(0),
        Kind::Function | Kind::Method | Kind::Module | Kind::Type => Some(1),
        Kind::Const | Kind::Macro | Kind::Var | Kind::Rule => Some(2),
        // Named after a type that is usually listed where it is defined.
        Kind::Impl => Some(3),
        _ => None,
    };
    let mut ranked: Vec<_> = symbols
        .iter()
        .filter(|s| !s.name.is_empty())
        .filter_map(|s| {
            let rank = if s.owner.is_some() || matches!(s.name.as_str(), "test" | "tests") {
                3
            } else {
                rank(s.kind)?
            };
            Some((rank, s))
        })
        .collect();
    // Among types and functions, the longest say most. The rest is in order.
    let size = |symbol: &Symbol| {
        let is_part = |s: &&Symbol| s.name == symbol.name || s.owner.as_ref() == Some(&symbol.name);
        let parts = symbols.iter().filter(is_part);
        parts.map(|s| s.lines.1 + 1 - s.lines.0).sum::<usize>()
    };
    let is_ordered = |kind: Kind| matches!(kind, Kind::Heading | Kind::Block | Kind::Key);
    ranked.sort_by_cached_key(|(rank, s)| {
        let size = if *rank > 1 || is_ordered(s.kind) {
            0
        } else {
            size(s)
        };
        (*rank, Reverse(size))
    });
    let mut names: Vec<String> = Vec::new();
    for (rank, symbol) in ranked {
        if rank == 3 && !names.is_empty() {
            break;
        }
        if !names.contains(&symbol.name) {
            names.push(symbol.name.clone());
        }
    }
    names
}

fn collect_files<'e>(entry: &'e mut Entry, files: &mut Vec<&'e mut Entry>) {
    // Links are left alone, since their target is usually outlined already. A
    // root is the exception: it was asked for by name.
    let is_root_link =
        entry.file_type == FileType::Link && entry.link.is_none() && entry.path.is_file();
    if entry.file_type == FileType::File && entry.children.is_empty() || is_root_link {
        files.push(entry);
    } else {
        for child in &mut entry.children {
            collect_files(child, files);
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
