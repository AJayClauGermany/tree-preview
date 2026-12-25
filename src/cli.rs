//! Command line parsing.
//!
//! This is hand-rolled rather than built on an argument-parsing crate because
//! `tree` has its own conventions that scripts rely on: `-h` means "human
//! sizes", and clustered short options take their values from the *following*
//! arguments (`tree -LP 2 '*.rs'`).

use std::ffi::{OsStr, OsString};

use crate::outline::{Kind, OutlineOptions};
use crate::sys;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortBy {
    #[default]
    Name,
    Version,
    Size,
    Mtime,
    Ctime,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Text,
    Json,
    Xml,
    Html,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lines {
    /// Pick from the charset.
    #[default]
    Auto,
    /// `-i`
    None,
    /// `-A`
    Ansi,
    /// `-S`
    Cp437,
}

/// `-H`, and the options that go with it.
#[derive(Debug, Default)]
pub struct HtmlOptions {
    /// What the links start with.
    pub base: String,
    /// Leave the name of the listed directory out of the links.
    pub strip_root: bool,
    pub title: Option<String>,
    pub no_links: bool,
    pub intro: Option<OsString>,
    pub outro: Option<OsString>,
}

/// `--hyperlink`, and the options that go with it.
#[derive(Debug, Default)]
pub struct LinkOptions {
    pub enabled: bool,
    pub scheme: Option<String>,
    pub authority: Option<String>,
}

/// Where `--fromfile` and its variants find the structure in their input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListFormat {
    /// One path per line.
    Paths,
    /// One name per line, indented by tabs.
    Tabs,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorWhen {
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Debug, Default)]
pub struct Options {
    pub roots: Vec<OsString>,

    // Listing
    pub all: bool,
    pub dirs_only: bool,
    pub follow_links: bool,
    pub full_path: bool,
    pub one_filesystem: bool,
    pub level: Option<usize>,
    pub include: Vec<OsString>,
    pub exclude: Vec<OsString>,
    pub gitignore: bool,
    pub gitfiles: Vec<OsString>,
    pub ignore_case: bool,
    pub match_dirs: bool,
    pub prune: bool,
    pub file_limit: Option<usize>,
    pub from_file: Option<ListFormat>,
    /// `--fflinks`
    pub list_links: bool,
    /// `--info`
    pub info: bool,
    pub info_files: Vec<OsString>,
    pub condense: bool,
    pub output: Option<OsString>,

    // Per-entry metadata
    pub question_marks: bool,
    pub raw_names: bool,
    pub quote: bool,
    pub perms: bool,
    pub user: bool,
    pub group: bool,
    pub size: bool,
    pub human: bool,
    pub si: bool,
    pub du: bool,
    pub date: bool,
    pub time_format: Option<OsString>,
    pub classify: bool,
    pub inodes: bool,
    pub device: bool,

    // Sorting
    pub sort: SortBy,
    pub use_ctime: bool,
    pub reverse: bool,
    pub dirs_first: bool,
    pub files_first: bool,

    // Presentation
    pub format: Format,
    pub lines: Lines,
    /// `--compress`, as the number of columns to save.
    pub compress: usize,
    /// Leave out the space between the lines and the names.
    pub tight: bool,
    pub html: HtmlOptions,
    pub hyperlink: LinkOptions,
    /// Follow the conventions of the `tree` of Windows.
    pub dos: bool,
    pub charset: Option<OsString>,
    pub color: ColorWhen,
    pub meta_first: bool,
    pub no_report: bool,

    /// Set when any of the options that look inside files was given.
    pub outline: Option<OutlineOptions>,
}

impl Options {
    /// Whether tree would read everything before printing anything, which has
    /// an influence on what `-P` applies to.
    pub fn needs_full_tree(&self) -> bool {
        self.du || self.prune || self.match_dirs || self.condense || self.from_file.is_some()
    }
}

#[derive(Debug)]
pub enum Command {
    Run(Box<Options>),
    Help,
    Version,
}

#[derive(Debug, PartialEq, Eq)]
pub struct UsageError {
    pub message: String,
    pub show_usage: bool,
}

fn error(message: impl Into<String>) -> UsageError {
    UsageError {
        message: message.into(),
        show_usage: false,
    }
}

/// `tree` options that are recognised but deliberately rejected. Failing beats
/// silently printing something other than what was asked for.
const UNSUPPORTED: &[&str] = &["-R", "--acl", "--selinux"];

fn check_available(option: &str) -> Result<(), UsageError> {
    if sys::UNAVAILABLE.contains(&option) {
        return Err(error(format!(
            "The `{option}' option is not available on this system."
        )));
    }
    Ok(())
}

fn check_supported(option: &str) -> Result<(), UsageError> {
    if UNSUPPORTED.contains(&option) {
        return Err(error(format!(
            "The `{option}' option of tree is not supported yet."
        )));
    }
    Ok(())
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command, UsageError> {
    let mut args = args.into_iter();
    let mut o = Options::default();
    // `--opt-toggle` makes options undo themselves when repeated.
    let mut toggle = false;

    while let Some(arg) = args.next() {
        let bytes = arg.as_encoded_bytes();
        if cfg!(windows) && bytes.eq_ignore_ascii_case(b"/?") {
            return Ok(Command::Help);
        }
        if bytes == b"--" {
            o.roots.extend(args);
            break;
        } else if let Some(long) = bytes.strip_prefix(b"--") {
            match parse_long(long, &mut args, &mut o, &mut toggle)? {
                Some(command) => return Ok(command),
                None => continue,
            }
        } else if bytes.len() > 1 && bytes[0] == b'-' {
            parse_cluster(&bytes[1..], &mut args, &mut o, toggle)?;
        } else if cfg!(windows) && parse_dos(bytes, &mut o) {
            continue;
        } else {
            o.roots.push(arg);
        }
    }

    if o.roots.is_empty() {
        o.roots.push(".".into());
    }
    Ok(Command::Run(Box::new(o)))
}

/// Parses the options that the `tree` of Windows has. Returns whether it was one.
///
/// Any of them switches to its conventions, where files are only listed when
/// asked for.
fn parse_dos(arg: &[u8], o: &mut Options) -> bool {
    match arg {
        b"/f" | b"/F" => {
            o.dos = true;
            o.dirs_only = false;
        }
        b"/a" | b"/A" => {
            o.dirs_only |= !o.dos;
            o.dos = true;
            o.charset = Some("ascii".into());
        }
        _ => return false,
    }
    true
}

fn parse_level(value: &OsStr) -> Result<usize, UsageError> {
    parse_number(value).ok_or_else(|| error("Invalid level, must be greater than 0."))
}

/// A strictly positive integer.
fn parse_number(value: &OsStr) -> Option<usize> {
    value.to_str()?.parse().ok().filter(|&n| n > 0)
}

fn parse_cluster(
    cluster: &[u8],
    args: &mut impl Iterator<Item = OsString>,
    o: &mut Options,
    toggle: bool,
) -> Result<(), UsageError> {
    let on = |flag: &mut bool| *flag = !(toggle && *flag);
    let mut i = 0;
    while i < cluster.len() {
        let c = cluster[i] as char;
        i += 1;
        let mut value = || {
            args.next()
                .ok_or_else(|| error(format!("Missing argument to -{c} option.")))
        };
        check_available(&format!("-{c}"))?;
        match c {
            'a' => on(&mut o.all),
            'd' => on(&mut o.dirs_only),
            'l' => on(&mut o.follow_links),
            'f' => on(&mut o.full_path),
            'x' => on(&mut o.one_filesystem),
            'L' => {
                // Newer versions of tree also accept the level attached: `-L2`.
                let digits = cluster[i..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
                o.level = Some(if digits > 0 {
                    let attached = String::from_utf8_lossy(&cluster[i..i + digits]);
                    i += digits;
                    parse_level(attached.as_ref().as_ref())?
                } else {
                    parse_level(&value()?)?
                });
            }
            'P' => o.include.push(value()?),
            'I' => o.exclude.push(value()?),
            'o' => o.output = Some(value()?),
            'q' => on(&mut o.question_marks),
            'N' => on(&mut o.raw_names),
            'Q' => on(&mut o.quote),
            'p' => on(&mut o.perms),
            'u' => on(&mut o.user),
            'g' => on(&mut o.group),
            's' => on(&mut o.size),
            'h' => {
                on(&mut o.human);
                o.size = o.human;
            }
            'D' => on(&mut o.date),
            'F' => on(&mut o.classify),
            'v' => o.sort = SortBy::Version,
            't' => o.sort = SortBy::Mtime,
            'c' => {
                o.sort = SortBy::Ctime;
                o.use_ctime = true;
            }
            'U' => o.sort = SortBy::None,
            'r' => on(&mut o.reverse),
            'i' if toggle && o.lines == Lines::None => o.lines = Lines::Auto,
            'i' => o.lines = Lines::None,
            'A' => o.lines = Lines::Ansi,
            'S' => o.lines = Lines::Cp437,
            // `-C` wins over `-n` no matter the order.
            'n' if o.color != ColorWhen::Always => o.color = ColorWhen::Never,
            'n' => {}
            'C' => o.color = ColorWhen::Always,
            'X' => o.format = Format::Xml,
            'J' => o.format = Format::Json,
            'H' => {
                let base = value()?.to_string_lossy().into_owned();
                o.format = Format::Html;
                o.html.strip_root = base.starts_with('-');
                o.html.base = base.strip_prefix('-').unwrap_or(&base).to_owned();
            }
            'T' => o.html.title = Some(value()?.to_string_lossy().into_owned()),
            _ => {
                check_supported(&format!("-{c}"))?;
                return Err(UsageError {
                    message: format!("Invalid argument -`{c}'."),
                    show_usage: true,
                });
            }
        }
    }
    Ok(())
}

fn parse_long(
    arg: &[u8],
    args: &mut impl Iterator<Item = OsString>,
    o: &mut Options,
    toggle: &mut bool,
) -> Result<Option<Command>, UsageError> {
    let (name, attached) = match arg.iter().position(|&b| b == b'=') {
        Some(eq) => (&arg[..eq], Some(sys::os_string(arg[eq + 1..].to_vec()))),
        None => (arg, None),
    };
    let name = String::from_utf8_lossy(name).into_owned();
    let has_attached = attached.is_some();
    let mut taken = false;
    let mut value = || {
        taken = true;
        attached
            .clone()
            .or_else(|| args.next())
            .ok_or_else(|| error(format!("Missing argument to --{name}")))
    };
    let invalid = || UsageError {
        message: format!("Invalid argument `--{name}'."),
        show_usage: true,
    };

    let toggling = *toggle;
    let on = |flag: &mut bool| *flag = !(toggling && *flag);

    check_available(&format!("--{name}"))?;
    match name.as_str() {
        "help" => return Ok(Some(Command::Help)),
        "version" => return Ok(Some(Command::Version)),

        "gitignore" => on(&mut o.gitignore),
        "gitfile" => {
            o.gitfiles.push(value()?);
            o.gitignore = true;
        }
        "ignore-case" => on(&mut o.ignore_case),
        "matchdirs" => on(&mut o.match_dirs),
        "metafirst" => on(&mut o.meta_first),
        "prune" => on(&mut o.prune),
        "noreport" => on(&mut o.no_report),
        "charset" => o.charset = Some(value()?),
        "filelimit" => {
            let limit = value()?;
            o.file_limit = Some(parse_number(&limit).ok_or_else(|| {
                error(format!(
                    "Invalid --filelimit `{}', must be greater than 0.",
                    limit.display()
                ))
            })?);
        }
        "fromfile" => o.from_file = Some(ListFormat::Paths),
        "fromtabfile" => o.from_file = Some(ListFormat::Tabs),
        "fflinks" => on(&mut o.list_links),
        "info" => on(&mut o.info),
        "infofile" => {
            o.info = true;
            o.info_files.push(value()?);
        }
        "condense" => on(&mut o.condense),
        "compress" => {
            let level = value()?;
            let number: i32 = level
                .to_str()
                .and_then(|level| level.parse().ok())
                .ok_or_else(|| {
                    error(format!(
                        "Invalid --compress `{}', must be a number.",
                        level.display()
                    ))
                })?;
            match number.unsigned_abs() {
                0 => {}
                n @ 1..=3 => o.compress = n as usize - 1,
                _ => o.lines = Lines::None,
            }
            o.tight = number < 0;
        }
        "opt-toggle" => *toggle = !*toggle,
        "nolinks" => on(&mut o.html.no_links),
        "hintro" => o.html.intro = Some(value()?),
        "houtro" => o.html.outro = Some(value()?),
        "hyperlink" => on(&mut o.hyperlink.enabled),
        "scheme" => {
            let mut scheme = value()?.to_string_lossy().into_owned();
            if !scheme.contains(':') {
                scheme.push_str("://");
            }
            o.hyperlink.scheme = Some(scheme);
        }
        "authority" => {
            let authority = value()?.to_string_lossy().into_owned();
            let is_none = authority == ".";
            o.hyperlink.authority = Some(if is_none { String::new() } else { authority });
        }
        "si" => {
            on(&mut o.si);
            o.size = o.si;
            o.human = o.si;
        }
        "du" => {
            on(&mut o.du);
            o.size = o.du;
        }
        "timefmt" => {
            o.date = true;
            o.time_format = Some(value()?);
        }
        "inodes" => on(&mut o.inodes),
        "device" => on(&mut o.device),
        "dirsfirst" => on(&mut o.dirs_first),
        "filesfirst" => on(&mut o.files_first),
        "sort" => {
            let sort = value()?;
            o.sort = match sort.to_str() {
                Some("name") => SortBy::Name,
                Some("version") => SortBy::Version,
                Some("size") => SortBy::Size,
                Some("mtime") => SortBy::Mtime,
                Some("ctime") => SortBy::Ctime,
                Some("none") => SortBy::None,
                _ => {
                    return Err(error(format!(
                        "Sort type '{}' not valid, should be one of: name,version,size,mtime,ctime,none",
                        sort.display()
                    )));
                }
            };
        }

        // Everything below looks inside files, and so is not part of tree.
        "outline" => {
            o.outline.get_or_insert_default();
        }
        "detail" => o.outline.get_or_insert_default().detail = true,
        "no-lines" => o.outline.get_or_insert_default().hide_lines = true,
        "doc" => o.outline.get_or_insert_default().doc = true,
        "body" => o.outline.get_or_insert_default().body = true,
        "summary" => o.outline.get_or_insert_default().summary = true,
        "flat" => o.outline.get_or_insert_default().flat = true,
        "depth" => {
            let depth = value()?;
            o.outline.get_or_insert_default().depth =
                Some(parse_number(&depth).ok_or_else(|| {
                    error(format!(
                        "Invalid --depth `{}', must be greater than 0.",
                        depth.display()
                    ))
                })?);
        }
        "kind" => {
            let list = value()?;
            let outline = o.outline.get_or_insert_default();
            for kind in list.to_string_lossy().split(',') {
                outline.kinds.push(Kind::parse(kind.trim()).ok_or_else(|| {
                    error(format!(
                        "Kind '{kind}' not valid, should be one of: {}",
                        Kind::names().join(",")
                    ))
                })?);
            }
        }
        "lang" => {
            let list = value()?;
            let outline = o.outline.get_or_insert_default();
            for lang in list.to_string_lossy().split(',') {
                outline.langs.extend(
                    crate::outline::parse_lang(lang.trim())
                        .ok_or_else(|| {
                            error(format!(
                                "Language '{lang}' not valid, should be one of: {}",
                                crate::outline::lang_names().join(",")
                            ))
                        })?
                        .iter()
                        .copied(),
                );
            }
        }
        "symbol" => {
            let pattern = value()?.to_string_lossy().into_owned();
            o.outline.get_or_insert_default().symbol = Some(pattern);
        }
        "signature" => {
            let pattern = value()?.to_string_lossy().into_owned();
            o.outline.get_or_insert_default().signature = Some(pattern);
        }
        "refs" => {
            let list = value()?.to_string_lossy().into_owned();
            let names = list.split(',').map(str::trim).filter(|n| !n.is_empty());
            let refs = &mut o.outline.get_or_insert_default().refs;
            refs.extend(names.map(str::to_owned));
            if refs.is_empty() {
                return Err(error("Invalid --refs, must be a name."));
            }
        }
        "ast" => {
            let pattern = value()?.to_string_lossy().into_owned();
            o.outline.get_or_insert_default().ast = Some(pattern);
        }
        _ => {
            check_supported(&format!("--{name}"))?;
            return Err(invalid());
        }
    }
    if has_attached && !taken {
        return Err(invalid());
    }
    Ok(None)
}

pub const USAGE: &str = "\
usage: tree-preview [-acdfghilnpqrstuvxACDFJNQSUX] [-L level] [-P pattern]
	[-I pattern] [-o filename] [-H [-]baseHREF] [-T title] [--gitignore]
	[--gitfile[=]file] [--ignore-case] [--matchdirs] [--metafirst] [--prune]
	[--info] [--infofile[=]file] [--noreport] [--charset[=]X] [--filelimit[=]#]
	[--condense] [--compress[=]#] [--si] [--du] [--timefmt[=]format]
	[--inodes] [--device] [--sort[=]name] [--dirsfirst] [--filesfirst]
	[--fromfile] [--fromtabfile] [--fflinks] [--nolinks] [--hintro[=]file]
	[--houtro[=]file] [--hyperlink] [--scheme[=]X] [--authority[=]host]
	[--opt-toggle] [--outline] [--summary] [--symbol[=]regex] [--refs[=]names]
	[--signature[=]regex] [--ast[=]pattern] [--kind[=]list] [--lang[=]list]
	[--body] [--doc] [--detail] [--depth[=]#] [--flat] [--no-lines]
	[--version] [--help] [--] [directory|file ...]
";

pub const HELP: &str = "\
  ------- Looking inside files -------
  Get to know a project:       tree-preview --gitignore --summary
  List what a file defines:    tree-preview --outline src/main.rs
  Read a definition:           tree-preview --symbol '^Server.run$' --body src
  Find where it is used:       tree-preview --refs run src
  Find calls of a shape:       tree-preview --ast '$X.run($$$)' src
  Find subclasses:             tree-preview --kind class --signature '\\bBase\\b' src
  Find implementations:        tree-preview --kind impl --signature 'Read for' src
  List the fields of a type:   tree-preview --kind field --symbol '^Server\\.' src
  Leave out files:             add -I '*_test.go|tests|src/old.rs'
  One line per result:         add --flat
  ------- Outline options (not in tree; any of them turns the outline on) -------
  --outline     Descend into files: list signatures and headings as branches.
                Arguments may then be files as well as directories.
  --summary     Describe each file in one line: its length, what it defines and
                the first sentence of its documentation.
  --symbol RE   Only definitions whose name matches the regular expression,
                along with everything inside them. The name may be qualified by
                the enclosing type, as in 'Type.method' or 'Type::method'.
                Finds definitions, not uses. Respects --ignore-case.
                Definitions made by macros are not seen.
  --refs X,Y    Every use of these exact names in code, whether defined, imported,
                called or mentioned, but not in comments and strings. Shows the
                line, below the symbol that contains it. Goes by name only, so
                different things that share a name are not told apart.
  --signature RE
                Only definitions whose signature matches, as printed. This
                covers base classes, parameters and types.
  --kind X,Y    Only symbols of these kinds, with their parents for context:
                function (includes methods), method, class, struct, union, enum,
                interface, trait, impl, module, type, const, var, macro,
                heading, block, key, rule, and the --detail kinds field,
                variant, import.
  --ast PAT     Structural search with an ast-grep pattern, which must be
                complete code: $X stands for any one node, $$$ for any number.
                'foo($$$)' finds calls of foo but not of x.foo; for that use
                '$X.foo($$$)', or --refs to find both.
  --lang X,Y    Only files in these languages: bash, c, cpp, csharp, css, dart,
                elixir, go, haskell, hcl, html, java, javascript, json, kotlin,
                lua, markdown, nix, php, python, ruby, rust, scala, solidity,
                swift, typescript, yaml, zig.
  --body        Print the source code of what was found, with line numbers.
  --doc         Add the first sentence of the documentation.
  --detail      Also list fields, enum variants, imports and nested keys.
  --depth #     Descend only # levels of symbols deep. For directories, see -L.
  --flat        Print `path:first-last: signature' lines instead of a tree, and
                only what matches by itself, not also what is inside it.
  --no-lines    Do not print the [first-last] line numbers.

  --symbol, --refs, --signature, --kind and --ast narrow each other down. Files
  without a match are left out, and the exit status is 1 if there is none.
  ------- Listing options -------
  -a            All files are listed.
  -d            List directories only.
  -l            Follow symbolic links like directories.
  -f            Print the full path prefix for each file.
  -x            Stay on current filesystem only.
  -L level      Descend only level directories deep.
  -P pattern    List only those files that match the pattern given.
  -I pattern    Do not list files that match the given pattern.
  --gitignore   Filter by using .gitignore files, including those of the
                directories above, up to the root of the repository.
  --gitfile X   Explicitly read gitignore file (implies --gitignore).
  --ignore-case Ignore case when pattern matching.
  --matchdirs   Include directory names in -P pattern matching.
  --metafirst   Print meta-data at the beginning of each line.
  --prune       Prune empty directories from the output.
  --info        Print information about files found in .info files.
  --infofile X  Explicitly read info file (implies --info).
  --noreport    Turn off file/directory count at end of tree listing.
  --charset X   Use charset X for indentation line output.
  --filelimit # Do not descend dirs with more than # files in them.
  --condense    Print directories that only contain another one on one line.
  --fromfile    Read paths from files (.=stdin) instead of the filesystem.
  --fromtabfile Read trees from tab indented files (.=stdin).
  --fflinks     Process link information when using --fromfile.
  --opt-toggle  Let options that are given twice cancel out.
  -o filename   Output to file instead of stdout.
  ------- File options -------
  -q            Print non-printable characters as '?'.
  -N            Print non-printable characters as is.
  -Q            Quote filenames with double quotes.
  -p            Print the protections for each file.
  -u            Displays file owner or UID number.
  -g            Displays file group owner or GID number.
  -s            Print the size in bytes of each file.
  -h            Print the size in a more human readable way.
  --si          Like -h, but use in SI units (powers of 1000).
  --du          Compute size of directories by their contents.
  -D            Print the date of last modification or (-c) status change.
  --timefmt X   Print and format time according to the strftime format X.
  -F            Appends '/', '=', '*', '@' or '|' as per ls -F.
  --inodes      Print inode number of each file.
  --device      Print device ID number to which each file belongs.
  ------- Sorting options -------
  -v            Sort files alphanumerically by version.
  -t            Sort files by last modification time.
  -c            Sort files by last status change time.
  -U            Leave files unsorted.
  -r            Reverse the order of the sort.
  --dirsfirst   List directories before files (-U disables).
  --filesfirst  List files before directories (-U disables).
  --sort X      Select sort: name,version,size,mtime,ctime,none.
  ------- Graphics and format options -------
  -i            Don't print indentation lines. Makes -J and -X compact.
  --compress #  Compress indentation lines: 1 (normal) to 3 (one column), or
                -1 to -3 to also leave out the space after them.
  -A            Print ANSI lines graphic indentation lines.
  -S            Print with CP437 (console) graphics indentation lines.
  -n            Turn colorization off always (-C overrides).
  -C            Turn colorization on always.
  -X            Prints out an XML representation of the tree.
  -J            Prints out an JSON representation of the tree.
  -H baseHREF   Prints out HTML format with baseHREF as top directory. With a
                leading `-', links leave out the first directory name.
  -T string     Replace the default HTML title and H1 header with string.
  --nolinks     Turn off hyperlinks in HTML output.
  --hintro X    Use file X as the HTML intro.
  --houtro X    Use file X as the HTML outro.
  --hyperlink   Turn file names into terminal hyperlinks (OSC 8).
  --scheme X    Set the scheme of those hyperlinks, file:// by default.
  --authority X Set their host name, or none if it is `.'.
  ------- Miscellaneous options -------
  --version     Print version and exit.
  --help        Print usage and this help message and exit.
  --            Options processing terminator.
  /F, /A        On Windows: list directories as its own tree command does, with
                /F including files and with /A using ASCII lines.

  Exit status: 0 if all went well, 1 for a mistake in the options or a search
  without matches, 2 if some file or directory could not be read.
";

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Options {
        match parse(args.iter().map(OsString::from)) {
            Ok(Command::Run(o)) => *o,
            other => panic!("{other:?}"),
        }
    }

    fn fails(args: &[&str]) -> String {
        parse(args.iter().map(OsString::from)).unwrap_err().message
    }

    #[test]
    fn clustered_options_take_values_in_order() {
        let o = run(&["-aLP", "2", "*.rs", "dir"]);
        assert!(o.all);
        assert_eq!(o.level, Some(2));
        assert_eq!(o.include, ["*.rs"]);
        assert_eq!(o.roots, ["dir"]);
        assert_eq!(run(&["-L3a"]).level, Some(3));
    }

    #[test]
    fn long_values_attached_or_separate() {
        assert_eq!(run(&["--sort=size"]).sort, SortBy::Size);
        assert_eq!(run(&["--sort", "size"]).sort, SortBy::Size);
        assert_eq!(fails(&["--charset"]), "Missing argument to --charset");
        assert_eq!(fails(&["--prune=x"]), "Invalid argument `--prune'.");
    }

    #[test]
    fn double_dash_ends_options() {
        assert_eq!(run(&["--", "-a"]).roots, ["-a"]);
        assert_eq!(run(&[]).roots, ["."]);
    }

    #[test]
    fn unsupported_options_are_rejected() {
        assert!(fails(&["-R", "."]).contains("not supported yet"));
        assert!(fails(&["--acl"]).contains("not supported yet"));
    }

    #[test]
    fn toggled_options_cancel_out() {
        assert!(run(&["-a", "-a"]).all);
        let o = run(&["--opt-toggle", "-as", "--info", "-a", "--info"]);
        assert!(!o.all && o.size && !o.info);
    }

    #[test]
    fn html_base() {
        let base = |arg| {
            let html = run(&["-H", arg]).html;
            (html.base, html.strip_root)
        };
        assert_eq!(base("http://x/"), ("http://x/".into(), false));
        assert_eq!(base("-."), (".".into(), true));
    }

    #[test]
    fn windows_options() {
        let parse = |args: &[&str]| {
            let mut o = Options::default();
            let all = args.iter().all(|arg| parse_dos(arg.as_bytes(), &mut o));
            assert!(all, "{args:?}");
            (o.dirs_only, o.charset.is_some())
        };
        assert_eq!(parse(&["/a"]), (true, true));
        assert_eq!(parse(&["/F"]), (false, false));
        assert_eq!(parse(&["/F", "/A"]), (false, true));
        assert_eq!(parse(&["/A", "/f"]), (false, true));
        assert!(!parse_dos(b"/tmp", &mut Options::default()));
    }

    #[test]
    fn outline_options_imply_outline() {
        assert!(run(&["-a"]).outline.is_none());
        assert!(run(&["--detail"]).outline.is_some());
        let o = run(&["--kind", "fn,struct"]).outline.unwrap();
        assert_eq!(o.kinds, [Kind::Function, Kind::Struct]);
        assert!(fails(&["--kind", "nope"]).contains("not valid"));
        assert!(fails(&["--lang", "cobol"]).contains("not valid"));
    }

    #[test]
    fn help_mentions_every_kind_and_language() {
        for name in Kind::names()
            .into_iter()
            .chain(crate::outline::lang_names())
        {
            assert!(HELP.contains(name), "{name} missing from --help");
        }
    }
}
