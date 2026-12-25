//! Command line parsing.
//!
//! This is hand-rolled rather than built on an argument-parsing crate because
//! `tree` has its own conventions that scripts rely on: `-h` means "human
//! sizes", and clustered short options take their values from the *following*
//! arguments (`tree -LP 2 '*.rs'`).

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;

use crate::outline::{Kind, OutlineOptions};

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
    pub from_file: bool,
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
    pub charset: Option<OsString>,
    pub color: ColorWhen,
    pub meta_first: bool,
    pub no_report: bool,

    /// Set when any of the options that look inside files was given.
    pub outline: Option<OutlineOptions>,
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
const UNSUPPORTED: &[&str] = &[
    "-H",
    "-R",
    "-T",
    "--nolinks",
    "--hintro",
    "--houtro",
    "--info",
    "--infofile",
    "--fromtabfile",
    "--fflinks",
];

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

    while let Some(arg) = args.next() {
        let bytes = arg.as_bytes();
        if bytes == b"--" {
            o.roots.extend(args);
            break;
        } else if let Some(long) = bytes.strip_prefix(b"--") {
            match parse_long(long, &mut args, &mut o)? {
                Some(command) => return Ok(command),
                None => continue,
            }
        } else if bytes.len() > 1 && bytes[0] == b'-' {
            parse_cluster(&bytes[1..], &mut args, &mut o)?;
        } else {
            o.roots.push(arg);
        }
    }

    if o.roots.is_empty() {
        o.roots.push(".".into());
    }
    Ok(Command::Run(Box::new(o)))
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
) -> Result<(), UsageError> {
    let mut i = 0;
    while i < cluster.len() {
        let c = cluster[i] as char;
        i += 1;
        let mut value = || {
            args.next()
                .ok_or_else(|| error(format!("Missing argument to -{c} option.")))
        };
        match c {
            'a' => o.all = true,
            'd' => o.dirs_only = true,
            'l' => o.follow_links = true,
            'f' => o.full_path = true,
            'x' => o.one_filesystem = true,
            'L' => {
                // Newer versions of tree also accept the level attached: `-L2`.
                let digits = cluster[i..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
                o.level = Some(if digits > 0 {
                    let attached = OsStr::from_bytes(&cluster[i..i + digits]);
                    i += digits;
                    parse_level(attached)?
                } else {
                    parse_level(&value()?)?
                });
            }
            'P' => o.include.push(value()?),
            'I' => o.exclude.push(value()?),
            'o' => o.output = Some(value()?),
            'q' => o.question_marks = true,
            'N' => o.raw_names = true,
            'Q' => o.quote = true,
            'p' => o.perms = true,
            'u' => o.user = true,
            'g' => o.group = true,
            's' => o.size = true,
            'h' => {
                o.size = true;
                o.human = true;
            }
            'D' => o.date = true,
            'F' => o.classify = true,
            'v' => o.sort = SortBy::Version,
            't' => o.sort = SortBy::Mtime,
            'c' => {
                o.sort = SortBy::Ctime;
                o.use_ctime = true;
            }
            'U' => o.sort = SortBy::None,
            'r' => o.reverse = true,
            'i' => o.lines = Lines::None,
            'A' => o.lines = Lines::Ansi,
            'S' => o.lines = Lines::Cp437,
            // `-C` wins over `-n` no matter the order.
            'n' if o.color != ColorWhen::Always => o.color = ColorWhen::Never,
            'n' => {}
            'C' => o.color = ColorWhen::Always,
            'X' => o.format = Format::Xml,
            'J' => o.format = Format::Json,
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
) -> Result<Option<Command>, UsageError> {
    let (name, attached) = match arg.iter().position(|&b| b == b'=') {
        Some(eq) => (
            &arg[..eq],
            Some(OsStr::from_bytes(&arg[eq + 1..]).to_owned()),
        ),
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

    match name.as_str() {
        "help" => return Ok(Some(Command::Help)),
        "version" => return Ok(Some(Command::Version)),

        "gitignore" => o.gitignore = true,
        "gitfile" => {
            o.gitfiles.push(value()?);
            o.gitignore = true;
        }
        "ignore-case" => o.ignore_case = true,
        "matchdirs" => o.match_dirs = true,
        "metafirst" => o.meta_first = true,
        "prune" => o.prune = true,
        "noreport" => o.no_report = true,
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
        "fromfile" => o.from_file = true,
        "si" => {
            o.size = true;
            o.human = true;
            o.si = true;
        }
        "du" => {
            o.size = true;
            o.du = true;
        }
        "timefmt" => {
            o.date = true;
            o.time_format = Some(value()?);
        }
        "inodes" => o.inodes = true,
        "device" => o.device = true,
        "dirsfirst" => o.dirs_first = true,
        "filesfirst" => o.files_first = true,
        "sort" => {
            let sort = value()?;
            o.sort = match sort.to_str() {
                Some("name") => SortBy::Name,
                Some("version") => SortBy::Version,
                Some("size") => SortBy::Size,
                Some("mtime") => SortBy::Mtime,
                Some("ctime") => SortBy::Ctime,
                _ => {
                    return Err(error(format!(
                        "Sort type '{}' not valid, should be one of: name,version,size,mtime,ctime",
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
                                crate::outline::LANG_NAMES.join(",")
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
	[-I pattern] [-o filename] [--gitignore] [--gitfile[=]file]
	[--ignore-case] [--matchdirs] [--metafirst] [--prune] [--noreport]
	[--charset[=]X] [--filelimit[=]#] [--si] [--du] [--timefmt[=]format]
	[--inodes] [--device] [--sort[=]name] [--dirsfirst] [--filesfirst]
	[--fromfile] [--outline] [--detail] [--depth[=]#] [--kind[=]list]
	[--symbol[=]regex] [--ast[=]pattern] [--lang[=]list] [--no-lines]
	[--version] [--help] [--] [directory|file ...]
";

pub const HELP: &str = "\
  ------- Outline options (not in tree; any of them turns the outline on) -------
  --outline     Descend into files: list signatures and headings as branches.
                Arguments may then be files as well as directories.
  --kind X,Y    Only symbols of these kinds, with their parents for context:
                function (includes methods), method, class, struct, union, enum,
                interface, trait, impl, module, type, const, var, macro,
                heading, and the --detail kinds field, variant, import.
  --symbol RE   Only symbols whose name matches the regular expression, along
                with everything inside them. Respects --ignore-case.
  --ast PAT     Structural search with an ast-grep pattern, such as
                '$X.unwrap()' or 'foo($$$ARGS)'. Each match is listed under
                the symbol that contains it.
  --lang X,Y    Only files in these languages: c, cpp, go, html, java,
                javascript, markdown, python, rust, typescript.
  --detail      Also list fields, enum variants and imports.
  --depth #     Descend only # levels of symbols deep.
  --no-lines    Do not print the [start-end] line numbers.

  With --kind, --symbol or --ast, files without a match and the directories
  that end up empty are left out.
  ------- Listing options -------
  -a            All files are listed.
  -d            List directories only.
  -l            Follow symbolic links like directories.
  -f            Print the full path prefix for each file.
  -x            Stay on current filesystem only.
  -L level      Descend only level directories deep.
  -P pattern    List only those files that match the pattern given.
  -I pattern    Do not list files that match the given pattern.
  --gitignore   Filter by using .gitignore files.
  --gitfile X   Explicitly read gitignore file (implies --gitignore).
  --ignore-case Ignore case when pattern matching.
  --matchdirs   Include directory names in -P pattern matching.
  --metafirst   Print meta-data at the beginning of each line.
  --prune       Prune empty directories from the output.
  --noreport    Turn off file/directory count at end of tree listing.
  --charset X   Use charset X for indentation line output.
  --filelimit # Do not descend dirs with more than # files in them.
  --fromfile    Read paths from files (.=stdin) instead of the filesystem.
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
  --sort X      Select sort: name,version,size,mtime,ctime.
  ------- Graphics and format options -------
  -i            Don't print indentation lines.
  -A            Print ANSI lines graphic indentation lines.
  -S            Print with CP437 (console) graphics indentation lines.
  -n            Turn colorization off always (-C overrides).
  -C            Turn colorization on always.
  -X            Prints out an XML representation of the tree.
  -J            Prints out an JSON representation of the tree.
  ------- Miscellaneous options -------
  --version     Print version and exit.
  --help        Print usage and this help message and exit.
  --            Options processing terminator.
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
        assert!(fails(&["-H", "."]).contains("not supported yet"));
        assert!(fails(&["--info"]).contains("not supported yet"));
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
            .chain(crate::outline::LANG_NAMES.iter().copied())
        {
            assert!(HELP.contains(name), "{name} missing from --help");
        }
    }
}
