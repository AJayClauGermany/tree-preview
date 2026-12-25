//! The handful of libc calls needed to order, date and attribute files the way
//! `tree` does. All `unsafe` code in the crate lives here.

use std::cmp::Ordering;
use std::ffi::{CStr, CString, OsStr, OsString};
use std::mem::MaybeUninit;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::ptr;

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

/// Compares according to the locale's collation rules.
pub fn collate(a: &CStr, b: &CStr) -> Ordering {
    unsafe { libc::strcoll(a.as_ptr(), b.as_ptr()) }.cmp(&0)
}

pub fn stdout_is_terminal() -> bool {
    use std::io::IsTerminal;
    std::io::stdout().is_terminal()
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
