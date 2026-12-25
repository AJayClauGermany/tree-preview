//! What differs between operating systems.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

/// What goes between the parts of a path when printing one.
pub const SEPARATOR: u8 = std::path::MAIN_SEPARATOR as u8;

pub fn is_separator(byte: u8) -> bool {
    std::path::is_separator(byte.into())
}

pub fn stdout_is_terminal() -> bool {
    use std::io::IsTerminal;
    std::io::stdout().is_terminal()
}
