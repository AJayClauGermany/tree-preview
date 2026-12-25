//! A drop-in replacement for `tree` that can also show the structure inside
//! files.

mod cli;
mod color;
mod entry;
mod outline;
mod pattern;
mod render;
mod sys;
mod walk;

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::process::ExitCode;

use cli::{Command, Options};
use color::Colors;
use entry::{Entry, FileType};
use outline::Outliner;
use render::Renderer;
use walk::Walker;

/// Exit status when some file or directory could not be read, as in tree.
const PARTIAL_FAILURE: u8 = 2;

fn main() -> ExitCode {
    sys::init();
    let opts = match cli::parse(std::env::args_os().skip(1)) {
        Ok(Command::Run(opts)) => opts,
        Ok(Command::Help) => {
            print!("{}{}", cli::USAGE, cli::HELP);
            return ExitCode::SUCCESS;
        }
        Ok(Command::Version) => {
            println!("tree-preview v{}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(err) => {
            eprintln!("tree-preview: {}", err.message);
            if err.show_usage {
                eprint!("{}", cli::USAGE);
            }
            return ExitCode::FAILURE;
        }
    };
    match run(&opts) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(PARTIAL_FAILURE),
        Err(message) => {
            eprintln!("tree-preview: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Returns whether everything could be read.
fn run(opts: &Options) -> Result<bool, String> {
    let outliner = match &opts.outline {
        Some(outline) => Some(Outliner::new(outline, opts.ignore_case)?),
        None => None,
    };

    let mut walker = Walker::new(opts);
    let mut roots: Vec<Entry> = opts.roots.iter().map(|root| walker.walk(root)).collect();
    let mut ok = !roots.iter().any(has_errors);
    if let Some(outliner) = outliner {
        ok &= outliner.run(&mut roots);
    }
    if opts.du {
        for root in &mut roots {
            walk::sum_sizes(root, opts);
        }
    }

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
        .render(&mut out, &roots)
        .and_then(|()| out.flush())
        .map_err(write_error)?;
    Ok(ok)
}

/// Whether a directory could not be opened. Being asked to list a plain file
/// does not count.
fn has_errors(entry: &Entry) -> bool {
    let unreadable = entry.error.as_deref() == Some("error opening dir");
    unreadable && (entry.is_dir() || entry.file_type == FileType::Unknown)
        || entry.children.iter().any(has_errors)
}
