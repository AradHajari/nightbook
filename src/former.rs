//! Until version 0.2 this program was called Nightbook and kept the memory in `~/.nightbook`. The first start of a later
//! one brings that folder to `~/.vixi/memory` and leaves a link. Chats that are still open run the old program, and would
//! begin a second memory if nothing were there, not even for a moment. So the folder and the link change places in one
//! step, and where a system cannot do that, the memory stays where it is and is used from there.

use crate::{
    client::{Client, is_older},
    home::{DATABASE, Home, leads_somewhere, variable},
    share::Trouble,
};
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags};
use std::{
    fs::{self, File, TryLockError},
    io::{self, ErrorKind},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

/// The old process gets this long to end.
const PATIENCE: Duration = Duration::from_secs(20);

fn folders(home: &Path) -> [PathBuf; 2] {
    [home.join(".nightbook"), home.join(".vixi/memory")]
}

/// The folder of the memory, where the person chose none.
pub fn settle(home: &Path) -> Result<PathBuf> {
    let [old, new] = folders(home);
    match (holds_memory(&old)?, holds_memory(&new)?) {
        (true, true) if !is_same(&old.join(DATABASE), &new.join(DATABASE))? => bail!(two_memories(&old, &new)),
        (_, true) => Ok(new),
        // Windows has no such step, and the old program would hold files in the folder.
        (true, false) => {
            if cfg!(unix) {
                bring(old, new)
            } else {
                Ok(old)
            }
        }
        (false, false) => {
            for folder in [&old, &new] {
                if fs::read_link(folder).is_ok_and(|target| target == new) {
                    continue;
                }
                for link in [folder, &folder.join(DATABASE)] {
                    leads_somewhere(link, "Connect the disk with your memory.")?;
                }
            }
            Ok(new)
        }
    }
}

/// Whether two names are of one file.
fn is_same(a: &Path, b: &Path) -> Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let of = |path| fs::metadata(path).map(|data| (data.dev(), data.ino()));
        Ok(of(a)? == of(b)?)
    }
    #[cfg(windows)]
    Ok(a.canonicalize()? == b.canonicalize()?)
}

/// An old program that went on after the move was taken back, or somebody who tried the new one beside it. Only the person
/// knows which one is theirs, and what is saved in the other one would be missed.
fn two_memories(old: &Path, new: &Path) -> Trouble {
    let [one, two] = [old, new].map(|folder| {
        let notes =
            notes_in(&folder.join(DATABASE)).map(|notes| format!("with {}, ", count(notes))).unwrap_or_default();
        format!("{} ({notes}changed last on {})", folder.display(), changed(folder))
    });
    let help = "Close your AI apps, move the folder that you do not want to another place, then start again. Nothing was \
                changed.";
    Trouble { text: format!("There are two memories: {one} and {two}."), help: Some(help.into()), needs: None }
}

fn count(notes: i64) -> String {
    if notes == 1 { "1 memory".into() } else { format!("{notes} memories") }
}

/// How many memories a database has that were not replaced or forgotten. Looking must not leave anything beside it, and
/// where no process has it open, only `immutable` promises that.
fn notes_in(database: &Path) -> Result<i64> {
    let path =
        database.to_string_lossy().replace('\\', "/").replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    let is_open = database.with_extension("db-wal").exists();
    let how = if is_open { "mode=ro" } else { "immutable=1" };
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
    let all = Connection::open_with_flags(format!("file:///{}?{how}", path.trim_start_matches('/')), flags)?;
    let sql = "SELECT count(*) FROM item WHERE note IS NOT NULL AND id NOT IN (SELECT old FROM replaces)
               AND n IN (SELECT item FROM passage)";
    Ok(all.query_row(sql, [], |row| row.get(0))?)
}

fn changed(folder: &Path) -> String {
    let files = [DATABASE.to_string(), format!("{DATABASE}-wal")];
    let times = files.iter().filter_map(|name| fs::metadata(folder.join(name)).ok()?.modified().ok());
    let last = times.max().and_then(|time| jiff::Timestamp::try_from(time).ok()).unwrap_or_default();
    last.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d at %H:%M").to_string()
}

/// Whether the old folder is the link that [`settle`] left.
pub fn is_moved(home: &Path) -> bool {
    let [old, new] = folders(home);
    fs::read_link(old).is_ok_and(|target| target == new)
}

/// Takes that link away again.
pub fn forget(home: &Path) -> Result<()> {
    if is_moved(home) {
        fs::remove_file(&folders(home)[0])?;
    }
    Ok(())
}

/// Where version 0.2 was installed on Windows. `install.ps1` keeps a copy of the new program there for open chats.
pub fn program_folder() -> Option<PathBuf> {
    let folder = variable("LOCALAPPDATA")?.join(r"Programs\Nightbook");
    (cfg!(windows) && folder.join("nightbook.exe").exists()).then_some(folder)
}

/// An error that leaves this open is one: a new memory must not begin beside one that cannot be seen now.
fn holds_memory(folder: &Path) -> Result<bool> {
    match fs::metadata(folder.join(DATABASE)) {
        Ok(_) => Ok(true),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(false),
        Err(_) if is_placeholder(folder) => Ok(false),
        Err(error) => Err(error).with_context(|| format!("Cannot look into {}", folder.display())),
    }
}

/// A link to itself, for the moment before the two change places. A start that was killed then leaves it.
fn is_placeholder(folder: &Path) -> bool {
    fs::read_link(folder).is_ok_and(|target| target == folder)
}

/// Whoever holds the lock in the folder has it alone: no process works in it, and no other start brings it somewhere.
fn bring(old: PathBuf, new: PathBuf) -> Result<PathBuf> {
    let closed = || format!("Vixi Memory cannot write in {}", old.display());
    let client = Client::new(Home::at(old.clone()).with_context(closed)?);
    let lock = File::create(old.join("lock")).with_context(closed)?;
    let start = Instant::now();
    while let Err(error) = lock.try_lock() {
        if let TryLockError::Error(error) = error {
            return Err(error.into());
        }
        let running = client.running();
        match &running {
            // Another start was faster, or the memory had to stay here before.
            Some(address) if !is_older(&address.version) => return Ok(if holds_memory(&new)? { new } else { old }),
            Some(address) => client.stop(address),
            None => {}
        }
        if start.elapsed() > PATIENCE {
            let process = running.map(|address| address.process).or_else(|| Some(client.last()?.process));
            let which = process.map(|process| format!(" (process {process})")).unwrap_or_default();
            let text = format!("The old Nightbook{which} does not end, so your memory is still in {}.", old.display());
            let help = "End that process or restart the computer, then try again. Nothing was changed.";
            bail!(Trouble { text, help: Some(help.into()), needs: None });
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(if holds_memory(&new)? || change_places(&old, &new).is_ok() { new } else { old })
}

fn change_places(old: &Path, new: &Path) -> io::Result<()> {
    let above = new.parent().unwrap_or(new);
    fs::create_dir_all(above)?;
    if is_placeholder(new) {
        fs::remove_file(new)?;
    }
    // Only if it is empty.
    let _ = fs::remove_dir(new);
    // The person keeps the memory somewhere else and has a link there themselves.
    if old.is_symlink() {
        return link(&old.canonicalize()?, new);
    }
    // What it leads to would be something else, or nothing, from the new place.
    if leads_out(old, 0)? {
        return Err(ErrorKind::Unsupported.into());
    }
    link(new, new)?;
    swap(old, new).inspect_err(|_| drop(fs::remove_file(new)))?;
    for folder in [above, old.parent().unwrap_or(old)] {
        let _ = File::open(folder).and_then(|folder| folder.sync_all());
    }
    Ok(())
}

/// Whether a link in the folder, so many folders deep, finds its target by the place where the memory is.
fn leads_out(folder: &Path, depth: i32) -> io::Result<bool> {
    for entry in fs::read_dir(folder)? {
        let (path, kind) = {
            let entry = entry?;
            (entry.path(), entry.file_type()?)
        };
        let is_out = if kind.is_symlink() {
            let target = fs::read_link(&path)?;
            let mut deep = depth;
            !target.is_absolute()
                && target.components().any(|part| {
                    deep += if part == Component::ParentDir { -1 } else { i32::from(part != Component::CurDir) };
                    deep < 0
                })
        } else {
            kind.is_dir() && leads_out(&path, depth + 1)?
        };
        if is_out {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(unix)]
fn link(target: &Path, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

/// Both names change places in one step. Not every disk can do that, and two disks never can.
#[cfg(unix)]
fn swap(a: &Path, b: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let [a, b] = [a, b].map(|path| CString::new(path.as_os_str().as_bytes()));
    let (a, b) = (a?, b?);
    #[cfg(target_os = "macos")]
    let done = unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) };
    #[cfg(not(target_os = "macos"))]
    let done = unsafe {
        let here = libc::AT_FDCWD;
        libc::syscall(libc::SYS_renameat2, here, a.as_ptr(), here, b.as_ptr(), libc::RENAME_EXCHANGE)
    };
    if done == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(windows)]
fn link(_: &Path, _: &Path) -> io::Result<()> {
    Err(ErrorKind::Unsupported.into())
}

#[cfg(windows)]
fn swap(_: &Path, _: &Path) -> io::Result<()> {
    Err(ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rest is in `tests/former.rs`, with processes.
    #[test]
    fn the_memory_is_looked_for_in_both_places() {
        let home = tempfile::tempdir().unwrap();
        let [old, new] = folders(home.path());
        assert_eq!(settle(home.path()).unwrap(), new, "nothing is there yet");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("settings.json"), "{}").unwrap();
        assert_eq!(settle(home.path()).unwrap(), new, "a folder without a memory");
        fs::write(old.join(DATABASE), "").unwrap();
        // On Windows it stays where it is.
        let expected = if cfg!(windows) { &old } else { &new };
        for _ in 0..2 {
            assert_eq!(&settle(home.path()).unwrap(), expected);
        }
        assert!(old.join(DATABASE).exists() && old.join("settings.json").exists());
        // Another one is not chosen in silence.
        let _ = fs::remove_file(&old);
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join(DATABASE), "").unwrap();
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join(DATABASE), "").unwrap();
        let error = settle(home.path()).unwrap_err().to_string();
        assert!(error.starts_with("There are two memories: ") && error.contains("changed last on 20"), "{error}");
        fs::remove_dir_all(&old).unwrap();
        assert_eq!(settle(home.path()).unwrap(), new);
    }
}
