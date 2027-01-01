//! Until version 0.2 this program was called Nightbook and kept the memory in `~/.nightbook`. The first start of a later
//! one brings that folder to `~/.vixi/memory` and leaves a link. Chats that are still open run the old program, and would
//! begin a second memory if nothing were there, not even for a moment. So the folder and the link change places in one
//! step, and where a system cannot do that, the memory stays where it is and is used from there.

use crate::{
    client::{Client, is_older},
    home::{DATABASE, Home, variable},
    share::Trouble,
};
use anyhow::{Context, Result, bail};
use std::{
    fs::{self, File, TryLockError},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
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
    if holds_memory(&new)? {
        return Ok(new);
    }
    if !holds_memory(&old)? {
        for link in [&old, &new] {
            // It may be on a disk that is not connected now. Nobody wants an empty one instead.
            if let Ok(target) = fs::read_link(link)
                && target != new
                && !link.exists()
            {
                let text = format!("{} leads to {}, which is not there.", link.display(), target.display());
                bail!(Trouble { text, help: Some("Connect the disk with your memory.".into()), needs: None });
            }
        }
        return Ok(new);
    }
    // Windows has no such step, and the old program would hold files in the folder.
    if cfg!(unix) { bring(old, new) } else { Ok(old) }
}

/// Takes the link away again that [`settle`] left.
pub fn forget(home: &Path) -> Result<()> {
    let [old, new] = folders(home);
    if fs::read_link(&old).is_ok_and(|target| target == new) {
        fs::remove_file(old)?;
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
    link(new, new)?;
    swap(old, new).inspect_err(|_| drop(fs::remove_file(new)))?;
    for folder in [above, old.parent().unwrap_or(old)] {
        let _ = File::open(folder).and_then(|folder| folder.sync_all());
    }
    Ok(())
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
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join(DATABASE), "").unwrap();
        assert_eq!(settle(home.path()).unwrap(), new);
    }
}
