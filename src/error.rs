//! Errors that are shown to the user as they are.
use std::io;

#[derive(Debug, Clone)]
pub struct Error(pub String);

pub type Result<T> = std::result::Result<T, Error>;

pub fn err(text: impl Into<String>) -> Error {
    Error(text.into())
}

pub fn fail<T>(text: impl Into<String>) -> Result<T> {
    Err(err(text))
}

/// Windows reports a file that the game holds open as one of these codes.
pub fn in_use(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(32 | 33 | 1224))
}

pub fn write_failed(e: &io::Error) -> Error {
    if in_use(e) {
        err("Could not save: the file is in use or the folder is read-only. Close PAYDAY 3 and try again.")
    } else {
        err(format!("Could not save the file: {e}"))
    }
}

pub fn read_failed(e: &io::Error) -> Error {
    err(format!("Could not read the mod files: {e}"))
}
