//! Compares our output with that of the real `tree`, byte for byte.
//!
//! Needs tree 2.3.2 on the PATH; see `.github/workflows/ci.yml` for getting it.
//! Without it the test is skipped, unless REQUIRE_TREE is set as it is in CI.

#![cfg(unix)]

use std::fs::{self, File, FileTimes};
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, UNIX_EPOCH};

const REFERENCE_VERSION: &str = "tree v2.3.2 ";

/// Option sets to compare, split on spaces. `%%` stands for a space.
///
/// Some behaviour of tree 2.3.2 looks like a bug, and is left out on purpose:
/// how it encodes names in URLs, links with `-H -f`, the total size that `--du`
/// reports, `--prune` keeping emptied directories with `--fromfile`, `--dirsfirst -U` crashing, half of the `--sort=bad` error
/// going to standard output, and stray line breaks in the JSON and XML of
/// arguments that do not exist.
const CASES: &[&str] = &[
    "",
    "t",
    "t/",
    "-a t",
    "-d t",
    "-ad t",
    "-f t/",
    "-f .",
    "-if t/a",
    "-iF t",
    "-F t t/run.sh",
    "-F t/dirln",
    "-L 1 t",
    "-L 2 t",
    "-La 1 t",
    "-L 0 t",
    "-L x t",
    "-L",
    "-P",
    "nope",
    "nope t",
    "t/big.bin",
    "t/ln",
    "t/dirln",
    "t/a t/B",
    "t/empty",
    "-- t/a",
    // Links
    "-l t",
    "-l loop",
    "-lF loop t",
    "-ld loop",
    "-x t",
    // Patterns
    "-P *.c t",
    "-P *.c -P big* t",
    "-P *.c|*.txt --prune t",
    "-P *.c --prune -L 2 t",
    "-P file[^2]* --prune t",
    "-P file1.c| --prune t",
    "-P a --matchdirs t",
    "-P a --matchdirs --prune t",
    "-P d* --matchdirs -d t",
    "-P y* --ignore-case t",
    "-P *.C -l t",
    "-d -P *.c t",
    "-I *.c|deep t",
    "-I a -I B t",
    "-I deep/ t",
    "-I y*|X* --ignore-case t",
    "-a -I .* t",
    "--prune t",
    "--prune -L 1 t",
    "--prune t/empty",
    "-d --prune t",
    "--gitignore g",
    "-a --gitignore g",
    "--gitignore g/sub",
    "--gitfile=rules g",
    "--gitfile rules --gitignore g",
    "--filelimit 2 t",
    "--filelimit 4 t",
    "--filelimit 2 many",
    "-P a/*.txt t",
    "-P t/a/*.txt --prune t",
    "-P **/deep/** t",
    "-P /t/run.sh t",
    "-I a/deep t",
    "-I **/file* t",
    // Names
    "-Q t",
    "-q t",
    "-N t",
    // Metadata
    "-p t",
    "-u t",
    "-g t",
    "-s t",
    "-h t",
    "-h sizes",
    "--si sizes",
    "-ps sizes",
    "-D t",
    "-cD t",
    "-D --timefmt %Y-%m-%d%%H t",
    "--timefmt=%Y t",
    "--inodes t",
    "--device t",
    "-pughsDF --inodes --device t",
    "--metafirst -s t",
    "--metafirst -pf t",
    "-p t/big.bin nope",
    "--du --noreport t",
    "--du -h --noreport t",
    "--du --si --noreport t sizes",
    "--du --prune -P *.c --noreport t",
    "--du --sort=size --noreport t",
    // Sorting
    "-r t",
    "-t t",
    "-tr t",
    "-tD times",
    "-v t",
    "-vr t",
    "-U t/B",
    "--sort name t",
    "--sort=size t sizes",
    "--sort=size -r t sizes",
    "--sort=version t",
    "--sort=none t/B",
    "--sort=ctime t/B",
    "--sort=mtime times",
    "--dirsfirst t",
    "--dirsfirst -r t",
    "--filesfirst t",
    "--filesfirst -r t",
    // Graphics
    "-i t",
    "-A t",
    "-S t",
    "--charset=ascii t",
    "--charset utf-8 t",
    "-X --charset=utf-8 t",
    "-C t",
    "-Cn t",
    "-nC t",
    "-n t",
    "-C modes",
    "-CFsQ t",
    "-CS t/a",
    "--noreport t t/a",
    "-A --charset=utf-8 t",
    "--charset=ANSI t",
    "--charset=cp437 t",
    "--charset=IBM850 t",
    "--compress 1 t",
    "--compress=2 t",
    "--compress 3 t",
    "--compress 2 -A t",
    "--compress 3 -J t",
    "--compress=1 -X t",
    "--hyperlink t",
    "--hyperlink t t/dirln",
    "--hyperlink --scheme=vscode:// --authority=file t",
    // HTML, apart from its header and footer
    "-H . --hintro=intro --houtro=outro t",
    "-H . --hintro=intro --houtro=outro",
    "-H http://x/y --hintro=intro --houtro=outro t t/a",
    "-H -http://x/y --hintro=intro --houtro=outro t",
    "-H . -C --hintro=intro --houtro=outro t",
    "-H . -psD --hintro=intro --houtro=outro t",
    "-H . --nolinks --hintro=intro --houtro=outro t",
    "-H . --charset=utf-8 --info --hintro=intro --houtro=outro notes",
    // Structured formats
    "-J t",
    "-Js t",
    "-Jh sizes",
    "-Jpug t/a/deep",
    "-Jf t",
    "-Jd t",
    "-J -L 1 t",
    "-J t t/a",
    "-J --noreport t",
    "-JD t/dirln",
    "-X t",
    "-Xs t",
    "-Xh sizes",
    "-Xpug t/a",
    "-Xf t",
    "-Xd t",
    "-X -L 1 t t/a",
    "-X --noreport t",
    "-iJ t",
    "-iX t",
    // Comments
    "--info notes",
    "--info notes/sub",
    "--info --charset=utf-8 notes",
    "--info --metafirst -s notes",
    "--info -J notes",
    "--info -X notes",
    "--infofile=comments notes",
    // Condensed directories
    "--condense t",
    "--condense nested",
    "--condense -J nested",
    "--condense -f nested",
    // Options that take each other back
    "--opt-toggle -a -a t",
    "--opt-toggle -s -s -p t",
    // Paths from files
    "--fromfile list",
    "--fromfile .",
    "--fromfile",
    "--fromfile -d list",
    "--fromfile -L 1 list",
    "--fromfile -f list",
    "--fromfile -I c list",
    "--fromfile -J list",
    "--fromfile --dirsfirst -F list",
    "--fromfile --fflinks links",
    "--fromfile links",
    "--fromtabfile tabs",
    "--fromtabfile -J tabs",
];

const LIST: &str =
    "src/main.c\nsrc/.hidden/x\nsrc/sub/b.c\nz\n./q/r\nsrc/main.c\n/abs/x\nd/\n.top\n";

fn fixture(root: &Path) {
    let dir = |p: &str| fs::create_dir_all(root.join(p)).unwrap();
    let file = |p: &str, size: usize| fs::write(root.join(p), vec![b'x'; size]).unwrap();
    let mode = |p: &str, mode| {
        fs::set_permissions(root.join(p), fs::Permissions::from_mode(mode)).unwrap();
    };

    for d in ["t/a/deep/er", "t/B", "t/_c", "t/empty", "t/.hid"] {
        dir(d);
    }
    for f in [
        "t/a/x.txt",
        "t/a/Y.txt",
        "t/B/file1.c",
        "t/B/file2.c",
        "t/B/file10.c",
        "t/.dot",
        "t/.hid/in",
        "t/_c/sp ace",
        "t/é.md",
        "t/run.sh",
        "t/back\\slash",
        "t/quo\"te",
        "t/am&p<>",
    ] {
        file(f, 0);
    }
    file("t/tab\tname", 3);
    file("t/big.bin", 5000);
    file("t/a/deep/huge.tar", 3_000_000);
    mode("t/run.sh", 0o755);
    symlink("a/x.txt", root.join("t/ln")).unwrap();
    symlink("run.sh", root.join("t/lnexec")).unwrap();
    symlink("a", root.join("t/dirln")).unwrap();
    symlink("nope", root.join("t/broken")).unwrap();
    assert!(
        Command::new("mkfifo")
            .arg(root.join("t/pipe"))
            .status()
            .unwrap()
            .success()
    );

    dir("loop/d");
    symlink("..", root.join("loop/d/up")).unwrap();
    symlink("../t/a", root.join("loop/other")).unwrap();

    for d in ["g/sub/x", "g/build", "g/node_modules"] {
        dir(d);
    }
    for f in [
        "g/a.log",
        "g/main.c",
        "g/build/o",
        "g/sub/a.log",
        "g/sub/keep.log",
        "g/sub/x/b.o",
        "g/sub/build",
    ] {
        file(f, 0);
    }
    fs::write(root.join("g/.gitignore"), "# comment\n*.log\nbuild/\n").unwrap();
    fs::write(root.join("g/sub/.gitignore"), "!keep.log\nx/*.o\n").unwrap();
    fs::write(root.join("rules"), "main.c\n").unwrap();

    dir("sizes");
    for n in [
        0, 999, 1000, 1023, 1024, 10188, 10239, 10240, 52000, 1047552, 1048575, 10485760,
    ] {
        file(&format!("sizes/f{n}"), n);
    }

    dir("times");
    for (name, seconds) in [
        ("a", 1_600_000_000),
        ("b", 1_500_000_000),
        ("c", 4_000_000_000),
    ] {
        file(&format!("times/{name}"), 0);
        let time = UNIX_EPOCH + Duration::from_secs(seconds);
        File::options()
            .write(true)
            .open(root.join("times").join(name))
            .unwrap()
            .set_times(FileTimes::new().set_modified(time))
            .unwrap();
    }

    for d in ["modes/tw", "modes/ow", "modes/st"] {
        dir(d);
    }
    for f in [
        "modes/su",
        "modes/sg",
        "modes/x.TAR",
        "modes/y.tar.gz",
        "modes/ex.tar",
    ] {
        file(f, 0);
    }
    mode("modes/tw", 0o1777);
    mode("modes/ow", 0o777);
    mode("modes/st", 0o1755);
    mode("modes/su", 0o4644);
    mode("modes/sg", 0o2644);
    mode("modes/ex.tar", 0o755);

    for d in ["notes/sub", "nested/one/two/three", "nested/x/y", "many/in"] {
        dir(d);
    }
    for f in [
        "notes/a.c",
        "notes/b.c",
        "notes/sub/c",
        "nested/one/two/three/f",
        "nested/x/y/g",
        "nested/x/h",
        "many/in/a",
        "many/in/b",
        "many/in/c",
    ] {
        file(f, 0);
    }
    for (name, text) in [
        (
            "notes/.info",
            "# ignored\na.c\n\tOne line\nb.c\nsub\n\tFirst <line>\n\tSecond\n",
        ),
        (
            "notes/sub/.info",
            "c\n\tFirst\n\tSecond\n\tThird\n\tFourth\n",
        ),
        ("comments", "*.c\n\tC source\n"),
        ("intro", "<p>\n"),
        ("outro", "</p>\n"),
        ("links", "a -> b\nd/e\nd/l -> ../a\n"),
        ("tabs", "a\n\tb\n\t\tc\n\td\ne\n"),
        ("list", LIST),
    ] {
        fs::write(root.join(name), text).unwrap();
    }
}

struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn run(program: &str, args: &[String], dir: &Path, env: &[(&str, &str)]) -> Run {
    let mut child = Command::new(program)
        .args(args)
        .current_dir(dir)
        .env_clear()
        .envs(env.iter().copied())
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Not everything reads its input, so writing it may fail.
    let _ = child.stdin.take().unwrap().write_all(LIST.as_bytes());
    let output = child.wait_with_output().unwrap();
    // Lossless enough to compare, and readable on failure.
    let show = |bytes: &[u8]| bytes.escape_ascii().to_string().replace("\\n", "\n");
    Run {
        code: output.status.code(),
        stdout: show(&output.stdout),
        stderr: show(&output.stderr),
    }
}

#[test]
fn matches_the_real_tree() {
    let version = Command::new("tree").arg("--version").output();
    let is_reference = version.is_ok_and(|v| v.stdout.starts_with(REFERENCE_VERSION.as_bytes()));
    if !is_reference {
        assert!(
            std::env::var_os("REQUIRE_TREE").is_none(),
            "{REFERENCE_VERSION}is required"
        );
        eprintln!("skipped: {REFERENCE_VERSION}is not installed");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path());
    let environments: &[&[(&str, &str)]] = &[
        &[("LC_ALL", "C.UTF-8")],
        &[("LC_ALL", "C")],
        &[
            ("LC_ALL", "C.UTF-8"),
            (
                "LS_COLORS",
                "di=01;34:ln=target:or=31:mi=41:su=1:tw=2:ow=3:st=4:ex=32:*.txt=33:*.md=35",
            ),
            ("CLICOLOR_FORCE", "1"),
            ("TERM", "xterm"),
        ],
        &[("LC_ALL", "C.UTF-8"), ("TERM", "xterm")],
    ];

    let mut failures = Vec::new();
    for env in environments {
        for case in CASES {
            let args: Vec<String> = case
                .split_terminator(' ')
                .map(|a| {
                    if case.contains("%%") {
                        a.replace("%%", " %")
                    } else {
                        a.to_owned()
                    }
                })
                .collect();
            let expected = run("tree", &args, dir.path(), env);
            let actual = run(env!("CARGO_BIN_EXE_tree-preview"), &args, dir.path(), env);
            // Bytes from 0x80 on are extended to negative numbers.
            let expected = Run {
                stdout: expected.stdout.replace("%FFFFFF", "%"),
                ..expected
            };
            let same_error = expected.stderr.replace("tree: ", "tree-preview: ") == actual.stderr;
            if expected.code != actual.code || expected.stdout != actual.stdout || !same_error {
                failures.push(format!(
                    "## tree {case}   {env:?}\n--- expected ({:?})\n{}{}--- actual ({:?})\n{}{}",
                    expected.code,
                    expected.stdout,
                    expected.stderr,
                    actual.code,
                    actual.stdout,
                    actual.stderr,
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences\n\n{}",
        failures.len(),
        failures.join("\n")
    );
}
