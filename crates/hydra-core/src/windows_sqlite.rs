//! Dev-OS fork: reads a small SQLite file with the library Windows has
//! (`hydra-launch/src/galaxy.rs` links the same one: a second SQLite in the
//! app wouldn't link). Every value comes back as its text.

use std::ffi::{CString, c_char, c_int, c_void};
use std::path::Path;
use std::ptr::{null, null_mut};

const OK: c_int = 0;
const ROW: c_int = 100;
const DONE: c_int = 101;
const READ_ONLY: c_int = 0x1;
/// The store may be writing at that moment.
const WAIT_MS: c_int = 500;

#[link(name = "winsqlite3")]
unsafe extern "C" {
    fn sqlite3_open_v2(
        filename: *const c_char,
        database: *mut *mut c_void,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_busy_timeout(database: *mut c_void, milliseconds: c_int) -> c_int;
    fn sqlite3_prepare_v2(
        database: *mut c_void,
        sql: *const c_char,
        bytes: c_int,
        statement: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_step(statement: *mut c_void) -> c_int;
    fn sqlite3_column_count(statement: *mut c_void) -> c_int;
    fn sqlite3_column_text(statement: *mut c_void, column: c_int) -> *const u8;
    fn sqlite3_column_bytes(statement: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_finalize(statement: *mut c_void) -> c_int;
    fn sqlite3_close(database: *mut c_void) -> c_int;
}

struct Database(*mut c_void);

impl Drop for Database {
    fn drop(&mut self) {
        // SAFETY: opened by `open`, closed once; null is allowed
        unsafe { sqlite3_close(self.0) };
    }
}

struct Statement(*mut c_void);

impl Drop for Statement {
    fn drop(&mut self) {
        // SAFETY: made by `run`, ended once, before its database; null is
        // allowed
        unsafe { sqlite3_finalize(self.0) };
    }
}

fn open(file: &Path, flags: c_int) -> Result<Database, c_int> {
    let name = CString::new(file.to_string_lossy().as_bytes()).map_err(|_| -1)?;
    let mut handle = null_mut();
    // SAFETY: a name ended by a zero, and a place for the handle
    let opened = unsafe { sqlite3_open_v2(name.as_ptr(), &mut handle, flags, null()) };
    let database = Database(handle);
    if opened != OK {
        return Err(opened);
    }
    // SAFETY: just opened
    unsafe { sqlite3_busy_timeout(database.0, WAIT_MS) };
    Ok(database)
}

fn run(database: &Database, question: &str) -> Result<Vec<Vec<String>>, c_int> {
    let question = CString::new(question).map_err(|_| -1)?;
    let mut handle = null_mut();
    // SAFETY: an open database and a question ended by a zero
    let prepared =
        unsafe { sqlite3_prepare_v2(database.0, question.as_ptr(), -1, &mut handle, null_mut()) };
    let statement = Statement(handle);
    if prepared != OK {
        return Err(prepared);
    }
    let mut rows = Vec::new();
    loop {
        // SAFETY: a prepared statement, here and below
        match unsafe { sqlite3_step(statement.0) } {
            DONE => return Ok(rows),
            ROW => {}
            error => return Err(error),
        }
        let count = unsafe { sqlite3_column_count(statement.0) };
        let row = (0..count)
            .map(|column| {
                let text = unsafe { sqlite3_column_text(statement.0, column) };
                let length = unsafe { sqlite3_column_bytes(statement.0, column) };
                if text.is_null() || length <= 0 {
                    return String::new();
                }
                // SAFETY: that many bytes, valid until the next step
                let bytes = unsafe { std::slice::from_raw_parts(text, length as usize) };
                String::from_utf8_lossy(bytes).into_owned()
            })
            .collect();
        rows.push(row);
    }
}

/// The rows of an answer, each value as its text (empty for none). Nothing
/// when the file isn't there or isn't what was expected.
pub fn rows(file: &Path, question: &str) -> Vec<Vec<String>> {
    if !file.is_file() {
        return Vec::new();
    }
    open(file, READ_ONLY)
        .and_then(|database| run(&database, question))
        .unwrap_or_else(|error| {
            log::warn!("{} can't be read (SQLite {error})", file.display());
            Vec::new()
        })
}

/// Makes a file for a test, one statement after the other.
#[cfg(test)]
pub fn write(file: &Path, statements: &[&str]) {
    const READ_WRITE: c_int = 0x2;
    const CREATE: c_int = 0x4;
    let database = open(file, READ_WRITE | CREATE).expect("a file");
    for one in statements {
        run(&database, one).unwrap_or_else(|error| panic!("{one}: {error}"));
    }
}
