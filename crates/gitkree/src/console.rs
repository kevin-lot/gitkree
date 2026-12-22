//! The output of the app on the terminal.

use std::io::{
    self,
    Write as _,
};

/// Writes a line on the standard error. There is no other place to report a failure of this write.
pub(crate) fn error(message: &str) {
    writeln!(io::stderr(), "{message}").unwrap_or_default();
}

/// Writes a text on the standard output.
pub(crate) fn print(text: &str) -> io::Result<()> {
    return io::stdout().write_all(text.as_bytes());
}
