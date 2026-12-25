# tree-preview

A drop-in replacement for [`tree`](https://oldmanprogrammer.net/source.php?dir=projects/tree)
that can keep going *into* the files: functions, types, methods and headings
become branches of the same tree, without their bodies.

```console
$ tree-preview --outline src
src
├── cache.rs
│   ├── pub struct Cache<K, V> where K: Eq  [9-16]
│   └── impl<K: Eq, V> Cache<K, V>  [33-47]
│       ├── pub fn new() -> Self  [34-38]
│       └── pub async fn fetch(&self, key: K, retries: u32) -> Result<V, String>  [40-46]
└── notes.md
    └── # Title  [5-18]
        ├── ## Install  [9-16]
        └── ## Usage  [17-18]

1 directory, 2 files, 7 symbols
```

It is meant for finding your way around a codebase, for people and for AI agents
alike: enough to see what exists and how it fits together, and the line numbers
to read only the part that matters.

## Install

```sh
cargo install --git https://github.com/AJayClauGermany/tree-preview
```

This needs Rust 1.90 or later and a C compiler, for the grammars. Linux and
macOS are the intended platforms; so far only Linux is tested.

To use it in place of `tree`:

```sh
alias tree=tree-preview
```

## Looking inside files

Any of these options turns the outline on. Arguments can then be files as well as
directories.

| Option | Effect |
| --- | --- |
| `--outline` | List signatures and headings |
| `--kind function,struct` | Only these kinds of symbols |
| `--symbol REGEX` | Only symbols with a matching name, and what is inside them |
| `--ast PATTERN` | Structural search with an [ast-grep pattern](https://ast-grep.github.io/guide/pattern-syntax.html) |
| `--lang rust,ts` | Only files in these languages |
| `--detail` | Also list fields, enum variants and imports |
| `--depth N` | Limit how deep symbols nest |
| `--no-lines` | Leave out the `[start-end]` line numbers |

`--kind`, `--symbol` and `--ast` work like a search: files without a match are left
out, and matches are shown below the symbols that contain them. They combine with
each other and with all of the regular `tree` options.

```sh
# What does this project consist of?
tree-preview --gitignore --outline --depth 1

# Everything about one type, wherever it is implemented
tree-preview --gitignore --symbol '^Cache$'

# Which functions call unwrap?
tree-preview --ast '$X.unwrap()' src

# The same as data
tree-preview -J --kind function src

# Only what git knows about
git ls-files | tree-preview --fromfile --outline
```

`--gitignore` is off by default, as in `tree`. You will usually want it, so that
build output and dependencies are not outlined.

Supported languages: C, C++, Go, HTML, Java, JavaScript, Markdown, Python, Rust and
TypeScript, including JSX and TSX. Other files are listed without an outline.

## Compatibility with `tree`

Without the options above, output and exit status are the same as those of
`tree` 2.1.1. The tests compare the two byte for byte, over 145 combinations
of options in several locales and colour settings.

Not supported yet, and rejected with an error: HTML output (`-H`, `-T`, `--nolinks`,
`--hintro`, `--houtro`), `-R`, `--info`, `--infofile`, `--fromtabfile` and
`--fflinks`.

Different on purpose, where `tree` 2.1.1 appears to have a bug:

- The total that `--du` reports is the size of the listed directories. `tree` counts
  some files more than once.
- `--prune` with `--fromfile` removes every directory without files.
- `--dirsfirst -U` does not crash.
- JSON output is valid even when a directory cannot be opened.

## Development

```sh
cargo test
```

The comparison is skipped unless `tree` 2.1.1 is installed, for example with
`apt install tree` on Ubuntu 24.04. Set `REQUIRE_TREE=1` to make that
an error instead.

| Path | Contents |
| --- | --- |
| `src/cli.rs` | Command line options |
| `src/walk.rs` | Building the tree: listing, filtering, sorting |
| `src/outline/` | Extracting symbols from files |
| `src/render/` | Text, JSON and XML output |
| `tests/compat.rs` | Comparison with the real `tree` |
| `tests/outline.rs` | Tests of the outline, using the samples in `tests/fixtures` |

To add a language: enable its grammar in `Cargo.toml`, list it in `LANGS` and
`LANG_NAMES` in `src/outline/mod.rs`, write a function that classifies its syntax
nodes in `src/outline/code.rs`, and add a sample to `tests/fixtures/code`.

## License

[Apache-2.0](LICENSE)
