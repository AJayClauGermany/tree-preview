//! Command line parsing.
//!
//! This is hand-rolled rather than built on an argument-parsing crate because
//! `tree` has its own conventions that scripts rely on: `-h` means "human
//! sizes", and clustered short options take their values from the *following*
//! arguments (`tree -LP 2 '*.rs'`).

use std::ffi::{OsStr, OsString};
use std::path::Path;

use crate::help;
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
    /// `--limit`, in lines.
    pub limit: Option<usize>,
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
    /// With the topics and options to explain, if any.
    Help(Vec<String>),
    Version,
}

#[derive(Debug, PartialEq, Eq)]
pub struct UsageError {
    pub message: String,
    pub show_usage: bool,
    /// What to do instead.
    pub hint: Option<String>,
}

/// Where to go from any mistake.
const HELP_HINT: &str = "--help shows what there is, and --help all every option";

fn error(message: impl Into<String>) -> UsageError {
    UsageError {
        message: message.into(),
        show_usage: false,
        hint: None,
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
    let mut args = args.into_iter().peekable();
    let mut o = Options::default();
    // `--opt-toggle` makes options undo themselves when repeated.
    let mut toggle = false;

    while let Some(arg) = args.next() {
        let bytes = arg.as_encoded_bytes();
        if cfg!(windows) && bytes.eq_ignore_ascii_case(b"/?") {
            return Ok(Command::Help(Vec::new()));
        }
        if bytes == b"--" {
            o.roots.extend(args);
            break;
        } else if bytes == b"--help" {
            let subjects = args.map(|arg| arg.to_string_lossy().into_owned());
            return Ok(Command::Help(subjects.collect()));
        } else if let Some(subject) = bytes.strip_prefix(b"--help=") {
            let subject = String::from_utf8_lossy(subject).into_owned();
            return Ok(Command::Help(vec![subject]));
        } else if args.peek().is_some_and(|next| next == "--help")
            && let Some(name) = arg.to_str()
            && help::is_addition(name)
        {
            // Asking about an option by adding to what is already typed.
            return Ok(Command::Help(vec![name.to_owned()]));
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

    if let Some(outline) = &mut o.outline
        && !outline.at.is_empty()
    {
        // The places say which files to look at, as do any further arguments.
        // A directory is easily added out of habit.
        o.roots.retain(|root| !Path::new(root).is_dir());
        outline.at.append(&mut o.roots);
    } else if o.roots.is_empty() {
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
                    hint: Some(HELP_HINT.into()),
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
    let invalid = || {
        let hint = help::suggest(&name);
        UsageError {
            message: format!("Invalid argument `--{name}'."),
            // The way out should not get lost in a list of everything.
            show_usage: hint.is_none(),
            hint: hint.or_else(|| Some(HELP_HINT.into())),
        }
    };

    let toggling = *toggle;
    let on = |flag: &mut bool| *flag = !(toggling && *flag);

    check_available(&format!("--{name}"))?;
    match name.as_str() {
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
        "limit" => {
            let limit = value()?;
            let number: Option<usize> = limit.to_str().and_then(|limit| limit.parse().ok());
            let number = number.ok_or_else(|| {
                error(format!(
                    "Invalid --limit `{}', must be a number of lines.",
                    limit.display()
                ))
            })?;
            // Many programs take 0 to mean that there is none.
            o.limit = Some(number).filter(|&number| number > 0);
        }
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
        "docs" => o.outline.get_or_insert_default().docs = true,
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
        "grep" => {
            let pattern = value()?.to_string_lossy().into_owned();
            o.outline.get_or_insert_default().grep = Some(pattern);
        }
        "at" => {
            let place = value()?;
            o.outline.get_or_insert_default().at.push(place);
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
    fn help_may_be_about_something() {
        let subjects = |args: &[&str]| match parse(args.iter().map(OsString::from)) {
            Ok(Command::Help(subjects)) => subjects,
            other => panic!("{other:?}"),
        };
        assert!(subjects(&["-a", "--help"]).is_empty());
        assert_eq!(subjects(&["--help", "-L", "search"]), ["-L", "search"]);
        assert_eq!(subjects(&["src", "--refs", "--help"]), ["--refs"]);
        assert_eq!(run(&["-P", "--help"]).include, ["--help"]);
    }

    #[test]
    fn places_replace_the_directory() {
        let o = run(&["--at", "a.rs:1", "b.rs:2"]);
        assert!(o.roots.is_empty());
        assert_eq!(o.outline.unwrap().at, ["a.rs:1", "b.rs:2"]);
    }
}
