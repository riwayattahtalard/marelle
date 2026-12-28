//! Dev-OS fork: Marelle as the home app of Windows 11's Xbox mode (the full
//! screen experience of the handhelds), instead of the Xbox app.
//!
//! Windows only takes a home app from a package that says it is one. Marelle
//! isn't a package, so it registers a small one for this user: a manifest,
//! a logo and `marelle-home.exe`, in `%LOCALAPPDATA%\Marelle Home`. That
//! program opens Marelle in Big Picture and ends. The choice itself is this
//! user's `GamingHomeApp`; the one before is kept, and comes back when the
//! setting is turned off.
//!
//! The package isn't signed: Windows wants its developer mode while it is
//! registered. It is turned on for that moment only, by a copy of the program
//! started as administrator, then put back as it was.
//!
//! The way was found by FullScreenExperienceShell and AnyFSE (both MIT).

pub mod files;

#[cfg(windows)]
mod developer_mode;
#[cfg(windows)]
mod home;
#[cfg(windows)]
mod open;
#[cfg(windows)]
mod package;

#[cfg(windows)]
pub use developer_mode::hold as hold_developer_mode;
#[cfg(windows)]
pub use home::{HomeApp, supported};
#[cfg(windows)]
pub use open::open;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The administrator's prompt was refused.
    Refused,
    /// Windows wouldn't register the package.
    Windows(String),
    /// The files couldn't be written.
    Files(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Refused => f.write_str("the administrator's prompt was refused"),
            Error::Windows(why) => write!(f, "Windows: {why}"),
            Error::Files(why) => write!(f, "files: {why}"),
        }
    }
}

impl std::error::Error for Error {}
