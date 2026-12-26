//! A drop-in replacement for `tree` that can also show the structure inside
//! files.

mod cli;
mod color;
mod entry;
mod help;
mod info;
mod limit;
mod outline;
mod pattern;
mod places;
mod render;
mod sys;
mod walk;

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::process::ExitCode;

use cli::{Command, Format, Options, SortBy};
use color::Colors;
use entry::{Entry, FileType, Omitted, Totals};
use outline::{Outcome, OutlineOptions, Outliner};
use places::Places;
use render::Renderer;
use walk::Walker;

/// Exit status when some file or directory could not be read, as in tree.
const PARTIAL_FAILURE: u8 = 2;

fn main() -> ExitCode {
    sys::init();
    let mut opts = match cli::parse(std::env::args_os().skip(1)) {
        Ok(Command::Run(opts)) => opts,
        Ok(Command::Help(topics)) => {
            return match help::about(&topics) {
                Ok(text) => {
                    // Whoever reads it may well stop after the first lines.
                    let _ = io::stdout().write_all(text.as_bytes());
                    ExitCode::SUCCESS
                }
                Err(message) => {
                    eprintln!("tree-preview: {message}");
                    ExitCode::FAILURE
                }
            };
        }
        Ok(Command::Version) => {
            println!("tree-preview v{}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(err) => {
            eprintln!("tree-preview: {}", err.message);
            if err.show_usage {
                eprint!("{}", help::USAGE);
            }
            if let Some(hint) = err.hint {
                eprintln!("hint: {hint}");
            }
            return ExitCode::FAILURE;
        }
    };
    match run(&mut opts) {
        Ok(status) => status,
        Err(message) => {
            eprintln!("tree-preview: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Returns the exit status.
fn run(opts: &mut Options) -> Result<ExitCode, String> {
    if let Some(outline) = &mut opts.outline
        && !outline.at.is_empty()
    {
        let places = Places::read(&outline.at)?;
        opts.roots = places.files.into_iter().map(Into::into).collect();
        outline.places = places.lines;
    }
    let opts = &*opts;
    let outliner = match &opts.outline {
        Some(outline) => Some(Outliner::new(outline, opts.ignore_case)?),
        None => None,
    };

    let mut walker = Walker::new(opts);
    let mut roots: Vec<Entry> = opts.roots.iter().map(|root| walker.walk(root)).collect();
    let mut ok = !roots.iter().any(has_errors);
    let mut hints = Vec::new();
    if opts.outline.is_some() {
        for root in &roots {
            if root.file_type == FileType::Unknown {
                hints.push(format!("there is no `{}' here", root.name.display()));
            }
        }
        hints.extend(ignored_hint(&walker));
    }

    let outline = opts.outline.as_ref();
    let is_search = outline.is_some_and(|o| o.is_search());
    let is_summary = outline.is_some_and(|o| o.summary);
    let is_flat = outline.is_some_and(|o| o.flat);
    // Whether what is found in the files decides over which of them are listed.
    // If not, those that there is no room for need not be looked into.
    let is_filter = is_search || outline.is_some_and(|o| !o.langs.is_empty());
    let is_early = is_summary || !is_filter && !is_flat;

    let mut totals = None;
    let mut unlisted = Omitted::default();
    if is_early {
        sum_sizes(&mut roots, opts);
        if let Some(level) = opts.level.filter(|_| is_summary) {
            for root in &mut roots {
                limit::cut_below(root, level);
            }
        }
        if !is_filter {
            totals = Some(Totals::of(&roots));
            shorten(&mut roots, opts, &mut unlisted, &mut hints);
        }
    }
    let mut outcome = Outcome::default();
    if let Some(outliner) = outliner {
        outcome = outliner.run(&mut roots);
        ok &= !outcome.failed;
    }
    let found_nothing = is_search && roots.iter().all(|root| !has_symbols(root));
    if !is_early {
        sum_sizes(&mut roots, opts);
    }
    let mut totals = match totals {
        Some(before) => Totals {
            symbols: Totals::of(&roots).symbols,
            files_without_symbols: roots.iter().any(has_omitted_files) || unlisted.files > 0,
            ..before
        },
        None => Totals::of(&roots),
    };
    if is_filter || !is_summary {
        shorten(&mut roots, opts, &mut unlisted, &mut hints);
    }

    // An empty result should not be mistaken for one that searched nothing, not
    // even by those who only look at the standard output.
    let is_in_report = opts.format == Format::Text
        && !is_flat
        && !opts.no_report
        && !opts.dos
        && opts.output.is_none();
    totals.searched_in_vain = (found_nothing && is_in_report).then_some(outcome.searched);

    let write_error = |err: io::Error| match &opts.output {
        Some(file) => format!("{}: {err}", file.display()),
        None => err.to_string(),
    };
    let out: Box<dyn Write> = match &opts.output {
        Some(file) => Box::new(File::create(file).map_err(write_error)?),
        None => Box::new(io::stdout().lock()),
    };
    let mut out = BufWriter::new(out);
    let is_terminal = opts.output.is_none() && sys::stdout_is_terminal();
    let colors = Colors::from_env(opts.color, is_terminal);
    Renderer::new(opts, colors)
        .render(&mut out, &roots, &totals, &unlisted)
        .and_then(|()| out.flush())
        .map_err(write_error)?;
    if found_nothing {
        if !is_in_report {
            eprintln!(
                "tree-preview: no matches in {} searched files",
                outcome.searched
            );
        }
        let outline = opts.outline.as_ref();
        hints.extend(outline.and_then(|o| nothing_found_hint(o, opts, &outcome)));
    } else if opts.limit.is_none() && totals.symbols > MANY_SYMBOLS {
        hints.push(format!(
            "{} symbols in all; --limit 100 gives an overview, and --symbol, --kind or a \
             directory narrow it down",
            totals.symbols
        ));
    }
    for hint in hints {
        eprintln!("hint: {hint}");
    }
    Ok(match (ok, found_nothing) {
        (false, _) => ExitCode::from(PARTIAL_FAILURE),
        (true, true) => ExitCode::FAILURE,
        (true, false) => ExitCode::SUCCESS,
    })
}

/// Applies `--limit`. A summary with `--flat` becomes a list of files first.
fn shorten(
    roots: &mut Vec<Entry>,
    opts: &Options,
    unlisted: &mut Omitted,
    hints: &mut Vec<String>,
) {
    let outline = opts.outline.as_ref();
    let is_flat = outline.is_some_and(|o| o.flat);
    if is_flat && outline.is_some_and(|o| o.summary) {
        *roots = limit::list_files(std::mem::take(roots));
        if matches!(opts.sort, SortBy::Size | SortBy::Mtime | SortBy::Ctime) {
            walk::sort(roots, opts);
        }
        if let Some(limit) = opts.limit
            && roots.len() > limit
        {
            hints.push(format!("{} more files", roots.len() - limit));
            roots.truncate(limit);
        }
    } else if let Some(limit) = opts.limit {
        if is_flat {
            hints.extend(cut_off_hint(&limit::cut_off(roots, limit)));
        } else {
            unlisted.add(&limit::fit(roots, limit));
        }
    }
}

fn sum_sizes(roots: &mut [Entry], opts: &Options) {
    if opts.du {
        for root in roots {
            walk::sum_sizes(root, opts);
        }
    }
}

/// From how many symbols on to mention that there are ways to get fewer.
const MANY_SYMBOLS: usize = 1000;

/// From how many ignored files on to mention `--gitignore`.
const MANY_IGNORED: usize = 50;

/// Points out that much of the output is not part of the project.
fn ignored_hint(walker: &Walker) -> Option<String> {
    let (ignored, listed) = (walker.ignored.get(), walker.listed.get());
    (ignored >= MANY_IGNORED && ignored >= listed / 4).then(|| {
        format!("git ignores {ignored} of these {listed} files; --gitignore leaves them out")
    })
}

fn cut_off_hint(omitted: &[(String, usize)]) -> Option<String> {
    let (first, _) = omitted.first()?;
    let first = first
        .strip_prefix("./")
        .or_else(|| first.strip_prefix(".\\"))
        .unwrap_or(first);
    let count: usize = omitted.iter().map(|(_, count)| count).sum();
    let files = omitted.len();
    Some(format!(
        "{count} more results in {files} file{}, from {first} on; \
         leave out --flat for an overview of all of them",
        if files == 1 { "" } else { "s" }
    ))
}

/// Says what may be wrong with a search, going by what there is instead.
fn nothing_found_hint(
    outline: &OutlineOptions,
    opts: &Options,
    outcome: &Outcome,
) -> Option<String> {
    let patterns = [&outline.symbol, &outline.signature, &outline.grep];
    let pattern = |sought: &str| {
        patterns
            .iter()
            .any(|p| p.as_ref().is_some_and(|p| p.contains(sought)))
    };
    let files = match outcome.mentioned {
        1 => "1 file".to_owned(),
        n => format!("{n} files"),
    };
    if outcome.searched == 0 {
        return Some(
            "no file here is in a supported language, or -P, -I, --lang or --gitignore \
             leave them out; --grep searches files of any kind"
                .into(),
        );
    }
    if pattern(r"\|") || pattern(r"\(") {
        return Some(
            r"write a|b and (a) without backslashes; \| and \( stand for the characters".into(),
        );
    }
    if outline
        .refs
        .iter()
        .any(|name| name.contains(['*', '|', '\\', '^', '$', ' ']))
    {
        return Some(
            "--refs takes exact names, separated by commas; for patterns, use --grep".into(),
        );
    }
    if !outcome.similar.is_empty() {
        return Some(format!(
            "nothing has that name, but there is {}",
            outcome.similar.join(", ")
        ));
    }
    let only = |given: bool, others: &[bool]| given && !others.contains(&true);
    let (symbol, signature, kind) = (
        outline.symbol.is_some(),
        outline.signature.is_some(),
        !outline.kinds.is_empty(),
    );
    let uses = !outline.refs.is_empty() || outline.ast.is_some() || outline.grep.is_some();
    if only(kind, &[symbol, signature, uses]) {
        return Some(format!(
            "the kinds of symbols here are {}",
            outcome.kinds().join(", ")
        ));
    }
    if outcome.mentioned > 0 {
        if only(!outline.refs.is_empty(), &[symbol, signature, kind]) {
            return Some(format!(
                "no code uses that name, but it is in comments, strings or longer names in \
                 {files}, which --grep finds"
            ));
        }
        if only(symbol, &[signature, kind, uses]) {
            return Some(format!(
                "no definition has that name, but it is mentioned in {files}; \
                 --refs finds uses, and --grep any text"
            ));
        }
        if kind {
            return Some("some files mention it, so try without --kind".into());
        }
    }
    if outcome.mentioned == 0 && (symbol || !outline.refs.is_empty()) && !signature && !kind {
        return Some(
            "these files do not contain it, not even in comments, nor anything similar; \
             --grep also searches files in other languages"
                .into(),
        );
    }
    if outline.grep.is_some() && !opts.ignore_case {
        return Some("--ignore-case also finds other spellings".into());
    }
    None
}

fn has_omitted_files(entry: &Entry) -> bool {
    entry.omitted.files > 0 || entry.children.iter().any(has_omitted_files)
}

fn has_symbols(entry: &Entry) -> bool {
    !entry.symbols.is_empty() || entry.children.iter().any(has_symbols)
}

/// Whether something could not be listed. Being asked to list a plain file does
/// not count, and neither does a `--filelimit` that applies to a whole argument.
fn has_errors(root: &Entry) -> bool {
    fn was_skipped(entry: &Entry) -> bool {
        let error = entry.error.as_deref();
        error.is_some_and(|error| error != "recursive, not followed")
            || entry.children.iter().any(was_skipped)
    }
    let is_unreadable = root.error.as_deref() == Some("error opening dir");
    is_unreadable && (root.is_dir() || root.file_type == FileType::Unknown)
        || root.children.iter().any(was_skipped)
}
