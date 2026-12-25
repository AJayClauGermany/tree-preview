//! The handful of libc calls needed to order, date and attribute files the way
//! `tree` does. All `unsafe` code in the crate lives here.

use std::cmp::Ordering;
use std::ffi::{CStr, CString, OsStr, OsString};
use std::fs::Metadata;
use std::mem::MaybeUninit;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::ptr;

use crate::entry::Meta;

/// The options that need something this platform does not have.
pub const UNAVAILABLE: &[&str] = &[];

unsafe extern "C" {
    fn tzset();
}

/// Adopts the user's locale and timezone, and restores the default SIGPIPE
/// behaviour so that `tree-preview | head` ends quietly.
///
/// Must be called before any threads are started.
pub fn init() {
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
        tzset();
    }
}

/// The character encoding of the user's locale, e.g. `UTF-8`.
pub fn codeset() -> String {
    // SAFETY: nl_langinfo returns a valid, possibly static, C string that is
    // copied before any other locale call.
    unsafe { CStr::from_ptr(libc::nl_langinfo(libc::CODESET)) }
        .to_string_lossy()
        .into_owned()
}

/// A name prepared for comparison with others.
pub struct SortKey(CString);

impl SortKey {
    pub fn new(name: &OsStr) -> Self {
        // File names cannot contain NUL, but lines read by --fromfile can.
        SortKey(CString::new(name.as_bytes()).unwrap_or_default())
    }

    /// Compares according to the locale's collation rules.
    pub fn collate(&self, other: &Self) -> Ordering {
        unsafe { libc::strcoll(self.0.as_ptr(), other.0.as_ptr()) }.cmp(&0)
    }
}

/// The string that has these bytes, as given by `OsStr::as_encoded_bytes`.
pub fn os_string(bytes: Vec<u8>) -> OsString {
    OsString::from_vec(bytes)
}

pub fn meta(_path: &Path, m: &Metadata) -> Meta {
    Meta {
        mode: m.mode(),
        uid: m.uid(),
        gid: m.gid(),
        size: m.size(),
        inode: m.ino(),
        device: m.dev(),
        mtime: m.mtime(),
        ctime: m.ctime(),
        is_hidden: false,
    }
}

/// Something that is the same for two paths only if they lead to the same file.
pub fn identity(_path: &Path, meta: &Meta) -> (u64, u64) {
    (meta.device, meta.inode)
}

pub fn host_name() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: the last byte is withheld, so that the name is always terminated.
    let status = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len() - 1) };
    match CStr::from_bytes_until_nul(&buf) {
        Ok(name) if status == 0 => name.to_string_lossy().into_owned(),
        _ => "localhost".into(),
    }
}

fn local_time(seconds: i64) -> Option<libc::tm> {
    let seconds = seconds as libc::time_t;
    let mut tm = MaybeUninit::uninit();
    // SAFETY: localtime_r fills in `tm` whenever it returns non-null.
    unsafe {
        if libc::localtime_r(&seconds, tm.as_mut_ptr()).is_null() {
            None
        } else {
            Some(tm.assume_init())
        }
    }
}

/// Formats a Unix timestamp in local time using a strftime format.
pub fn format_time(seconds: i64, format: &OsStr) -> OsString {
    let (Some(tm), Ok(format)) = (local_time(seconds), CString::new(format.as_bytes())) else {
        return OsString::new();
    };
    let mut buf = vec![0u8; 256];
    // SAFETY: strftime writes at most `buf.len()` bytes and returns how many it
    // wrote, or 0 when the result does not fit.
    let len = unsafe { libc::strftime(buf.as_mut_ptr().cast(), buf.len(), format.as_ptr(), &tm) };
    buf.truncate(len);
    OsString::from_vec(buf)
}

/// Runs one of the reentrant getpwuid_r/getgrgid_r family, growing the buffer
/// as needed, and copies out a name.
fn lookup<T>(
    call: impl Fn(*mut T, *mut libc::c_char, usize, *mut *mut T) -> libc::c_int,
    name: impl Fn(&T) -> *mut libc::c_char,
) -> Option<OsString> {
    let mut buf = vec![0u8; 1024];
    loop {
        let mut record = MaybeUninit::<T>::uninit();
        let mut result = ptr::null_mut();
        let status = call(
            record.as_mut_ptr(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            &mut result,
        );
        if status == libc::ERANGE && buf.len() < 1 << 20 {
            buf.resize(buf.len() * 2, 0);
            continue;
        }
        if status != 0 || result.is_null() {
            return None;
        }
        // SAFETY: a non-null result points at `record`, whose strings live in
        // `buf`, both of which are still alive here.
        let name = unsafe { CStr::from_ptr(name(&*result)) };
        return Some(OsStr::from_bytes(name.to_bytes()).to_owned());
    }
}

pub fn user_name(uid: u32) -> Option<OsString> {
    lookup::<libc::passwd>(
        |rec, buf, len, res| unsafe { libc::getpwuid_r(uid, rec, buf, len, res) },
        |rec| rec.pw_name,
    )
}

pub fn group_name(gid: u32) -> Option<OsString> {
    lookup::<libc::group>(
        |rec, buf, len, res| unsafe { libc::getgrgid_r(gid, rec, buf, len, res) },
        |rec| rec.gr_name,
    )
}
