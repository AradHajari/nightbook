//! What we read and write at most. All of it is checked before anything is opened.

use std::time::Duration;

/// One blob.
pub const BLOB: u64 = 8 << 20;
pub const ROSTER: usize = 1 << 20;
pub const REPORT: usize = 64 << 10;
/// One message while a computer is added.
pub const MESSAGE: usize = 16 << 10;
/// The text of a file of records that we make, and so also one record.
pub const TEXT: usize = if cfg!(test) { 64 << 10 } else { 4 << 20 };
/// The text of one that we read.
pub const UNPACKED: u64 = 8 << 20;
/// age reads a header again from its start for every line, so one with thousands would keep us busy for hours. This is
/// what [`MEMBERS`] need.
pub const HEADER: usize = 128 << 10;
pub const HEADER_LINES: usize = 256;

pub const MEMBERS: usize = 60;
/// Vault keys, one more with each removal. After that many, a new vault has to be started.
pub const KEYS: usize = 4096;
/// Computers that were removed and that a roster still names, the last ones.
pub const FORMER: usize = 200;
/// Files of former computers that the person is asked about at once. What is new in them is kept in memory until then.
pub const LEFT: usize = 32;
/// Names on a way.
pub const LISTED: usize = 100_000;
/// Rosters that are read on a way at once, and reports too.
pub const LISTS: usize = 1000;
/// Files that a way is asked for in one step.
pub const AT_ONCE: usize = 64;
/// How much is written to a way in one step.
pub const BATCH: usize = 32 << 20;

/// What one round reads. The next one goes on.
pub const ROUND: (Duration, u64) = (Duration::from_secs(5 * 60), 512 << 20);
/// Rounds in a row that find something new each time.
pub const ROUNDS: usize = 50;
