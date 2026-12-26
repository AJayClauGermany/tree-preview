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
    `-- @decorated(option=1) class Client(Base, metaclass=Meta)
        |-- def __init__(self, url: str, *, verify: bool = True) -> None
        |-- @property def name(self) -> str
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
    |-- #[derive(Debug)] pub struct Cache<K, V> where K: Eq  [9-16]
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
        (&["--summary", "--refs", "x"], "--summary cannot"),
        (&["--limit", "x"], "Invalid --limit"),
        (&["--grep", "("], "Invalid --grep"),
        (&["--at", "sample.rs"], "must be FILE:LINE"),
        (&["--at", "nope.rs:3"], "nope.rs: no such file"),
        (&["--exclude", "x"], "hint: Did you mean -I?"),
        (&["--help", "nonsense"], "Topics: agents"),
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
sample.py:17-38: @decorated(option=1) class Client(Base, metaclass=Meta)
sample.py:37-38: class Config  [in Client]
sample.rb:10-38: class Runner < Base  [in Acme]
sample.ts:20-35: @Component({ selector: \"app\" }) export class Service<T> extends Base implements IService",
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
    let verdict = "no matches in 28 searched files";
    assert!(text.contains(&format!("0 symbols: {verdict}\n")), "{text}");
    // Once, wherever it is.
    for args in [&["--flat"][..], &["-J"], &["--noreport"], &[]] {
        let (_, text) = run(&[&["--symbol", "no_such_thing"], args].concat());
        assert_eq!(text.matches(verdict).count(), 1, "{text}");
    }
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

/// Files are only parsed if they may contain what is searched for. This build of
/// the program fails if that would have missed something.
#[test]
fn every_symbol_is_found_by_its_name() {
    fn collect(value: &serde_json::Value, names: &mut Vec<String>) {
        for item in value.as_array().into_iter().flatten() {
            if let Some(signature) = item["signature"].as_str() {
                names.push(item["name"].as_str().unwrap().to_owned());
                names.push(signature.to_owned());
            }
            collect(&item["contents"], names);
        }
    }
    let files = std::fs::read_dir(fixtures().join("code")).unwrap();
    let files: Vec<_> = files.map(|f| f.unwrap().file_name()).collect();
    std::thread::scope(|scope| {
        for files in files.chunks(files.len().div_ceil(4)) {
            scope.spawn(move || {
                for file in files {
                    let file = file.to_str().unwrap();
                    let json = serde_json::from_str(&run(&["-J", "--detail", file]).1).unwrap();
                    let mut texts = Vec::new();
                    collect(&json, &mut texts);
                    for (i, text) in texts.iter().enumerate() {
                        let option = ["--symbol", "--signature"][i % 2];
                        let exact = format!("^{}$", regex::escape(text));
                        let (code, found) = run(&[option, &exact, file]);
                        assert_eq!(code, 0, "{file}: {option} {exact}\n{found}");
                    }
                }
            });
        }
    });
}

#[test]
fn text_is_found_in_any_file() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &[u8]| std::fs::write(dir.path().join(name), text).unwrap();
    write(
        "a.rs",
        b"// needle one\nfn f() {\n    // a needle\n    g(\"Needle\");\n}\nfn needle() {}\n",
    );
    write("notes.txt", b"no\r\nthe needle\r\n");
    write("binary.dat", b"needle\0\n");
    let (code, text) = run_in(dir.path(), &["--grep", "needle"]);
    assert_eq!(code, 0);
    assert_eq!(
        text,
        "
.
|-- a.rs
|   |-- // needle one  [1]
|   |-- fn f()  [2-5]
|   |   `-- // a needle  [3]
|   `-- fn needle()  [6]
`-- notes.txt
    `-- the needle  [2]

1 directory, 2 files, 4 symbols
"
        .trim_start()
    );
    let flat = |args: &[&str]| run_in(dir.path(), &[&["--flat", "--grep"], args].concat()).1;
    assert_eq!(flat(&["Needle"]), "a.rs:4: g(\"Needle\");  [in f]\n");
    assert_eq!(flat(&["NEEDLE", "--ignore-case"]).lines().count(), 5);
    assert_eq!(flat(&["needle", "--lang", "rust"]).lines().count(), 3);
    assert_eq!(flat(&["needle", "--symbol", "^f$"]).lines().count(), 1);
}

#[test]
fn lines_are_shown_with_what_they_are_part_of() {
    check(
        &["--at", "sample.rs:36", "sample.rs:2"],
        "
sample.rs
|-- use std::collections::HashMap  [2]
`-- impl<K: Eq, V> Cache<K, V>  [33-47]
    `-- pub fn new() -> Self  [34-38]
        `-- hidden();  [36]

0 directories, 1 file, 2 symbols",
    );
    let (_, body) = run(&["--at", "sample.rs:36", "--body", "--flat", "."]);
    assert!(body.starts_with("sample.rs:34-38: pub fn new()"), "{body}");
    assert_eq!(body.lines().count(), 6);
}

/// Runs with the output of another program as input.
fn pipe(dir: &Path, input: &str, args: &[&str]) -> (i32, String) {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_tree-preview"))
        .args(args)
        .current_dir(dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take();
    stdin.unwrap().write_all(input.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    let text = [output.stdout, output.stderr].concat();
    (
        output.status.code().unwrap(),
        String::from_utf8(text).unwrap(),
    )
}

#[test]
fn places_are_read_from_other_programs() {
    let dir = fixtures().join("code");
    let args = ["--at", "-", "--flat"];
    let grep = "sample.rs:36:        hidden();\nBinary file x matches\nsample.go:41:\tx\n";
    let (code, text) = pipe(&dir, grep, &args);
    assert_eq!(code, 0);
    assert!(
        text.contains("sample.rs:36: hidden();  [in Cache.new]"),
        "{text}"
    );
    assert!(text.contains("[in Server.Run]"), "{text}");

    // The change is on line 36, where the context starts on line 34.
    let diff = "\
diff --git a/sample.rs b/sample.rs
--- a/sample.rs
+++ b/sample.rs
@@ -34,5 +34,5 @@ impl
     pub fn new() -> Self {
         fn hidden() {}
-        shown();
+        hidden();
         todo!()
     }
";
    let (code, text) = pipe(&dir, diff, &args);
    assert_eq!((code, text.lines().count()), (0, 1), "{text}");
    assert!(text.starts_with("sample.rs:34-38: pub fn new()"), "{text}");

    let (code, text) = pipe(&dir, "nothing\n", &args);
    assert_eq!(code, 1);
    assert!(text.contains("nothing like FILE:LINE"), "{text}");
}

#[test]
fn limits_leave_an_overview() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    for i in 0..9 {
        write(&format!("a/{i}.rs"), "fn a() {}\nfn b() {}\n");
        write(&format!("{i}.txt"), "");
    }
    write("z/one/lib.rs", "//! About one.\nfn c() {}\n");
    let run = |args: &[&str]| run_in(dir.path(), args);
    // Directories first, and the rest is counted. The totals stay the same.
    let (_, text) = run(&["--limit", "6"]);
    assert_eq!(
        text,
        "
.
|-- 0.txt
|-- 1.txt
|-- a  [+9 files]
|-- z  [+1 directory, 1 file]
`-- ... and 7 files more

4 directories, 19 files
"
        .trim_start()
    );
    for limit in 1..60 {
        let limit = limit.to_string();
        for args in [
            &["--limit", &limit][..],
            &["--limit", &limit, "--kind", "fn"],
        ] {
            let (code, text) = run(args);
            assert_eq!(code, 0);
            // The report takes two more lines.
            assert!(
                text.lines().count() <= limit.parse::<usize>().unwrap() + 2,
                "{text}"
            );
        }
    }
    let (_, text) = run(&["--limit", "3", "--flat", "--kind", "fn"]);
    assert_eq!(text.lines().count(), 4);
    assert!(
        text.contains("hint: 16 more results in 9 files, from a"),
        "{text}"
    );
    let (_, json) = run(&["-J", "--limit", "6", "--kind", "fn"]);
    serde_json::from_str::<serde_json::Value>(&json).unwrap();
    assert!(
        json.contains("\"omitted\":{\"directories\":0,\"files\":"),
        "{json}"
    );

    // Directories that are not opened say what they are for.
    let (_, text) = run(&["--summary", "-L", "1", "z"]);
    assert!(text.contains("`-- one  [+1 file]  # About one."), "{text}");
    let (_, text) = run(&["--summary", "--flat", "z"]);
    assert!(
        text.contains("lib.rs:  (2 lines)  c  # About one."),
        "{text}"
    );

    // The largest files, wherever they are.
    write("a/x/big.txt", &"x".repeat(5000));
    let (_, text) = run(&["--summary", "--flat", "-s", "--sort=size", "--limit", "2"]);
    let text = text.replace('\\', "/");
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines[0], "a/x/big.txt: [       5000]");
    assert!(
        lines[1].starts_with("z/one/lib.rs: [         25]  (2 lines)"),
        "{text}"
    );
    assert_eq!(lines[2], "hint: 18 more files");
    assert_eq!(run(&["--limit", "0"]), run(&[]));
}

#[test]
fn failed_searches_say_what_to_do() {
    for (args, hint) in [
        (&["--symbol", "^fech$"][..], "there is fetch"),
        (&["--symbol", "printf"], "--refs finds uses"),
        (&["--refs", "Crate"], "which --grep finds"),
        (
            &["--refs", "xyzzyx"],
            "do not contain it, not even in comments",
        ),
        (&["--refs", "ma.*"], "exact names"),
        (&["--grep", r"zzz\|yyy"], "without backslashes"),
        (
            &["--kind", "trait", "sample.go"],
            "are function, method, struct",
        ),
        (&["--symbol", "x", "../detail.txt"], "supported language"),
        (&["--outline", "nope"], "there is no `nope' here"),
    ] {
        let (code, text) = run(args);
        assert_ne!(code, 0, "{args:?}");
        let hints: Vec<_> = text.lines().filter(|l| l.starts_with("hint: ")).collect();
        assert_eq!(hints.len(), 1, "{text}");
        assert!(hints[0].contains(hint), "{text}");
    }
    // Nothing of that when all is well.
    let (_, text) = run(&["--refs", "add"]);
    assert!(!text.contains("hint:"), "{text}");
}

#[test]
fn ignored_files_are_pointed_out() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("out/deep")).unwrap();
    std::fs::write(dir.path().join(".gitignore"), "/out\n").unwrap();
    for i in 0..60 {
        std::fs::write(dir.path().join(format!("out/deep/{i}.py")), "").unwrap();
    }
    let hint = "hint: git ignores 60 of these 60 files";
    assert!(run_in(dir.path(), &["--outline"]).1.contains(hint));
    assert!(
        !run_in(dir.path(), &["--outline", "--gitignore"])
            .1
            .contains("hint")
    );
    // The plain listing is that of tree.
    assert!(!run_in(dir.path(), &[]).1.contains("hint"));
}

#[test]
fn decorators_are_part_of_what_they_decorate() {
    let dir = tempfile::tempdir().unwrap();
    let source = "\
/// Keeps things.
#[derive(Debug)]
#[cfg(any(
    unix, // most
    windows,
))]
#[allow(dead_code)]
pub struct A {
    #[serde(default)]
    a: u8,
}
";
    std::fs::write(dir.path().join("a.rs"), source).unwrap();
    let source = "\
@app.route(\"/x\",
           methods=[\"GET\"])
@login
def index(): return app

class A:
    @property
    def size(self): pass
";
    std::fs::write(dir.path().join("a.py"), source).unwrap();
    let source = "\
class A {
  @override
  void m() {}
  @Key(name: 'b')
  final int b = 1;
}
";
    std::fs::write(dir.path().join("a.dart"), source).unwrap();

    let shows = |args: &[&str], expected: &str| {
        let (code, text) = run_in(dir.path(), &[args, &["--flat"]].concat());
        assert_eq!(text.trim_end(), expected.trim(), "{args:?}");
        assert_eq!(code, 0);
    };
    shows(
        &["--outline"],
        "
a.dart:1-6: class A
a.dart:3: @override void m()  [in A]
a.py:4: @app.route(\"/x\", methods=[\"GET\"]) @login def index()
a.py:6-8: class A
a.py:8: @property def size(self)  [in A]
a.rs:8-11: #[derive(Debug)] #[cfg(any(unix, windows))] pub struct A",
    );
    // With what is only for the compiler.
    shows(
        &["--symbol", "^A$", "--detail", "a.rs"],
        "a.rs:8-11: #[derive(Debug)] #[cfg(any(unix, windows))] #[allow(dead_code)] pub struct A",
    );
    // Searches may be about either, or both.
    for signature in ["@property", "^def size", "@property def"] {
        shows(
            &["--signature", signature],
            "a.py:8: @property def size(self)  [in A]",
        );
    }
    // Lines and names on a decorator belong to what comes after it.
    let index = "a.py:4: @app.route(\"/x\", methods=[\"GET\"]) @login def index()";
    for args in [
        &["--at", "a.py:2"][..],
        &["--refs", "login"],
        &["--grep", "@login"],
    ] {
        shows(args, index);
    }
    shows(
        &["--refs", "serde"],
        "a.rs:10: #[serde(default)] a: u8  [in A]",
    );

    let (_, json) = run_in(dir.path(), &["--signature", "derive", "-J"]);
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    let symbol = &json[0]["contents"][0]["contents"][0];
    assert_eq!(symbol["signature"], "pub struct A");
    assert_eq!(symbol["decorators"][0], "#[derive(Debug)]");
}

/// `--doc` has the first sentence, `--docs` everything.
#[test]
fn documentation_is_told_apart_from_other_comments() {
    let dir = tempfile::tempdir().unwrap();
    let docs = |name: &str, source: &str| {
        std::fs::write(dir.path().join(name), source).unwrap();
        let args = ["--flat", "--no-lines", "--outline", name];
        ["--doc", "--docs"].map(|option| {
            let (code, text) = run_in(dir.path(), &[&args[..], &[option]].concat());
            assert_eq!(code, 0, "{text}");
            text.replace(&format!("{name}: "), "")
        })
    };
    let rust = "\
// TODO: split
/// Adds.  It
/// really does.
///
/// ```
///     indented
/// ```
#[inline]
// SAFETY: none needed
fn add() {}
// TODO: write
fn todo() {}
// Ordinary.
fn plain() {}
int y; /* trailing */
fn after() {}
";
    let [short, long] = docs("a.rs", rust);
    let rest = "fn todo()\nfn plain()  # Ordinary.\nfn after()\n";
    assert_eq!(short, format!("fn add()  # Adds.\n{rest}"));
    let text = "    Adds.  It\n    really does.\n\n    ```\n        indented\n    ```\n";
    assert_eq!(long, format!("fn add()\n{text}{rest}"));

    for (name, source, expected) in [
        (
            "a.ts",
            "/**\n * Gets.\n *\n * @param x it\n *   more\n */\n// eslint-disable-next-line\nfunction f(x) {}\n",
            "function f(x)\n    Gets.\n\n    @param x it\n      more\n",
        ),
        (
            "a.go",
            "package a\n\n// F runs.\n//\n//\tcode()\n//\n//go:noinline\nfunc F() {}\n",
            "func F()\n    F runs.\n\n    \tcode()\n",
        ),
        (
            "a.py",
            "def f():\n    \"\"\"Runs.\n\n    Args:\n        x: it\n    \"\"\"\n",
            "def f()\n    Runs.\n\n    Args:\n        x: it\n",
        ),
        (
            "a.ex",
            "@doc \"\"\"\nRuns.\n\n    iex> f()\n\"\"\"\n@spec f() ::\n  atom\ndef f(), do: 1\ndef g(), do: 1\n",
            "def f()\n    Runs.\n\n        iex> f()\ndef g()\n",
        ),
        (
            "a.hs",
            "{-| Runs.\n\n    More.\n-}\nf :: Int\nf = 1\n",
            "f :: Int\n    Runs.\n\n    More.\n",
        ),
        (
            "a.cs",
            "/// <summary>\n/// Runs.\n/// </summary>\n/// <returns>x</returns>\n[Pure]\nclass F {}\n",
            "[Pure] class F\n    Runs.\n    <returns>x</returns>\n",
        ),
    ] {
        assert_eq!(docs(name, source)[1], expected, "{name}");
    }
}

#[test]
fn documentation_fits_into_limits() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = "//! Line.\n".repeat(50);
    for name in ["a", "b", "c"] {
        source += &format!("{}fn {name}() {{}}\n", "/// Text.\n".repeat(20));
    }
    std::fs::write(dir.path().join("a.rs"), source).unwrap();
    for limit in [1, 2, 3, 5, 10, 30, 60, 200] {
        let args = ["--outline", "--docs", "--noreport", "a.rs", "--limit"];
        let (_, text) = run_in(dir.path(), &[&args[..], &[&limit.to_string()]].concat());
        assert!(text.lines().count() <= limit, "{limit}: {text}");
    }
}
