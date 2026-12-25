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

1 directory, 2 files, 7 symbols",
    );
}

#[test]
fn symbols_bring_their_contents() {
    check(
        &["--symbol", "^cache$", "--ignore-case"],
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
|       `-- console.log(name, age)  [20]
`-- sample.ts
    `-- export default function main(argv: string[]): void  [45-47]
        `-- console.log(argv)  [46]

1 directory, 2 files, 4 symbols",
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
    assert_eq!(json[1]["symbols"], 4);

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

/// Without any of the outline options, files stay closed.
#[test]
fn plain_listing_is_unaffected() {
    let (_, text) = run(&["-P", "*.rs"]);
    assert_eq!(text, ".\n`-- sample.rs\n\n1 directory, 1 file\n");
}
