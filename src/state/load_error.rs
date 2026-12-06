//! What a file that would not open is said to be: its name, one plain sentence and the next step, with the reader's own words kept for the details.

use std::path::Path;

/// The window's title and the status bar's line: what was being done, to which file.
pub fn headline(path: &Path) -> String {
    tr!("Could not open {jobs}", jobs = super::jobs::file_name(path))
}

/// One plain sentence for why an open ended, `no_reader` when no reader is registered for the kind of file, and what to do next.
///
/// ⚠ The reader's words (a hex magic number, a type of the engine) are never in it: they are the details of the window and the Log's.
pub fn plain_reason(no_reader: bool) -> &'static str {
    if no_reader {
        tr!("OpenRage cannot open this kind of file yet. Nothing was changed; choose another file.")
    } else {
        tr!("OpenRage could not read this file as the kind of game file its name says. It may be damaged, or be another kind of file with the wrong ending. Nothing was changed; choose another file.")
    }
}
