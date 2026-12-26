//! The built-in documentation, from a page for a start to details on demand.
//!
//! `--help` alone fits on a screen. It leads to topics, such as `--help agents`
//! for AI agents, and to single options, as in `--help --refs`. All of them are
//! put together from the one table of options below.

use std::fmt::Write;

pub const USAGE: &str = "\
usage: tree-preview [-acdfghilnpqrstuvxACDFJNQSUX] [-L level] [-P pattern]
	[-I pattern] [-o filename] [-H [-]baseHREF] [-T title] [--gitignore]
	[--gitfile[=]file] [--ignore-case] [--matchdirs] [--metafirst] [--prune]
	[--info] [--infofile[=]file] [--noreport] [--charset[=]X] [--filelimit[=]#]
	[--condense] [--compress[=]#] [--si] [--du] [--timefmt[=]format]
	[--inodes] [--device] [--sort[=]name] [--dirsfirst] [--filesfirst]
	[--fromfile] [--fromtabfile] [--fflinks] [--nolinks] [--hintro[=]file]
	[--houtro[=]file] [--hyperlink] [--scheme[=]X] [--authority[=]host]
	[--opt-toggle] [--limit[=]#] [--outline] [--summary] [--symbol[=]regex]
	[--refs[=]names] [--grep[=]regex] [--at[=]file:line] [--ast[=]pattern]
	[--signature[=]regex] [--kind[=]list] [--lang[=]list] [--body] [--doc]
	[--docs] [--detail] [--depth[=]#] [--flat] [--no-lines] [--version]
	[--help [topic|option]] [--] [directory|file ...]
";

const OVERVIEW: &str = "\
tree-preview lists directories like `tree', and can look inside of the files.

usage: tree-preview [options] [directory|file ...]

List files, with any of the options of tree:
  tree-preview -L 2 --gitignore          two levels deep, without build output
  tree-preview -P '*.rs' --prune src     only some files, and where they are
  tree-preview -h --du --limit 30        sizes, counting all that is in there

Get to know a project:
  tree-preview --gitignore --summary     one line per file: what is in it
  tree-preview --summary -L 1            one line per directory: what it is for
  tree-preview --outline src/main.rs     functions, types and headings, with lines

Search. Results are shown inside of the function or type that they are in:
  tree-preview --symbol '^run$' src      where something is defined
  tree-preview --symbol '^run$' --body   ... and its source code
  tree-preview --symbol '^run$' --docs   ... or all of its documentation
  tree-preview --refs run src            where it is used
  tree-preview --grep 'not found' src    any text, also in comments and strings
  tree-preview --at src/main.rs:42       what a line is part of

Make it shorter: --limit 50 (an overview in so many lines), --flat (one line per
result), -I 'tests|*.min.js' (leave out), --lang rust, --kind function

Learn more:
  --help agents      for AI agents: the shortest way to an answer
  --help search      ways to search, and how to combine them
  --help outline     what to show of what is inside of files
  --help listing     which files to list          --help files    sizes, dates, ...
  --help sorting     in which order               --help output   JSON, HTML, colours
  --help patterns    how to write -P and -I       --help misc     .info, environment
  --help --refs      any single option, with examples
  --help all         every option on one page
";

const AGENTS: &str = "\
# Exploring code with tree-preview

From broad to narrow, so that you only read what matters:

  tree-preview --gitignore --summary --limit 80    what is in this project
  tree-preview --summary -L 1 src                  what each directory is for
  tree-preview --outline src/main.rs               signatures with [first-last] lines
  tree-preview --symbol '^Type.method$' --body src the source of one definition
  tree-preview --symbol '^Type.method$' --docs src ... or all of its documentation

Search. Each result comes with the function or type that contains it:

  tree-preview --refs NAME src                     uses in code: who calls this?
  tree-preview --grep 'some text' src              any text in any file, like grep
  tree-preview --at src/main.rs:120                which function is this line in?
  tree-preview --at src/main.rs:120 --body         ... and its source
  tree-preview --kind impl --signature 'Trait for' src      implementations (Rust)
  tree-preview --kind class --signature '\\bBase\\b' src      subclasses

Together with other programs:

  rg -n PATTERN | tree-preview --at -              adds the function to each hit
  git diff | tree-preview --at -                   which functions a change is in
  cargo check 2>&1 | tree-preview --at - --body    source of all that has errors
  rg -l PATTERN | tree-preview --fromfile --summary .       what those files are

Good to know:

- --limit N fits any output into N lines and says what it leaves out. Unlike with
  `| head', that is an overview of everything.
- --flat prints `path:first-last: signature' lines, for grep, sort and wc.
- --summary --flat -s --sort=size --limit 9 lists the largest files of all.
- Add --gitignore if there may be build output or dependencies.
- --symbol, --signature and --grep take regular expressions that match anywhere,
  so use ^ and $ for exact names. --refs takes exact names: A,B or Type.method.
- `no matches', with exit status 1, means that the search worked and found nothing.
  A `hint:' on stderr says what to try instead, so do not discard that.
- -h is not help but file sizes, as in tree. Use --help, or --help --refs for the
  details of an option.
";

const SEARCH: &str = "\
Each of these finds something else:
  a definition, by name            --symbol
  uses of a name in code           --refs
  any text in any file             --grep
  what a line belongs to           --at
  code of a certain shape          --ast
  definitions by type or base      --signature
  definitions of a kind            --kind

They narrow each other down when combined, and with any other option:
  tree-preview --refs send --kind method src      only uses inside of methods
  tree-preview --grep TODO --symbol '^Server' .   only inside of Server
  tree-preview --kind field --symbol '^Server\\.' src    the fields of Server

Files without a match are left out. The exit status is 1 if there is no match.
";

const OUTLINE: &str = "\
Any of these options makes tree-preview look inside of files. Arguments may then
be files as well as directories. How it looks:

  src/cache.rs
  `-- impl<K, V> Cache<K, V>  [33-47]
      `-- pub fn new() -> Self  [34-38]        signature, first and last line

Languages: bash, c, cpp, csharp, css, dart, elixir, go, haskell, hcl, html, java,
javascript, json, kotlin, lua, markdown, nix, php, python, ruby, rust, scala,
solidity, swift, typescript, yaml, zig. Scripts without an extension are recognised
by their #! line.
";

const PATTERNS: &str = "\
Patterns, as taken by -P (list only these files) and -I (leave these out):
  *        any number of characters, except for /
  **       any number of characters, including /
  ?        any one character
  [a-z]    any one of these characters; [^a-z] any other one
  a|b      either of these patterns
  name/    only directories

A pattern is compared with the name, or if it contains a / with the end of the
path. Put it in quotes, so that the shell does not replace it.

  tree-preview -P '*.c|*.h' --prune       C sources, and where they are
  tree-preview -I 'node_modules|*.log'    without these files and directories
  tree-preview -a -I .git                 hidden files, except for .git
  tree-preview -P 'test*' --matchdirs     also everything in matching directories

--symbol, --signature and --grep take regular expressions instead, where `any
characters' is .* and a word ends at \\b.
";

const MISC: &str = "\
Exit status: 0 if all went well, 1 for a mistake in the options or a search
without matches, 2 if some file or directory could not be read.

Environment:
  LS_COLORS, TREE_COLORS   colours, as set by dircolors; the latter is preferred
  CLICOLOR                 use colours on a terminal even without these
  CLICOLOR_FORCE           always use colours, like -C
  NO_COLOR                 never use colours, like -n
  TREE_CHARSET             the default for --charset

An .info file, as shown by --info, describes the files next to and below it. It has
patterns, each followed by lines that start with a tab:
  # a comment
  *.lock
  	Written by the package manager
";

/// Which page an option is described on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Search,
    Outline,
    Listing,
    Files,
    Sorting,
    Output,
    Misc,
}

struct Topic {
    names: &'static [&'static str],
    title: &'static str,
    text: &'static str,
    group: Option<Group>,
}

const TOPICS: &[Topic] = &[
    Topic {
        names: &["agents", "agent", "ai", "llm"],
        title: "",
        text: AGENTS,
        group: None,
    },
    Topic {
        names: &["search", "searching", "find"],
        title: "Searching",
        text: SEARCH,
        group: Some(Group::Search),
    },
    Topic {
        names: &["outline", "inside", "languages", "langs"],
        title: "Looking inside files",
        text: OUTLINE,
        group: Some(Group::Outline),
    },
    Topic {
        names: &["listing", "list", "tree"],
        title: "Listing",
        text: "",
        group: Some(Group::Listing),
    },
    Topic {
        names: &["patterns", "pattern", "glob", "globs"],
        title: "Patterns",
        text: PATTERNS,
        group: None,
    },
    Topic {
        names: &["files", "file"],
        title: "Files",
        text: "",
        group: Some(Group::Files),
    },
    Topic {
        names: &["sorting", "sorts"],
        title: "Sorting",
        text: "",
        group: Some(Group::Sorting),
    },
    Topic {
        names: &["output", "formats", "format", "graphics"],
        title: "Graphics and formats",
        text: "",
        group: Some(Group::Output),
    },
    Topic {
        names: &["misc", "environment", "env", "exit"],
        title: "Miscellaneous",
        text: MISC,
        group: Some(Group::Misc),
    },
];

/// An option, with what follows its name, a description and examples, which are
/// each a command and what it does.
struct Entry(
    Group,
    &'static str,
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

impl Entry {
    /// The names, such as `--summary`, without their value.
    fn is_named(&self, name: &str) -> bool {
        self.1.split(", ").any(|own| own == name)
    }
}

const OPTIONS: &[Entry] = &[
    Entry(
        Group::Search,
        "--symbol",
        " RE",
        "\
Only definitions whose name matches the regular expression, along with
everything inside them. The name may be qualified by the enclosing type, as in
'Type.method' or 'Type::method'. Finds definitions, not uses. Respects
--ignore-case. Definitions made by macros are not seen.",
        &[
            ("--symbol '^run$' src", "exactly this name"),
            (
                "--symbol '^Server.run$' --body src",
                "one method, with its source code",
            ),
            (
                "--symbol parse --flat src",
                "every name that contains `parse'",
            ),
        ],
    ),
    Entry(
        Group::Search,
        "--refs",
        " X,Y",
        "\
Every use of these exact names in code, whether defined, imported, called or
mentioned, but not in comments and strings. Shows the line, below the symbol
that contains it. Goes by name only, so different things that share a name are
not told apart.",
        &[
            ("--refs run src", "which functions call run?"),
            (
                "--refs Config.load,Config.save src",
                "uses with this qualifier",
            ),
            ("--refs run -I '*_test.go|tests' .", "leave out the tests"),
        ],
    ),
    Entry(
        Group::Search,
        "--grep",
        " RE",
        "\
Every line that matches the regular expression, below the symbol that contains
it. Unlike --refs, this includes comments and strings, and files in any
language, unless --lang is given. Respects --ignore-case.",
        &[
            (
                "--grep 'connection refused' src",
                "which function says this?",
            ),
            (
                "--grep 'TODO|FIXME' --flat",
                "one line each, with where it is",
            ),
            (
                "--grep unsafe --kind function src",
                "only inside of functions",
            ),
        ],
    ),
    Entry(
        Group::Search,
        "--at",
        " FILE:LINE",
        "\
What this line is part of; with --body, the source code of that. May be given
more than once, and further arguments are taken for places too. With `-', reads
the output of another program and finds the places in it: grep -n, compilers,
stack traces, or a diff, which stands for the lines it changes.",
        &[
            ("--at src/main.rs:42", "the function that has line 42"),
            ("--at src/main.rs:42 --body", "its source code"),
            ("--at -  < trace.txt", "all functions in a stack trace"),
            (
                "--at -  < changes.diff",
                "all functions that a diff changes",
            ),
        ],
    ),
    Entry(
        Group::Search,
        "--ast",
        " PAT",
        "\
Structural search with an ast-grep pattern, which must be complete code: $X
stands for any one node, $$$ for any number. 'foo($$$)' finds calls of foo but
not of x.foo; for that use '$X.foo($$$)', or --refs to find both.",
        &[
            ("--ast '$X.unwrap()' src", "calls of a method"),
            ("--ast 'log($A, $B)' --lang js", "calls with two arguments"),
        ],
    ),
    Entry(
        Group::Search,
        "--signature",
        " RE",
        "\
Only definitions whose signature matches, as printed. This covers base classes,
parameters, types and decorators.",
        &[
            ("--signature '@property' src", "what has this decorator"),
            ("--kind class --signature '\\bBase\\b' src", "subclasses"),
            (
                "--kind impl --signature 'Read for' src",
                "implementations, in Rust",
            ),
            (
                "--signature 'ctx context.Context' .",
                "what takes such a parameter",
            ),
        ],
    ),
    Entry(
        Group::Search,
        "--kind",
        " X,Y",
        "\
Only symbols of these kinds, with their parents for context: function (includes
methods), method, class, struct, union, enum, interface, trait, impl, module,
type, const, var, macro, heading, block, key, rule, and the --detail kinds field,
variant, import.",
        &[
            ("--kind struct,enum src", "data types"),
            ("--kind heading docs", "tables of contents"),
            (
                "--kind field --symbol '^Server\\.' src",
                "the fields of a type",
            ),
        ],
    ),
    Entry(
        Group::Search,
        "--lang",
        " X,Y",
        "\
Only files in these languages: see --help outline for a list.",
        &[("--outline --lang ts,js src", "TypeScript and JavaScript")],
    ),
    Entry(
        Group::Outline,
        "--outline",
        "",
        "\
Descend into files: list signatures and headings as branches. Arguments may then
be files as well as directories.",
        &[
            ("--outline src/main.rs", "one file"),
            (
                "--outline --depth 1 --doc src",
                "top level only, with descriptions",
            ),
            ("--outline --limit 100 .", "as much as fits into 100 lines"),
        ],
    ),
    Entry(
        Group::Outline,
        "--summary",
        "",
        "\
Describe each file in one line: its length, what it defines and the first
sentence of its documentation. Directories that -L or --limit do not descend
into are described by the documentation of their main file.",
        &[
            ("--gitignore --summary", "get to know a project"),
            ("--summary -L 1 src", "what each directory in src is for"),
            ("--summary --limit 60", "the same for a large project"),
            (
                "--summary --flat -s --sort=size --limit 9",
                "the largest files of all",
            ),
            (
                "--summary --flat | grep Config",
                "one line per file, with its path",
            ),
        ],
    ),
    Entry(
        Group::Outline,
        "--body",
        "",
        "\
Print the source code of what was found, with line numbers.",
        &[
            ("--symbol '^main$' --body src", "a function by name"),
            ("--at src/main.rs:42 --body", "a function by line"),
        ],
    ),
    Entry(
        Group::Outline,
        "--doc",
        "",
        "\
Add the first sentence of the documentation, as in `fn len()  [3]  # Its length.'",
        &[("--outline --doc src/lib.rs", "what each function is for")],
    ),
    Entry(
        Group::Outline,
        "--docs",
        "",
        "\
Print all of the documentation: doc comments such as /// and /** */, docstrings,
or else the comment right above a definition. With --summary, that of each file.",
        &[
            (
                "--symbol '^Cache$' --docs src",
                "about a type and its methods",
            ),
            (
                "--symbol '^Cache$' --docs --flat src",
                "only about the type itself",
            ),
            ("--outline --docs src/lib.rs", "everything about one file"),
            ("--summary --docs src/lib.rs", "only about the file itself"),
        ],
    ),
    Entry(
        Group::Outline,
        "--detail",
        "",
        "\
Also list fields, enum variants, imports and nested keys, and Rust attributes that
are mostly for the compiler, such as #[inline] and #[allow].",
        &[("--symbol '^Config$' --detail src", "a type with its fields")],
    ),
    Entry(
        Group::Outline,
        "--depth",
        " #",
        "\
Descend only # levels of symbols deep. For directories, see -L.",
        &[("--outline --depth 1 src", "types without their methods")],
    ),
    Entry(
        Group::Outline,
        "--flat",
        "",
        "\
Print `path:first-last: signature' lines instead of a tree, and only what matches
by itself, not also what is inside it.",
        &[
            ("--flat --kind function src | wc -l", "how many functions?"),
            ("--flat --refs run src", "one line per use"),
        ],
    ),
    Entry(
        Group::Outline,
        "--no-lines",
        "",
        "\
Do not print the [first-last] line numbers.",
        &[],
    ),
    Entry(
        Group::Listing,
        "-a",
        "",
        "\
Also list hidden files, whose names start with a dot.",
        &[("-a -I .git", "hidden files, except for .git")],
    ),
    Entry(
        Group::Listing,
        "-d",
        "",
        "List directories only.",
        &[("-d -L 2", "the layout of a project")],
    ),
    Entry(
        Group::Listing,
        "-l",
        "",
        "Follow symbolic links like directories.",
        &[],
    ),
    Entry(
        Group::Listing,
        "-f",
        "",
        "Print the full path prefix for each file.",
        &[("-fi --noreport", "a plain list of paths")],
    ),
    Entry(
        Group::Listing,
        "-x",
        "",
        "Stay on current filesystem only.",
        &[],
    ),
    Entry(
        Group::Listing,
        "-L",
        " level",
        "\
Descend only level directories deep. For what is inside of files, see --depth.",
        &[("-L 2", "this directory and the ones in it")],
    ),
    Entry(
        Group::Listing,
        "-P",
        " pattern",
        "\
List only those files that match the pattern given. Directories are listed
anyway; --prune removes the empty ones. See --help patterns.",
        &[("-P '*.c|*.h' --prune", "C sources, and where they are")],
    ),
    Entry(
        Group::Listing,
        "-I",
        " pattern",
        "\
Do not list files and directories that match the given pattern. See --help
patterns.",
        &[("-I 'node_modules|target|*.log'", "leave these out")],
    ),
    Entry(
        Group::Listing,
        "--gitignore",
        "",
        "\
Filter by using .gitignore files, including those of the directories above, up to
the root of the repository.",
        &[(
            "--gitignore --summary",
            "a project without its build output",
        )],
    ),
    Entry(
        Group::Listing,
        "--gitfile",
        " X",
        "\
Explicitly read gitignore file (implies --gitignore).",
        &[],
    ),
    Entry(
        Group::Listing,
        "--ignore-case",
        "",
        "\
Ignore case when pattern matching. Applies to -P, -I, --symbol, --signature and
--grep.",
        &[(
            "--grep 'out of memory' --ignore-case src",
            "in any spelling",
        )],
    ),
    Entry(
        Group::Listing,
        "--matchdirs",
        "",
        "\
Include directory names in -P pattern matching. All of a matching directory is
listed.",
        &[(
            "-P 'test*' --matchdirs --prune",
            "tests, with all that is in them",
        )],
    ),
    Entry(
        Group::Listing,
        "--prune",
        "",
        "Prune empty directories from the output.",
        &[("-P '*.md' --prune", "only directories with documentation")],
    ),
    Entry(
        Group::Listing,
        "--filelimit",
        " #",
        "\
Do not descend dirs with more than # files in them.",
        &[("--filelimit 100", "skip huge directories")],
    ),
    Entry(
        Group::Listing,
        "--limit",
        " #",
        "\
Shorten the output to about # lines, as an overview: the levels closest to the
top are listed first, and whatever does not fit is counted instead, as in
`[+12 files]'. With --flat, only the first # results.",
        &[
            ("--limit 40", "a large directory on one screen"),
            ("--gitignore --summary --limit 80", "a large project"),
            (
                "--refs Context --limit 50 src",
                "where in src is it used most?",
            ),
        ],
    ),
    Entry(
        Group::Listing,
        "--condense",
        "",
        "\
Print directories that only contain another one on one line.",
        &[],
    ),
    Entry(
        Group::Listing,
        "--info",
        "",
        "\
Print information about files found in .info files. See --help misc.",
        &[],
    ),
    Entry(
        Group::Listing,
        "--infofile",
        " X",
        "Explicitly read info file (implies --info).",
        &[],
    ),
    Entry(
        Group::Listing,
        "--fromfile",
        "",
        "\
Read paths from files (.=stdin) instead of the filesystem.",
        &[
            (
                "--fromfile .  < paths.txt",
                "show a list of paths as a tree",
            ),
            (
                "--fromfile --summary .  < paths.txt",
                "... and what is in the files",
            ),
        ],
    ),
    Entry(
        Group::Listing,
        "--fromtabfile",
        "",
        "\
Read trees from tab indented files (.=stdin).",
        &[],
    ),
    Entry(
        Group::Listing,
        "--fflinks",
        "",
        "Process link information when using --fromfile.",
        &[],
    ),
    Entry(
        Group::Files,
        "-s",
        "",
        "Print the size in bytes of each file.",
        &[],
    ),
    Entry(
        Group::Files,
        "-h",
        "",
        "Print the size in a more human readable way.",
        &[("-h --du --sort=size --limit 30", "what takes up the space")],
    ),
    Entry(
        Group::Files,
        "--si",
        "",
        "Like -h, but use in SI units (powers of 1000).",
        &[],
    ),
    Entry(
        Group::Files,
        "--du",
        "",
        "\
Compute size of directories by their contents. As in tree, this leaves out what is
deeper than -L; to see less but count everything, use --limit.",
        &[],
    ),
    Entry(
        Group::Files,
        "-D",
        "",
        "\
Print the date of last modification or (-c) status change.",
        &[("-D -t -r", "newest first")],
    ),
    Entry(
        Group::Files,
        "--timefmt",
        " X",
        "\
Print and format time according to the strftime format X.",
        &[("--timefmt '%Y-%m-%d %H:%M'", "2026-01-31 09:30")],
    ),
    Entry(
        Group::Files,
        "-p",
        "",
        "Print the protections for each file.",
        &[],
    ),
    Entry(
        Group::Files,
        "-u",
        "",
        "Displays file owner or UID number.",
        &[],
    ),
    Entry(
        Group::Files,
        "-g",
        "",
        "Displays file group owner or GID number.",
        &[],
    ),
    Entry(
        Group::Files,
        "-F",
        "",
        "Appends '/', '=', '*', '@' or '|' as per ls -F.",
        &[],
    ),
    Entry(
        Group::Files,
        "--inodes",
        "",
        "Print inode number of each file.",
        &[],
    ),
    Entry(
        Group::Files,
        "--device",
        "",
        "Print device ID number to which each file belongs.",
        &[],
    ),
    Entry(
        Group::Files,
        "--metafirst",
        "",
        "Print meta-data at the beginning of each line.",
        &[],
    ),
    Entry(
        Group::Files,
        "-q",
        "",
        "Print non-printable characters as '?'.",
        &[],
    ),
    Entry(
        Group::Files,
        "-N",
        "",
        "Print non-printable characters as is.",
        &[],
    ),
    Entry(
        Group::Files,
        "-Q",
        "",
        "Quote filenames with double quotes.",
        &[],
    ),
    Entry(
        Group::Sorting,
        "-v",
        "",
        "Sort files alphanumerically by version.",
        &[],
    ),
    Entry(
        Group::Sorting,
        "-t",
        "",
        "Sort files by last modification time.",
        &[],
    ),
    Entry(
        Group::Sorting,
        "-c",
        "",
        "Sort files by last status change time.",
        &[],
    ),
    Entry(Group::Sorting, "-U", "", "Leave files unsorted.", &[]),
    Entry(
        Group::Sorting,
        "-r",
        "",
        "Reverse the order of the sort.",
        &[("-t -r -D", "newest first, with dates")],
    ),
    Entry(
        Group::Sorting,
        "--dirsfirst",
        "",
        "List directories before files (-U disables).",
        &[],
    ),
    Entry(
        Group::Sorting,
        "--filesfirst",
        "",
        "List files before directories (-U disables).",
        &[],
    ),
    Entry(
        Group::Sorting,
        "--sort",
        " X",
        "\
Select sort: name,version,size,mtime,ctime,none.",
        &[("--sort=size -h", "largest first")],
    ),
    Entry(
        Group::Output,
        "-J",
        "",
        "Prints out an JSON representation of the tree.",
        &[
            (
                "-J --outline src/main.rs",
                "symbols with their names and lines",
            ),
            ("-Ji --kind function src", "without line breaks"),
        ],
    ),
    Entry(
        Group::Output,
        "-X",
        "",
        "Prints out an XML representation of the tree.",
        &[],
    ),
    Entry(
        Group::Output,
        "-H",
        " baseHREF",
        "\
Prints out HTML format with baseHREF as top directory. With a leading `-', links
leave out the first directory name.",
        &[(
            "-H . -T Files -o index.html",
            "a page with links to the files",
        )],
    ),
    Entry(
        Group::Output,
        "-T",
        " string",
        "Replace the default HTML title and H1 header with string.",
        &[],
    ),
    Entry(
        Group::Output,
        "--nolinks",
        "",
        "Turn off hyperlinks in HTML output.",
        &[],
    ),
    Entry(
        Group::Output,
        "--hintro",
        " X",
        "Use file X as the HTML intro.",
        &[],
    ),
    Entry(
        Group::Output,
        "--houtro",
        " X",
        "Use file X as the HTML outro.",
        &[],
    ),
    Entry(
        Group::Output,
        "-o",
        " filename",
        "Output to file instead of stdout.",
        &[],
    ),
    Entry(
        Group::Output,
        "--noreport",
        "",
        "\
Turn off file/directory count at end of tree listing.",
        &[],
    ),
    Entry(
        Group::Output,
        "-i",
        "",
        "\
Don't print indentation lines. Makes -J and -X compact.",
        &[],
    ),
    Entry(
        Group::Output,
        "--compress",
        " #",
        "\
Compress indentation lines: 1 (normal) to 3 (one column), or -1 to -3 to also
leave out the space after them.",
        &[],
    ),
    Entry(
        Group::Output,
        "-A",
        "",
        "Print ANSI lines graphic indentation lines.",
        &[],
    ),
    Entry(
        Group::Output,
        "-S",
        "",
        "Print with CP437 (console) graphics indentation lines.",
        &[],
    ),
    Entry(
        Group::Output,
        "--charset",
        " X",
        "Use charset X for indentation line output.",
        &[("--charset=ascii", "lines without special characters")],
    ),
    Entry(
        Group::Output,
        "-n",
        "",
        "Turn colorization off always (-C overrides).",
        &[],
    ),
    Entry(
        Group::Output,
        "-C",
        "",
        "Turn colorization on always.",
        &[("-C | less -R", "keep the colours")],
    ),
    Entry(
        Group::Output,
        "--hyperlink",
        "",
        "Turn file names into terminal hyperlinks (OSC 8).",
        &[],
    ),
    Entry(
        Group::Output,
        "--scheme",
        " X",
        "\
Set the scheme of those hyperlinks, file:// by default.",
        &[],
    ),
    Entry(
        Group::Output,
        "--authority",
        " X",
        "Set their host name, or none if it is `.'.",
        &[],
    ),
    Entry(
        Group::Misc,
        "--opt-toggle",
        "",
        "Let options that are given twice cancel out.",
        &[],
    ),
    Entry(Group::Misc, "--version", "", "Print version and exit.", &[]),
    Entry(
        Group::Misc,
        "--help",
        " [X]",
        "\
Print help and exit: an overview, or about the topic or option X.",
        &[
            ("--help search", "a topic"),
            ("--help -P", "an option"),
            ("--help all", "every option"),
        ],
    ),
    Entry(Group::Misc, "--", "", "Options processing terminator.", &[]),
    Entry(
        Group::Misc,
        "/F, /A",
        "",
        "\
On Windows: list directories as its own tree command does, with /F including files
and with /A using ASCII lines.",
        &[],
    ),
];

/// The help on some topics or options, or an overview if there are none.
pub fn about(subjects: &[String]) -> Result<String, String> {
    let mut out = String::new();
    if subjects.is_empty() {
        out += OVERVIEW;
    }
    for (i, subject) in subjects.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let subject = subject.split('=').next().unwrap_or(subject);
        let topic = TOPICS.iter().find(|t| t.names.contains(&subject));
        if subject == "all" {
            everything(&mut out);
        } else if let Some(topic) = topic {
            page(&mut out, topic);
        } else if let Some(option) = option(subject) {
            details(&mut out, option);
        } else {
            let topics: Vec<_> = TOPICS.iter().map(|t| t.names[0]).collect();
            let similar = match suggest(subject) {
                Some(hint) => format!("{hint}. "),
                None => String::new(),
            };
            return Err(format!(
                "There is no help on `{subject}'. {similar}Topics: {}, all, or any option",
                topics.join(", ")
            ));
        }
    }
    Ok(out)
}

/// Finds an option by its name, with or without the dashes.
fn option(name: &str) -> Option<&'static Entry> {
    let bare = name.trim_start_matches('-');
    let find = |name: &str| OPTIONS.iter().find(|o| o.is_named(name));
    find(name).or_else(|| {
        (name == bare && !name.is_empty())
            .then(|| find(&format!("--{name}")).or_else(|| find(&format!("-{name}"))))
            .flatten()
    })
}

/// Whether this is one of the options that tree does not have.
pub fn is_addition(name: &str) -> bool {
    let is_new = |group| matches!(group, Group::Search | Group::Outline);
    name == "--limit" || OPTIONS.iter().any(|o| is_new(o.0) && o.is_named(name))
}

fn page(out: &mut String, topic: &Topic) {
    if !topic.title.is_empty() {
        let _ = writeln!(out, "------- {} -------", topic.title);
    }
    *out += topic.text;
    if let Some(group) = topic.group {
        if !topic.text.is_empty() {
            out.push('\n');
        }
        reference(out, group);
        *out += "\nExamples of any of them: --help OPTION. Other topics: --help\n";
    }
}

fn everything(out: &mut String) {
    *out += USAGE;
    for topic in TOPICS.iter().filter(|t| t.names[0] != "agents") {
        let _ = writeln!(out, "\n------- {} -------", topic.title);
        *out += topic.text;
        if let Some(group) = topic.group {
            if !topic.text.is_empty() {
                out.push('\n');
            }
            reference(out, group);
        }
    }
}

/// The width of the column with the names of the options.
const INDENT: usize = 16;

fn reference(out: &mut String, group: Group) {
    for Entry(_, name, value, text, _) in OPTIONS.iter().filter(|o| o.0 == group) {
        let name = format!("  {name}{value}");
        if name.len() < INDENT {
            let _ = write!(out, "{name:INDENT$}");
        } else {
            let _ = write!(out, "{name}\n{:INDENT$}", "");
        }
        let mut column = INDENT;
        for word in text.split_whitespace() {
            if column + word.len() > 80 {
                let _ = write!(out, "\n{:INDENT$}", "");
                column = INDENT;
            }
            let space = if column > INDENT { " " } else { "" };
            let _ = write!(out, "{space}{word}");
            column += space.len() + word.len();
        }
        out.push('\n');
    }
}

fn details(out: &mut String, option: &Entry) {
    let Entry(group, name, value, text, examples) = option;
    let _ = writeln!(out, "{name}{value}");
    for line in text.lines() {
        let _ = writeln!(out, "  {line}");
    }
    if !examples.is_empty() {
        out.push('\n');
    }
    let width = examples.iter().map(|(args, _)| args.len()).max();
    for (args, effect) in *examples {
        let width = width.unwrap_or_default();
        let _ = writeln!(out, "  tree-preview {args:width$}   {effect}");
    }
    let topic = TOPICS.iter().find(|t| t.group == Some(*group));
    if let Some(topic) = topic {
        let _ = writeln!(out, "\nSee also: --help {}", topic.names[0]);
    }
}

/// What people and agents are likely to try, going by other programs.
const OTHER_NAMES: &[(&[&str], &str)] = &[
    (&["max-depth", "level", "levels", "maxdepth"], "-L"),
    (&["exclude", "ignore", "skip"], "-I"),
    (&["include", "glob", "pattern", "name", "ext", "type"], "-P"),
    (&["hidden", "all"], "-a"),
    (&["json"], "-J"),
    (&["xml"], "-X"),
    (&["html"], "-H"),
    (&["size", "sizes"], "-s"),
    (&["dirs-only", "directories"], "-d"),
    (&["output"], "-o"),
    (&["color", "colour"], "-C"),
    (&["no-color", "no-colour"], "-n"),
    (&["follow"], "-l"),
    (
        &[
            "callers",
            "calls",
            "uses",
            "usages",
            "usage",
            "references",
            "ref",
        ],
        "--refs",
    ),
    (
        &[
            "def",
            "define",
            "definition",
            "definitions",
            "function",
            "class",
            "symbols",
        ],
        "--symbol",
    ),
    (
        &["search", "text", "string", "regex", "find", "query"],
        "--grep",
    ),
    (
        &[
            "containing",
            "enclosing",
            "line",
            "lines",
            "context",
            "where",
        ],
        "--at",
    ),
    (
        &["head", "max", "max-lines", "max-count", "budget", "top"],
        "--limit",
    ),
    (&["source", "code", "show", "print"], "--body"),
    (&["documentation", "description", "docstring"], "--docs"),
    (&["language", "languages"], "--lang"),
    (&["kinds"], "--kind"),
    (&["signatures", "structure", "toc"], "--outline"),
    (&["stats", "overview", "describe"], "--summary"),
    (&["agent", "agents", "ai", "llm"], "--help agents"),
];

/// Suggests what to use instead of an option that does not exist.
pub fn suggest(name: &str) -> Option<String> {
    let bare = name.trim_start_matches('-').to_ascii_lowercase();
    let meant = OTHER_NAMES
        .iter()
        .find(|(names, _)| names.contains(&bare.as_str()));
    let meant = meant.map(|(_, option)| *option).or_else(|| {
        if bare.len() < 3 {
            return None;
        }
        let long = OPTIONS
            .iter()
            .filter_map(|o| Some((o.1, o.1.strip_prefix("--")?)));
        let near = long.filter_map(|(option, own)| {
            let distance = crate::outline::edits(&bare, own);
            (distance <= bare.len() / 3 || own.starts_with(&bare)).then_some((distance, option))
        });
        near.min().map(|(_, option)| option)
    })?;
    Some(if meant.contains(' ') {
        format!("Try {meant}")
    } else {
        format!("Did you mean {meant}? See --help {meant}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::{Kind, lang_names};

    fn help(subject: &str) -> String {
        about(&[subject.to_owned()]).unwrap()
    }

    #[test]
    fn everything_is_documented() {
        let all = help("all");
        for name in Kind::names().into_iter().chain(lang_names()) {
            assert!(all.contains(name), "{name} is missing");
        }
        // The usage lists every option, and is kept next to the parser's idea
        // of them by the test of the examples below.
        let clusters = USAGE.split_once("[-").unwrap().1.split_once(']').unwrap().0;
        let short = clusters.chars().map(|c| format!("-{c}"));
        let long = USAGE
            .split(['[', ']', ' ', '\n', '\t'])
            .filter(|w| w.starts_with("--"));
        for name in short.chain(long.map(str::to_owned)) {
            assert!(option(&name).is_some(), "{name} is missing");
        }
        for Entry(_, name, ..) in OPTIONS.iter().filter(|o| o.1.starts_with("--")) {
            assert!(USAGE.contains(name), "{name} is missing from the usage");
        }
    }

    #[test]
    fn the_start_is_short_and_leads_to_the_rest() {
        let overview = about(&[]).unwrap();
        assert!(overview.lines().count() <= 45);
        for topic in TOPICS {
            let name = topic.names[0];
            assert!(overview.contains(&format!("--help {name}")), "{name}");
        }
        assert!(help("agents").lines().count() <= 45);
        for topic in TOPICS {
            for line in help(topic.names[0]).lines() {
                assert!(line.chars().count() <= 88, "{line}");
            }
        }
    }

    /// Every command in the help has to be one that works.
    #[test]
    fn examples_are_valid() {
        let own = OPTIONS
            .iter()
            .flat_map(|o| o.4)
            .map(|(args, _)| (*args).to_owned());
        let pages = [OVERVIEW, AGENTS, SEARCH, PATTERNS].concat();
        let on_pages: Vec<String> = pages
            .lines()
            .filter_map(|line| line.split_once("tree-preview -"))
            .map(|(_, args)| format!("-{args}"))
            .collect();
        for example in own.chain(on_pages) {
            let args = split(&example);
            let args = args.into_iter().map(Into::into);
            if let Err(err) = crate::cli::parse(args) {
                panic!("{example}: {}", err.message);
            }
        }
    }

    /// Splits a command like a shell does, up to its end or what comes after it.
    fn split(command: &str) -> Vec<String> {
        let mut words = Vec::new();
        let mut word = String::new();
        let mut is_quoted = false;
        let command = command.split("   ").next().unwrap();
        for c in command.chars() {
            match c {
                '\'' => is_quoted = !is_quoted,
                ' ' if !is_quoted => words.push(std::mem::take(&mut word)),
                '|' | '<' if !is_quoted => break,
                c => word.push(c),
            }
        }
        words.push(word);
        words.retain(|word| !word.is_empty());
        words
    }

    #[test]
    fn subjects_are_found_by_any_name() {
        assert!(help("--refs").starts_with("--refs X,Y\n"));
        assert_eq!(help("refs"), help("--refs"));
        assert_eq!(help("L"), help("-L"));
        assert!(help("outline").contains("--detail"));
        assert!(help("--outline").starts_with("--outline\n"));
        let err = about(&["serch".to_owned()]).unwrap_err();
        assert!(err.contains("Topics: agents, search"), "{err}");
    }

    #[test]
    fn near_misses_are_corrected() {
        for (wrong, right) in [
            ("--max-depth", "-L"),
            ("--callers", "--refs"),
            ("--simbol", "--symbol"),
            ("--git-ignore", "--gitignore"),
            ("--sum", "--summary"),
        ] {
            let hint = suggest(wrong).unwrap_or_default();
            assert!(hint.contains(&format!("mean {right}?")), "{wrong}: {hint}");
        }
        assert_eq!(suggest("--xyzzy"), None);
        assert_eq!(suggest("-Z"), None);
    }
}
