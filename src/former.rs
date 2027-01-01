//! Until version 0.2 this program was called Nightbook and kept the memory in `~/.nightbook`. The first start of a later
//! one brings that folder to `~/.vixi/memory` and leaves a link. Chats that are still open run the old program, and would
//! begin a second memory if nothing were there, not even for a moment. So the folder and the link change places in one
//! step, and where a system cannot do that, the memory stays where it is and is used from there.

use crate::{
    app::Settings,
    client::{Client, is_older},
    home::{DATABASE, Home, SETTINGS, is_missing, is_ours, leads_somewhere, variable},
    share::Trouble,
    store::Store,
};
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value};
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
    match (holds_memory(&old)?, holds_memory(&new)?) {
        (true, true) if is_same(&old, &new)? => Ok(new),
        (true, true) if !is_same(&old.join(DATABASE), &new.join(DATABASE))? => bail!(two_memories(&old, &new)),
        (true, true) if chooses_else(&old, &new)? => bail!(two_choices(&old, &new)),
        // Somebody moved the memory by hand, and not what says which chats not to read.
        (false, true) if !is_link(&old, &new) && holds_choices(&old)? && chooses_else(&old, &new)? => {
            bail!(left_behind(&old, &new))
        }
        (_, true) => Ok(new),
        (false, false) if !is_link(&old, &new) && holds_choices(&old)? && !holds_only_ours(&old)? => {
            bail!(left_behind(&old, &new))
        }
        (was_used, false) if was_used || !is_link(&old, &new) && holds_choices(&old)? => {
            // Windows has no such step, and the old program would hold files in the folder.
            if cfg!(unix) { bring(old, new) } else { Ok(old) }
        }
        _ => {
            for folder in [&old, &new] {
                if is_link(folder, &new) {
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

/// One memory for both names, but the settings of the old folder are not those of the new one. They may say which chats
/// not to read, so neither is taken in silence. An old folder without any says nothing.
fn chooses_else(old: &Path, new: &Path) -> Result<bool> {
    let [old, new] = [old, new].map(|folder| match fs::read(folder.join(SETTINGS)) {
        Err(error) if error.kind() == ErrorKind::NotFound && !folder.join(SETTINGS).is_symlink() => Ok(None),
        bytes => bytes.map(Some),
    });
    // What cannot be read is not known to be the same.
    Ok(match (old, new) {
        (Ok(None), _) => false,
        (Ok(old), Ok(new)) => old != new,
        _ => true,
    })
}

fn two_choices(old: &Path, new: &Path) -> Trouble {
    let [one, two] = [old, new].map(|folder| folder.display().to_string());
    let text = format!("{one} and {two} have different settings for the same memory.");
    // Not a copy in both: they would differ again with the next change.
    let help = format!(
        "Put the {SETTINGS} that is right into {two} and take the one in {one} away, then start again. Nothing was \
         changed, and no chats were read."
    );
    Trouble { text, help: Some(help), needs: None }
}

/// The memory was moved by hand, or something else is beside the settings, so the folder is not ours to move.
fn left_behind(old: &Path, new: &Path) -> Trouble {
    let text = format!("The {SETTINGS} of Nightbook is still in {}.", old.display());
    let make = if new.exists() { "" } else { " (make that folder first)" };
    let help = format!(
        "If it is right, move it to {}{make}, otherwise delete it. Then start again. Nothing was changed, and no chats \
         were read.",
        new.display()
    );
    Trouble { text, help: Some(help), needs: None }
}

fn count(notes: usize) -> String {
    if notes == 1 { "1 memory".into() } else { format!("{notes} memories") }
}

/// How many memories a database has, as `status` counts them. Looking must not leave anything beside it, and
/// where no process has it open, only `immutable` promises that.
fn notes_in(database: &Path) -> Result<usize> {
    let path =
        database.to_string_lossy().replace('\\', "/").replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    let is_open = database.with_extension("db-wal").exists();
    let how = if is_open { "mode=ro" } else { "immutable=1" };
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
    let all = Connection::open_with_flags(format!("file:///{}?{how}", path.trim_start_matches('/')), flags)?;
    Store::count_in(all)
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
    is_link(&old, &new)
}

fn is_link(link: &Path, to: &Path) -> bool {
    fs::read_link(link).is_ok_and(|target| target == to)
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
        Err(error) if is_missing(&error) => Ok(false),
        Err(_) if is_placeholder(folder) => Ok(false),
        Err(error) => Err(error).with_context(|| format!("Cannot look into {}", folder.display())),
    }
}

/// Whether it has settings without a memory. They can say which chats not to read before there is one. Another program may
/// be called Nightbook too, and its settings say something else.
fn holds_choices(folder: &Path) -> Result<bool> {
    if fs::symlink_metadata(folder.join(SETTINGS)).is_err() {
        return Ok(false);
    }
    let read = |bytes: Vec<u8>| serde_json::from_slice::<Map<String, Value>>(&bytes).ok();
    match fs::read(folder.join(SETTINGS)).ok().and_then(read) {
        Some(these) if !these.is_empty() => {
            let ours = serde_json::to_value(Settings::default())?;
            // Which chats not to read counts, whatever else somebody has written there.
            Ok(these.contains_key("unread") || these.keys().all(|key| ours.get(key).is_some()))
        }
        // What is in it does not say whose it is.
        _ => holds_only_ours(folder),
    }
}

fn holds_only_ours(folder: &Path) -> Result<bool> {
    for entry in fs::read_dir(folder)? {
        if !is_ours(&entry?.file_name().to_string_lossy()) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A link to itself, for the moment before the two change places. A start that was killed then leaves it.
fn is_placeholder(folder: &Path) -> bool {
    is_link(folder, folder)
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
    let is_there = holds_memory(&new)? || is_link(&old, &new);
    Ok(if is_there || change_places(&old, &new).is_ok() { new } else { old })
}

fn change_places(old: &Path, new: &Path) -> io::Result<()> {
    // From the new place it could lead to something else, such as settings that do not say which chats to leave out. Where
    // a link ends can hang on any other one on its way, so a folder with one in it stays.
    if has_link(old)? {
        return Err(ErrorKind::Unsupported.into());
    }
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

fn has_link(folder: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() || kind.is_dir() && has_link(&entry.path())? {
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
        // On Windows it stays where it is.
        let expected = if cfg!(windows) { &old } else { &new };
        for _ in 0..2 {
            assert_eq!(&settle(home.path()).unwrap(), expected, "only settings, that may say no to something");
        }
        fs::write(old.join(DATABASE), "").unwrap();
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
        // Settings that were left behind count, whatever is beside them. Those of another program do not.
        fs::create_dir(&old).unwrap();
        let no = r#"{"unread": ["claude"]}"#;
        let is_chosen = || match settle(home.path()) {
            Ok(folder) => folder == new,
            Err(error) => {
                let error = error.to_string();
                assert!(error.starts_with("The settings.json of Nightbook is still in "), "{error}");
                false
            }
        };
        for is_alone in [true, false] {
            if !is_alone {
                fs::write(old.join("settings.json.bak"), "{}").unwrap();
            }
            let mixed = r#"{"models": false, "unread": ["claude"], "theme": "dark"}"#;
            for (settings, expected) in [(r#"{"theme": "dark"}"#, true), (no, false), (mixed, false)] {
                fs::write(old.join("settings.json"), settings).unwrap();
                assert_eq!(is_chosen(), expected, "{settings}");
            }
        }
        // Without a memory too, if the folder is not ours alone.
        fs::remove_dir_all(&new).unwrap();
        assert!(!is_chosen());
        // Whoever does what it says can change the settings after that.
        fs::create_dir_all(&new).unwrap();
        fs::rename(old.join("settings.json"), new.join("settings.json")).unwrap();
        assert!(is_chosen());
        fs::write(new.join("settings.json"), "{}").unwrap();
        fs::write(new.join(DATABASE), "").unwrap();
        assert!(is_chosen());
    }

    #[test]
    fn settings_of_another_program_are_not_ours() {
        let home = tempfile::tempdir().unwrap();
        let [old, new] = folders(home.path());
        fs::create_dir(&old).unwrap();
        for name in [SETTINGS, "chapters"] {
            fs::write(old.join(name), "{}").unwrap();
        }
        assert_eq!(settle(home.path()).unwrap(), new);
        assert!(!old.is_symlink());
    }

    /// One that was replaced counts again when what replaced it is forgotten, as in `status`.
    #[test]
    fn the_memories_are_counted_as_everywhere() {
        use crate::record::{Body, Field, Id, Note, now};
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(DATABASE);
        let mut store = Store::open(&file).unwrap();
        let note = |text: &str, replaces| Note {
            id: Id::random(),
            text: text.into(),
            made: now(),
            replaces,
            ..Note::default()
        };
        let friday = note("Plays chess on Fridays.", vec![]);
        let sunday = note("Plays chess on Sundays.", vec![friday.id.clone()]);
        let hide = |note: &Note| Body::Mark { target: note.id.clone(), field: Field::Hidden, on: true, used: None };
        let steps =
            [(Body::Note(friday.clone()), 1), (Body::Note(sunday.clone()), 1), (hide(&sunday), 1), (hide(&friday), 0)];
        for (step, left) in steps {
            store.write(vec![step]).unwrap();
            assert_eq!((notes_in(&file).unwrap(), store.standing().unwrap().len()), (left, left));
        }
    }

    /// Folders with links of every kind in them, and beside them files that a link would find from another place.
    #[cfg(unix)]
    mod moves {
        use super::*;
        use proptest::prelude::*;
        use std::os::unix::fs::{MetadataExt, symlink};

        const NAMES: [&str; 8] = ["memory.db", "settings.json", "share", "models", "log.txt", "current", "a", "b"];

        fn target() -> impl Strategy<Value = String> {
            let step = prop::sample::select(vec![
                "..",
                ".",
                "current",
                "share",
                "models",
                "a",
                "b",
                "memory.db",
                "settings.json",
                "choices.json",
                ".nightbook",
                ".vixi",
                "memory",
                "other",
            ]);
            let steps = prop::collection::vec(step, 1..5).prop_map(|steps| steps.join("/"));
            // `HOME` is the home folder: an absolute link.
            (any::<bool>(), steps).prop_map(|(is_far, steps)| if is_far { format!("HOME/{steps}") } else { steps })
        }

        /// What every path in the folder leads to, three names deep: a file by its number, or nothing.
        fn all(folder: &Path, depth: usize) -> Vec<Option<(u64, u64)>> {
            let of = |name: &&str| {
                let path = folder.join(name);
                let is = fs::metadata(&path).map(|data| (data.dev(), data.ino())).ok();
                let inner = if depth > 1 { all(&path, depth - 1) } else { vec![] };
                std::iter::once(is).chain(inner)
            };
            NAMES.iter().flat_map(of).collect()
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(400))]
            #[test]
            fn every_path_leads_where_it_led(
                links in prop::collection::vec((0..3usize, prop::sample::select(NAMES.to_vec()), target()), 0..4),
                is_kept_elsewhere in any::<bool>(),
                above in 0..3,
                has_settings in any::<bool>(),
            ) {
                let home = tempfile::tempdir().unwrap();
                let at = |name: &str| home.path().join(name);
                let [old, new] = folders(home.path());
                fs::create_dir_all(at("other/memory")).unwrap();
                match above {
                    0 => {}
                    1 => fs::create_dir(at(".vixi")).unwrap(),
                    _ => symlink("other", at(".vixi")).unwrap(),
                }
                for place in ["choices.json", "settings.json", "other/choices.json", "other/settings.json"] {
                    fs::write(at(place), place).unwrap();
                }
                let real = if is_kept_elsewhere { at("other/disk") } else { old.clone() };
                fs::create_dir(&real).unwrap();
                if is_kept_elsewhere {
                    symlink("other/disk", &old).unwrap();
                }
                for folder in ["share", "models"] {
                    fs::create_dir(real.join(folder)).unwrap();
                }
                for (folder, name, target) in &links {
                    let target = target.replace("HOME", home.path().to_str().unwrap());
                    let _ = symlink(target, real.join(["", "share", "models"][*folder]).join(name));
                }
                for name in [DATABASE, SETTINGS].iter().take(1 + usize::from(has_settings)) {
                    if !real.join(name).is_symlink() {
                        fs::write(real.join(name), name).unwrap();
                    }
                }
                let before = all(&old, 3);
                if let Ok(folder) = settle(home.path()) {
                    prop_assert!(folder == new || folder == old);
                    prop_assert!(all(&folder, 3) == before, "{}", folder.display());
                    if has_link(&real).is_ok_and(|has| !has) {
                        prop_assert_eq!(&folder, &new, "nothing keeps it");
                    }
                }
                prop_assert!(all(&old, 3) == before, "the old name");
            }
        }
    }
}
