//! Stand-ins for the parts of Unix that `tree` relies on.

use std::cmp::Ordering;
use std::ffi::{OsStr, OsString};
use std::fmt::Write;
use std::fs::Metadata;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::windows::fs::MetadataExt;
use std::path::Path;

use chrono::{Local, TimeZone};

use crate::entry::Meta;

/// The options that need something this platform does not have.
pub const UNAVAILABLE: &[&str] = &["-u", "-g", "-x", "--inodes", "--device"];

const FILE_ATTRIBUTE_HIDDEN: u32 = 2;

pub fn init() {}

/// The locale variables of Unix, which Windows does not set by itself.
fn locale() -> Option<String> {
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
}

fn is_c_locale() -> bool {
    matches!(locale().as_deref(), Some("C" | "POSIX"))
}

/// Consoles take any character, so everything but an explicit `LC_ALL=C` counts
/// as UTF-8.
pub fn codeset() -> String {
    if is_c_locale() { "ASCII" } else { "UTF-8" }.into()
}

/// A name prepared for comparison with others.
pub struct SortKey {
    folded: String,
    name: OsString,
}

impl SortKey {
    pub fn new(name: &OsStr) -> Self {
        let folded = if is_c_locale() {
            String::new()
        } else {
            name.to_string_lossy().to_uppercase()
        };
        SortKey {
            folded,
            name: name.to_owned(),
        }
    }

    /// Ignores case, as Windows does itself.
    pub fn collate(&self, other: &Self) -> Ordering {
        let folded = self.folded.cmp(&other.folded);
        folded.then_with(|| self.name.cmp(&other.name))
    }
}

/// The string that has these bytes, as given by `OsStr::as_encoded_bytes`.
pub fn os_string(bytes: Vec<u8>) -> OsString {
    String::from_utf8(bytes)
        .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned())
        .into()
}

pub fn meta(path: &Path, m: &Metadata) -> Meta {
    let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
    let is_program = ["exe", "com", "bat", "cmd"].iter().any(|e| extension == *e);
    let kind = if m.is_symlink() {
        0o120777
    } else if m.is_dir() {
        0o040777
    } else if is_program {
        0o100777
    } else {
        0o100666
    };
    let read_only = m.permissions().readonly() && !m.is_dir();
    Meta {
        mode: if read_only { kind & !0o222 } else { kind },
        size: m.file_size(),
        mtime: unix_time(m.last_write_time()),
        ctime: unix_time(m.creation_time()),
        is_hidden: m.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0,
        ..Meta::default()
    }
}

/// Converts from units of 100 ns since 1601.
fn unix_time(time: u64) -> i64 {
    (time / 10_000_000) as i64 - 11_644_473_600
}

/// Something that is the same for two paths only if they lead to the same file.
pub fn identity(path: &Path, _meta: &Meta) -> (u64, u64) {
    let mut hasher = DefaultHasher::new();
    path.canonicalize()
        .unwrap_or_else(|_| path.to_owned())
        .hash(&mut hasher);
    (0, hasher.finish())
}

pub fn host_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "localhost".into())
}

/// Formats a Unix timestamp in local time using a strftime format.
pub fn format_time(seconds: i64, format: &OsStr) -> OsString {
    let mut out = String::new();
    if let Some(time) = Local.timestamp_opt(seconds, 0).earliest() {
        // Fails when the format is not valid.
        let _ = write!(out, "{}", time.format(&format.to_string_lossy()));
    }
    out.into()
}

pub fn user_name(_uid: u32) -> Option<OsString> {
    None
}

pub fn group_name(_gid: u32) -> Option<OsString> {
    None
}
