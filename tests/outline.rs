//! Tests of the options that look inside files.

use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Runs in the directory of sample sources, returning the exit status and
/// everything printed.
fn run(args: &[&str]) -> (i32, String) {
    run_in(&fixtures().join("code"), args)
}

fn run_in(dir: &Path, args: &[&str]) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_tree-preview"))
        .args(args)
        .current_dir(dir)
        .env_remove("CLICOLOR_FORCE")
        .env_remove("TREE_CHARSET")
        // Locale-independent, so that the drawing characters are plain ASCII.
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    let mut text = String::from_utf8(output.stdout).unwrap();
    text.push_str(&String::from_utf8(output.stderr).unwrap());
    (output.status.code().unwrap(), text)
}

#[track_caller]
fn check(args: &[&str], expected: &str) {
    let (code, actual) = run(args);
    assert_eq!(actual.trim_end(), expected.trim(), "{args:?}");
    assert_eq!(code, 0);
}

/// Everything found in every supported language. After an intended change, run
/// with UPDATE_EXPECT=1 and review the difference.
#[test]
fn all_languages() {
    let (code, actual) = run(&["--detail"]);
    assert_eq!(code, 0);
    let file = fixtures().join("detail.txt");
    if std::env::var_os("UPDATE_EXPECT").is_some() {
        std::fs::write(&file, &actual).unwrap();
    }
    let expected = std::fs::read_to_string(&file).unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn details_are_hidden_by_default() {
    check(
        &["--outline", "sample.md", "sample.html"],
        "
sample.md
|-- # Title  [5-18]
|   |-- ## Install  [9-16]
|   |   `-- ### From source  [15-16]
|   `-- ## Usage *with* `code`  [17-18]
`-- # Setext Heading  [19-23]
    `-- ## Sub setext  [22-23]
sample.html
`-- <h1> Welcome home  [6-16]
    |-- <h2> Intro  [8-12]
    |   `-- <h3> Details & more  [10-12]
    `-- <h2> Contact  [13-16]

0 directories, 2 files, 10 symbols",
    );
    let (_, outline) = run(&["--outline"]);
    assert!(outline.contains("pub struct Cache"));
    assert!(!outline.contains("hits: u64"));
    assert!(!outline.contains("import"));
}

#[test]
fn kinds_keep_their_parents_and_drop_other_files() {
    check(
        &["--kind", "method", "--lang", "go,python", "--no-lines"],
        "
.
|-- sample.go
|   |-- type Handler interface
|   |   `-- Serve(w Writer, r *Request) error
|   `-- func (s *Server) Run(ctx Context) (err error)
`-- sample.py
    `-- class Client(Base, metaclass=Meta)
        |-- def __init__(self, url: str, *, verify: bool = True) -> None
        |-- def name(self) -> str
        `-- async def fetch(self, path: str, params: dict[str, Any] | None = None) -> bytes

1 directory, 2 files, 5 symbols",
    );
}

#[test]
fn symbols_bring_their_contents() {
    check(
        &["--symbol", "^cache$", "--ignore-case", "--lang", "rust"],
        "
.
`-- sample.rs
    |-- pub struct Cache<K, V> where K: Eq  [9-16]
    `-- impl<K: Eq, V> Cache<K, V>  [33-47]
        |-- pub fn new() -> Self  [34-38]
        `-- pub async fn fetch(&self, key: K, retries: u32) -> Result<V, String>  [40-46]

1 directory, 1 file, 4 symbols",
    );
}

#[test]
fn structural_matches_are_shown_in_context() {
    check(
        &["--ast", "console.log($$$)", "--symbol", "main|render"],
        "
.
|-- sample.js
|   `-- const render = async ({ name, age }) =>  [19-21]
|       `-- console.log(name, age);  [20]
`-- sample.ts
    `-- export default function main(argv: string[]): void  [45-47]
        `-- console.log(argv);  [46]

1 directory, 2 files, 2 symbols",
    );
    // A match that is a definition is not repeated below it.
    check(
        &["--ast", "export const $A = $B", "sample.ts"],
        "
sample.ts
`-- export const add = (a: number, b: number): number =>  [42]

0 directories, 1 file, 1 symbol",
    );
}

#[test]
fn depth_and_level_are_independent() {
    check(
        &["--outline", "--depth", "1", "-L", "1", "-P", "*.md|*.html"],
        "
.
|-- sample.html
|   `-- <h1> Welcome home  [6-16]
`-- sample.md
    |-- # Title  [5-18]
    `-- # Setext Heading  [19-23]

1 directory, 2 files, 3 symbols",
    );
}

#[test]
fn json_is_valid() {
    let (_, json) = run(&["-J", "--symbol", "^Client$", "--kind", "method"]);
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    let class = &json[0]["contents"][0]["contents"][0];
    assert_eq!(class["type"], "symbol");
    assert_eq!(class["kind"], "class");
    assert_eq!(class["name"], "Client");
    assert_eq!(class["contents"][1]["signature"], "def name(self) -> str");
    assert_eq!(class["contents"][1]["start"], 25);
    assert_eq!(json[1]["symbols"], 3);

    for args in [
        &["-J", "nope", "."][..],
        &["-J", "--detail", ".", "sample.c"],
    ] {
        serde_json::from_str::<serde_json::Value>(&run(args).1).unwrap();
    }
}

#[test]
fn mistakes_are_reported() {
    for (args, message) in [
        (&["--symbol", "("][..], "Invalid --symbol"),
        (&["--ast", "func ((("], "Invalid --ast"),
        (&["--depth", "0"], "Invalid --depth"),
        (&["--signature", "["], "Invalid --signature"),
        (&["--body"], "--body needs"),
        (&["--summary", "--flat"], "--summary cannot"),
    ] {
        let (code, text) = run(args);
        assert_eq!(code, 1);
        assert!(text.contains(message), "{text}");
    }
}

#[test]
fn hostile_files_are_survived() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &[u8]| std::fs::write(dir.path().join(name), text).unwrap();
    let nested = |open: &str, close: &str| {
        let mut text = open.repeat(20_000);
        text.push_str(&close.repeat(20_000));
        text
    };
    write("deep.rs", nested("mod a {", "}").as_bytes());
    write(
        "deep.html",
        ("<div>".repeat(2_000) + &"</div>".repeat(2_000)).as_bytes(),
    );
    write(
        "deep.py",
        format!("def f(x={}): pass", nested("(", ")")).as_bytes(),
    );
    write("latin1.py", b"def caf\xe9(): pass\n");
    write("broken.rs", b"fn ok() {}\nstruct {{{ fn (\n");
    write("escape.md", b"# red \x1b[31m\n");
    write("empty.rs", b"");

    let (code, text) = run_in(dir.path(), &["--outline"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("fn ok()"));
    assert!(text.contains("# red \\033[31m"));
}

#[test]
fn uses_show_the_whole_line() {
    check(
        &["--refs", "add", "--lang", "c,zig"],
        "
.
|-- sample.c
|   |-- int add(int a, int b)  [22]
|   `-- int main(int argc, char **argv)  [36-39]
|       `-- printf(\"%d\", add(1, 2));  [37]
`-- sample.zig
    |-- export fn add(a: i32, b: i32) i32  [27-29]
    `-- test \"adds\"  [35-37]
        `-- _ = add(1, 2);  [36]

1 directory, 2 files, 4 symbols",
    );
    // Comments and strings do not count as uses.
    let (code, _) = run(&["--refs", "Crate"]);
    assert_eq!(code, 1);
}

#[test]
fn names_can_be_qualified() {
    for (name, expected) in [
        ("Client.fetch", "sample.py:30-35: async def fetch"),
        ("^Cache::new$", "sample.rs:34-38: pub fn new"),
        ("^Server.Run$", "sample.go:40-43: func (s *Server) Run"),
        (
            "Widget::resize",
            "sample.cpp:33-35: void ui::Widget::resize",
        ),
    ] {
        let (code, text) = run(&["--flat", "--symbol", name]);
        assert_eq!(code, 0, "{name}");
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.starts_with(expected), "{text}");
    }
}

#[test]
fn bodies_are_printed_as_they_are() {
    check(
        &["--symbol", "Cache.new", "--body", "--doc", "sample.rs"],
        "
sample.rs  # Crate docs.
`-- impl<K: Eq, V> Cache<K, V>  [33-47]
    `-- pub fn new() -> Self  [34-38]
        34|     pub fn new() -> Self {
        35|         fn hidden() {}
        36|         hidden();
        37|         todo!()
        38|     }

0 directories, 1 file, 1 symbol",
    );
}

#[test]
fn flat_output_has_a_symbol_per_line() {
    check(
        &[
            "--flat",
            "--signature",
            r"\bBase\b",
            "--kind",
            "class",
            "--lang",
            "py,ts,rb",
        ],
        "
sample.py:17-38: class Client(Base, metaclass=Meta)
sample.py:37-38: class Config  [in Client]
sample.rb:10-38: class Runner < Base  [in Acme]
sample.ts:20-35: export class Service<T> extends Base implements IService",
    );
    check(
        &["--flat", "--symbol", "^Server$"],
        "sample.go:19-22: type Server struct",
    );
}

#[test]
fn summaries_take_one_line_per_file() {
    check(
        &["--summary", "-P", "*.py|*.cs|*.md"],
        "
.
|-- Sample.cs  (45 lines)  Acme.Tools, Runner, IRunner, Point, Size, Handler
|-- sample.md  (23 lines)  Title, Setext Heading
`-- sample.py  (42 lines)  Client, platform, main, MAX_RETRIES, lookup  # Module docs.

1 directory, 3 files",
    );
}

#[test]
fn finding_nothing_is_an_error_of_its_own() {
    let (code, text) = run(&["--symbol", "no_such_thing"]);
    assert_eq!(code, 1);
    assert!(text.contains("no matches in 28 searched files"), "{text}");
}

#[test]
fn definitions_among_the_uses_show_their_value() {
    let (_, text) = run(&["--flat", "--refs", "limit", "--lang", "dart,kotlin,zig"]);
    assert!(
        text.contains("sample.dart:3: const int limit = 3;"),
        "{text}"
    );
}

#[test]
fn fields_of_a_type_can_be_listed() {
    let fields = "sample.go:20: Addr string  [in Server]\nsample.go:21: port int  [in Server]";
    check(
        &[
            "--flat",
            "--kind",
            "field",
            "--symbol",
            r"^Server\.",
            "--lang",
            "go",
        ],
        fields,
    );
    let (_, text) = run(&[
        "--kind", "struct", "--symbol", "^Server$", "--detail", "--lang", "go",
    ]);
    assert!(text.contains("Addr string"), "{text}");
}

/// Line breaks of Windows make no difference.
#[test]
fn carriage_returns_are_ignored() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["sample.py", "sample.rs", "sample.md", "sample.go"] {
        let text = std::fs::read_to_string(fixtures().join("code").join(name)).unwrap();
        let crlf = dir.path().join(name);
        std::fs::write(crlf, text.replace('\n', "\r\n")).unwrap();
        for args in [
            &["--detail", "--doc", name][..],
            &["--symbol", ".", "--body", name],
            &["--summary", name],
        ] {
            assert_eq!(run_in(dir.path(), args), run(args), "{args:?}");
        }
    }
}

#[test]
fn scripts_are_recognised_by_their_first_line() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    write("run", "#!/usr/bin/env -S python3 -u\ndef main(): pass\n");
    write("start", "#!/bin/sh\nboot() { :; }\n");
    write("notes", "def main(): pass\n");
    let (_, text) = run_in(dir.path(), &["--outline", "--flat"]);
    assert_eq!(text, "run:2: def main()\nstart:2: boot()\n");
}

/// Without any of the outline options, files stay closed.
#[test]
fn plain_listing_is_unaffected() {
    let (_, text) = run(&["-P", "*.rs"]);
    assert_eq!(text, ".\n`-- sample.rs\n\n1 directory, 1 file\n");
}
