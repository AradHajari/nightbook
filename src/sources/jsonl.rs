//! Logs with one JSON object per line, which grow while we read them and may be compressed later.

use super::Batch;
use anyhow::Result;
use data_encoding::HEXLOWER;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

/// One batch ends after this much text, or after this much of the log. In bytes, like all sizes here.
const TEXT: usize = 4 << 20;
const SPAN: u64 = 256 << 20;
/// How much of the log before the cursor must be unchanged for the log to count as the same one.
const MARK: usize = 64 << 10;
/// A line that is longer is not read. No message is that long.
const LONGEST: u64 = 64 << 20;

/// An open log. Everything is read through one handle, so that a file which takes its place cannot mix with it.
pub struct Log {
    file: File,
    is_packed: bool,
}

/// How far a log was read, and a digest of what comes just before. No text of the log is kept.
#[derive(Default)]
struct Cursor {
    at: u64,
    marked: u64,
    digest: String,
}

impl Log {
    pub fn open(path: &Path) -> Result<Log> {
        Ok(Log { file: File::open(path)?, is_packed: path.extension().is_some_and(|e| e == "zst") })
    }

    /// Gives `take` every whole line after the cursor, with its position, until the log ends or the batch is full.
    /// Positions count uncompressed bytes, so they stay the same when a log is compressed.
    pub fn read(&self, cursor: &str, mut take: impl FnMut(i64, &[u8], &mut Batch)) -> Result<Batch> {
        let Cursor { mut at, marked, digest } = Cursor::parse(cursor).unwrap_or_default();
        let mut log = self.text(at - marked)?;
        let mut text = Vec::new();
        whole(log.by_ref().take(marked).read_to_end(&mut text))?;
        let mut batch = Batch { from_start: at == 0 || digest_of(&text) != digest, ..Batch::default() };
        if batch.from_start {
            at = 0;
            text.clear();
            log = self.text(0)?;
        }

        let (start, mut size) = (at, 0);
        while size < TEXT && at - start < SPAN {
            let Some((line, length)) = next(&mut log, &mut text)? else { break };
            let before = batch.turns.len();
            take(at as i64, line, &mut batch);
            size += batch.turns[before..].iter().map(|turn| turn.text.len()).sum::<usize>();
            at += length;
        }
        let mark = &text[text.len().saturating_sub(MARK)..];
        batch.cursor = format!("{at} {} {}", mark.len(), digest_of(mark));
        batch.more = size >= TEXT || at - start >= SPAN;
        Ok(batch)
    }

    /// The first thing `pick` finds near the start.
    pub fn find<T>(&self, mut pick: impl FnMut(Value) -> Option<T>) -> Result<Option<T>> {
        let mut log = self.text(0)?;
        let (mut at, mut text) = (0, Vec::new());
        while at < SPAN
            && let Some((line, length)) = next(&mut log, &mut text)?
        {
            if let Some(found) = serde_json::from_slice(line).ok().and_then(&mut pick) {
                return Ok(Some(found));
            }
            at += length;
        }
        Ok(None)
    }

    fn text(&self, at: u64) -> Result<Box<dyn BufRead + '_>> {
        let mut file = &self.file;
        if self.is_packed {
            file.rewind()?;
            let mut log = BufReader::new(zstd::Decoder::new(file)?);
            whole(io::copy(&mut log.by_ref().take(at), &mut io::sink()))?;
            return Ok(Box::new(log));
        }
        file.seek(SeekFrom::Start(at))?;
        Ok(Box::new(BufReader::with_capacity(1 << 18, file)))
    }
}

impl Cursor {
    fn parse(cursor: &str) -> Option<Cursor> {
        let mut parts = cursor.split(' ');
        let (at, marked) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        (marked <= at).then_some(Cursor { at, marked, digest: parts.next()?.into() })
    }
}

fn digest_of(bytes: &[u8]) -> String {
    HEXLOWER.encode(&Sha256::digest(bytes)[..16])
}

/// Adds the next line to the text before it, of which only the end is kept. Gives the line and its length, or nothing
/// at the end or if the line is still being written. A line that is too long comes back empty.
fn next<'a>(log: &mut impl BufRead, text: &'a mut Vec<u8>) -> Result<Option<(&'a [u8], u64)>> {
    let mut length = 0;
    loop {
        if text.len() > 16 * MARK {
            text.drain(..text.len() - MARK);
        }
        let from = text.len();
        whole(log.by_ref().take(LONGEST).read_until(b'\n', text))?;
        let piece = (text.len() - from) as u64;
        length += piece;
        if text[from..].ends_with(b"\n") {
            let line = if length == piece { &text[from..] } else { &[] };
            return Ok(Some((line, length)));
        }
        if piece < LONGEST {
            text.truncate(from);
            return Ok(None);
        }
    }
}

/// A compressed log that was cut short ends where it was cut.
fn whole<T: Default>(result: io::Result<T>) -> io::Result<T> {
    match result {
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => Ok(T::default()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_log_that_another_takes_the_place_of_is_read_to_its_end() {
        let folder = tempfile::tempdir().unwrap();
        let (path, other) = (folder.path().join("a.jsonl"), folder.path().join("b.jsonl"));
        std::fs::write(&path, "{\"id\": \"mine\"}\n\"my words\"\n").unwrap();
        std::fs::write(&other, "{\"id\": \"theirs\"}\n\"their words\"\n").unwrap();
        let log = Log::open(&path).unwrap();
        assert_eq!(log.find(|line| super::super::string(&line["id"])).unwrap().unwrap(), "mine");
        std::fs::rename(&other, &path).unwrap();
        let mut lines = Vec::new();
        log.read("", |_, line, _| lines.push(line.to_vec())).unwrap();
        assert_eq!(lines[1], b"\"my words\"\n");
    }

    #[test]
    fn a_line_that_is_too_long_is_skipped_and_every_line_counts_towards_a_batch() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.jsonl");
        let mut file = File::create(&path).unwrap();
        let mut piece = vec![b'x'; 1 << 20];
        (0..65).for_each(|_| file.write_all(&piece).unwrap());
        file.write_all(b"\nshort\n").unwrap();
        *piece.last_mut().unwrap() = b'\n';
        (0..200).for_each(|_| file.write_all(&piece).unwrap());

        let log = Log::open(&path).unwrap();
        let mut longest = 0;
        let mut lines = Vec::new();
        let mut take = |_, line: &[u8], _: &mut Batch| {
            longest = longest.max(line.len());
            lines.push(line.get(..6).unwrap_or_default().to_vec());
        };
        let first = log.read("", &mut take).unwrap();
        assert!(first.more, "it stops, although nobody said anything");
        let second = log.read(&first.cursor, &mut take).unwrap();
        assert!(!second.more && !second.from_start);
        assert_eq!((longest, lines.len()), (1 << 20, 202));
        assert_eq!(lines[..2], [b"".to_vec(), b"short\n".to_vec()]);
    }
}
