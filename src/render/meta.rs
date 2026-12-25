//! Formatting of permissions, owners, sizes and dates.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};

use super::Renderer;
use crate::entry::{Entry, FileType, Meta};
use crate::sys;

/// User and group names, looked up at most once each.
#[derive(Default)]
pub struct Names {
    users: HashMap<u32, OsString>,
    groups: HashMap<u32, OsString>,
}

impl Names {
    pub fn user(&mut self, uid: u32) -> &OsStr {
        self.users
            .entry(uid)
            .or_insert_with(|| sys::user_name(uid).unwrap_or_else(|| uid.to_string().into()))
    }

    pub fn group(&mut self, gid: u32) -> &OsStr {
        self.groups
            .entry(gid)
            .or_insert_with(|| sys::group_name(gid).unwrap_or_else(|| gid.to_string().into()))
    }
}

/// `drwxr-xr-x`
pub fn permissions(mode: u32) -> String {
    use FileType::*;
    let meta = Meta {
        mode,
        ..Meta::default()
    };
    let mut out = String::with_capacity(10);
    out.push(match meta.file_type() {
        Dir => 'd',
        Link => 'l',
        Fifo => 'p',
        Socket => 's',
        Char => 'c',
        Block => 'b',
        File | Unknown => '-',
    });
    // Each triplet's execute position doubles as its setuid/setgid/sticky flag.
    for (shift, flag, set) in [(6, 0o4000, 's'), (3, 0o2000, 's'), (0, 0o1000, 't')] {
        let bits = mode >> shift;
        out.push(if bits & 4 != 0 { 'r' } else { '-' });
        out.push(if bits & 2 != 0 { 'w' } else { '-' });
        out.push(match (bits & 1 != 0, mode & flag != 0) {
            (true, true) => set,
            (false, true) => set.to_ascii_uppercase(),
            (true, false) => 'x',
            (false, false) => '-',
        });
    }
    out
}

/// A size as at most four or so characters, such as `4.0K` or ` 10M`.
pub fn human_size(size: u64, si: bool) -> String {
    let (base, units) = if si {
        (1000, "kMGTPE")
    } else {
        (1024, "KMGTPE")
    };
    if size < base {
        return format!("{size:4}");
    }
    let mut size = size;
    let mut units = units.chars();
    while size >= base * base {
        size /= base;
        units.next();
    }
    let value = size as f64 / base as f64;
    let unit = units.next().unwrap_or('?');
    // From 9.95 on, one digit after the point would round to 10.0.
    if (size + 52) / base >= 10 {
        format!("{value:3.0}{unit}")
    } else {
        format!("{value:.1}{unit}")
    }
}

impl Renderer<'_> {
    pub(super) fn has_meta(&self) -> bool {
        let o = self.opts;
        o.inodes || o.device || o.perms || o.user || o.group || o.size || o.date
    }

    pub(super) fn time(&self, meta: &Meta) -> OsString {
        const HALF_YEAR: i64 = 6 * 31 * 24 * 60 * 60;
        let time = if self.opts.use_ctime {
            meta.ctime
        } else {
            meta.mtime
        };
        let format = match &self.opts.time_format {
            Some(format) => format,
            None if time > self.now || time < self.now - HALF_YEAR => OsStr::new("%b %e  %Y"),
            None => OsStr::new("%b %e %H:%M"),
        };
        sys::format_time(time, format)
    }

    /// The `[...]  ` block in front of names, or nothing when no metadata was
    /// asked for.
    pub(super) fn meta_block(&mut self, entry: &Entry) -> Vec<u8> {
        if entry.file_type == FileType::Unknown && entry.error.is_some() {
            return Vec::new();
        }
        let o = self.opts;
        let meta = &entry.meta;
        let mut fields: Vec<Vec<u8>> = Vec::new();
        if o.inodes {
            fields.push(format!("{:7}", meta.inode).into());
        }
        if o.device {
            fields.push(format!("{:3}", meta.device).into());
        }
        if o.perms {
            fields.push(permissions(meta.mode).into());
        }
        let pad = |name: &OsStr| {
            let mut name: Vec<u8> = name.as_encoded_bytes().iter().copied().take(32).collect();
            name.resize(name.len().max(8), b' ');
            name
        };
        if o.user {
            fields.push(pad(self.names.user(meta.uid)));
        }
        if o.group {
            fields.push(pad(self.names.group(meta.gid)));
        }
        if o.size {
            fields.push(
                if o.human {
                    human_size(meta.size, o.si)
                } else {
                    format!("{:11}", meta.size)
                }
                .into(),
            );
        }
        if o.date {
            fields.push(self.time(meta).as_encoded_bytes().to_vec());
        }
        if fields.is_empty() {
            return Vec::new();
        }
        let mut block = b"[".to_vec();
        block.extend(fields.join(&b' '));
        block.extend_from_slice(b"]  ");
        block
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_strings() {
        assert_eq!(permissions(0o040755), "drwxr-xr-x");
        assert_eq!(permissions(0o104755), "-rwsr-xr-x");
        assert_eq!(permissions(0o102644), "-rw-r-Sr--");
        assert_eq!(permissions(0o041777), "drwxrwxrwt");
        assert_eq!(permissions(0o120777), "lrwxrwxrwx");
    }

    #[test]
    fn human_sizes() {
        let cases = [
            (0, "   0"),
            (1023, "1023"),
            (1024, "1.0K"),
            (10239, " 10K"),
            (10240, " 10K"),
            (52000, " 51K"),
            (1048575, "1024K"),
            (3000000, "2.9M"),
        ];
        for (size, expected) in cases {
            assert_eq!(human_size(size, false), expected);
        }
        assert_eq!(human_size(1000, true), "1.0k");
    }
}
