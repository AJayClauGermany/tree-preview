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

This needs Rust 1.90 or later and a C compiler, for the grammars. It is tested on
Linux, macOS and Windows.

To use it in place of `tree`:

```sh
alias tree=tree-preview
```

## Looking inside files

| To … | Run |
| --- | --- |
| get to know a project | `tree-preview --gitignore --summary` |
| see what each directory is for | `tree-preview --summary -L 1` |
| list what a file defines | `tree-preview --outline src/main.rs` |
| read one definition | `tree-preview --symbol '^Server.run$' --body src` |
| read its documentation | `tree-preview --symbol '^Server.run$' --docs src` |
| find where something is used | `tree-preview --refs run src` |
| find any text, also in comments and strings | `tree-preview --grep 'not found' src` |
| see what a line is part of | `tree-preview --at src/main.rs:42` |
| find calls of a certain shape | `tree-preview --ast '$X.run($$$)' src` |
| find subclasses | `tree-preview --kind class --signature '\bBase\b' src` |
| list the fields of a type | `tree-preview --kind field --symbol '^Server\.' src` |
| find what has a decorator | `tree-preview --signature '@property' src` |
| find implementations | `tree-preview --kind impl --signature 'Read for' src` |

Uses are shown inside of whatever contains them, so that the question "which
functions call this?" takes one command:

```console
$ tree-preview --refs newTransferWriter -I '*_test.go'
.
├── request.go
│   └── func (r *Request) write(w io.Writer, usingProxy bool, …) (err error)  [577-756]
│       └── tw, err := newTransferWriter(r)  [719]
├── response.go
│   └── func (r *Response) Write(w io.Writer) error  [245-344]
│       └── tw, err := newTransferWriter(r1)  [301]
└── transfer.go
    └── func newTransferWriter(r any) (t *transferWriter, err error)  [80-157]
```

`--at -` does the same for the output of other programs: `grep -n`, compilers, stack
traces, or a diff.

```sh
git diff | tree-preview --at -                  # which functions did I change?
cargo check 2>&1 | tree-preview --at - --body   # the source of all that has errors
```

The largest files of a project, wherever they are:

```sh
tree-preview --gitignore --summary --flat -s --sort=size --limit 9
```

`--limit N` fits any output into about N lines. Unlike with `head`, that is an
overview of everything, in which `[+12 files]` stands for what was left out.

Any of these options turns the outline on. Arguments can then be files as well as
directories.

| Option | Effect |
| --- | --- |
| `--outline` | List signatures and headings |
| `--summary` | One line per file: length, names defined, first sentence of its documentation. With `-L` or `--limit`, also one per directory that is not opened |
| `--symbol REGEX` | Only definitions with a matching name, such as `run` or `Server.run`, and what is inside them |
| `--refs NAME,NAME` | Every use of these names in code, but not in comments or strings |
| `--grep REGEX` | Every matching line, in any kind of text file |
| `--at FILE:LINE` | What this line is part of; `-` reads places from standard input |
| `--signature REGEX` | Only definitions with a matching signature: base classes, parameters, types, decorators |
| `--kind function,struct` | Only these kinds of symbols |
| `--ast PATTERN` | Structural search with an [ast-grep pattern](https://ast-grep.github.io/guide/pattern-syntax.html) |
| `--lang rust,ts` | Only files in these languages |
| `--body` | Print the source code of what was found |
| `--doc` | Add the first sentence of the documentation |
| `--docs` | Print all of the documentation: doc comments, docstrings, or else the comment above a definition |
| `--detail` | Also list fields, enum variants, imports and nested keys, and Rust attributes for the compiler such as `#[inline]` |
| `--depth N` | Limit how deep symbols nest |
| `--flat` | Print `path:first-last: signature` lines instead of a tree |
| `--no-lines` | Leave out the line numbers |

`--symbol`, `--refs`, `--grep`, `--at`, `--signature`, `--kind` and `--ast` work like
a search: files without a match are left out, and the exit status is 1 if nothing was
found. A `hint:` on standard error then says what else to try, such as a similar name
that does exist. They combine with each other and with all of the regular `tree` options, including `-J`
for JSON.

`--docs` prefers comments that are meant as documentation, such as `///` in Rust or
`/** */` in Java, over ordinary ones, which it only shows if there is nothing else.
Notes such as `TODO` and instructions to linters do not count. Python docstrings and
the `@doc` of Elixir work as well.

Decorators, attributes and annotations are printed in front of the signature. In Rust,
those that are mostly for the compiler, such as `#[inline]`, need `--detail`. In JSON
they are apart, as `decorators`, except where a language counts them as modifiers.

`--refs` goes by name. It does not know types, so that different things of the same
name are not told apart.

`--gitignore` is off by default, as in `tree`. You will usually want it, so that
build output and dependencies are not outlined.

Supported languages: Bash, C, C++, C#, CSS, Dart, Elixir, Go, Haskell, HCL
(Terraform), HTML, Java, JavaScript, JSON, Kotlin, Lua, Markdown, Nix, PHP, Python,
Ruby, Rust, Scala, Solidity, Swift, TypeScript, YAML and Zig, including JSX and TSX.
Scripts without an extension are recognised by their `#!` line. Other files are
listed without an outline.

### Help

`--help` fits on one screen and leads to the rest:

| Command | Shows |
| --- | --- |
| `--help` | What there is, by what you want to do |
| `--help agents` | The shortest way to an answer, for AI agents |
| `--help search`, `listing`, `output`, … | One topic |
| `--help --refs`, `--help -P` or `--refs --help` | One option, with examples |
| `--help all` | Every option |

### For AI agents

Agents find `--help agents` through `--help`. To have them use the tool to begin with,
add that page to the `AGENTS.md` or `CLAUDE.md` of a project:

```sh
tree-preview --help agents >> AGENTS.md
```

### Speed

Searches only parse the files that contain the words that are looked for. In the
source code of Go, with 12,000 files, `--refs` and `--grep` take between 0.1 and 1
second on 4 cores. `--outline`, and searches without any fixed word in them such as
`--kind` alone, parse everything, which takes 4 seconds there. `--limit` avoids that for
`--outline` and `--summary`, by only parsing the files that it has room for.

## Compatibility with `tree`

Without the options above, and apart from `--help`, output and exit status are the
same as those of
[`tree` 2.3.2](https://github.com/Old-Man-Programmer/tree). The tests compare the two
byte for byte on Linux and macOS, over 190 combinations of options in several
locales and colour settings.

Not supported, and rejected with an error: `-R`, `--acl` and `--selinux`.

Different on purpose:

- HTML output has a header and footer of its own. Use `--hintro` and `--houtro` to
  replace them.
- URLs in HTML and `--hyperlink` output are also right for names that are not ASCII,
  and with `-f`.
- The total that `--du` reports is the size of the listed directories. `tree` counts
  some files more than once.
- `--prune` with `--fromfile` removes every directory without files.
- `--dirsfirst -U` does not crash.
- JSON output is valid even when a directory cannot be opened.
- `--fromfile` says so when the file cannot be opened.

### Windows

Everything works as on other systems, except for what Windows does not have:
`-u`, `-g`, `-x`, `--inodes` and `--device` are rejected. Files with the hidden
attribute need `-a`, like those with a leading dot.

The options of the `tree` command that comes with Windows are understood too, and
give the same tree, without the lines about the volume above it:

```bat
tree-preview /F /A C:\projects
```

## Development

```sh
cargo test
```

The comparison is skipped unless `tree` 2.3.2 is on the `PATH`; Homebrew has it, and
[the CI workflow](.github/workflows/ci.yml) shows how to build it. Set
`REQUIRE_TREE=1` to make that an error instead.

| Path | Contents |
| --- | --- |
| `src/cli.rs` | Command line options |
| `src/walk.rs` | Building the tree: listing, filtering, sorting |
| `src/pattern.rs`, `src/info.rs` | `-P` and `-I` patterns, `.info` files |
| `src/help.rs` | All of the help, put together from one table of options |
| `src/places.rs` | Finding places in the output of other programs, for `--at` |
| `src/limit.rs` | Shortening the output, for `--limit` |
| `src/outline/` | Extracting symbols from files, and searching them |
| `src/render/` | Text, JSON, XML and HTML output |
| `src/sys/` | What differs between Unix and Windows |
| `tests/compat.rs` | Comparison with the real `tree` |
| `tests/windows.rs` | Comparison with the `tree` of Windows |
| `tests/outline.rs` | Tests of the outline, using the samples in `tests/fixtures` |

To add a language: list it in `LANGS` in `src/outline/mod.rs`, write a function that
classifies its syntax nodes in `src/outline/languages.rs`, add a sample to
`tests/fixtures/code`, and run `UPDATE_EXPECT=1 cargo test --test outline`.

## License

[Apache-2.0](LICENSE)
