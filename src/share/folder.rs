//! Blobs as files: in our own folder, and in one that a cloud drive, Syncthing or a disk carries around.

use super::cloud::{self, Upload};
use super::{Entry, Name, Route, limits, split, trouble};
use crate::home::{is_unfinished, new_beside};
use anyhow::{Result, ensure};
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Clone)]
pub struct Folder {
    /// Our own folder, or the one that the person chose. No link below it is followed: whoever shares it can make one.
    base: PathBuf,
    root: PathBuf,
}

impl Folder {
    pub fn new(base: &Path, root: impl AsRef<Path>) -> Folder {
        Folder { base: base.into(), root: base.join(root) }
    }

    /// How long a file is, if it is there.
    pub fn size(&self, name: &str) -> Option<u64> {
        let file = fs::symlink_metadata(self.root.join(name)).ok()?;
        Some(file.len()).filter(|long| file.is_file() && *long > 0)
    }

    /// The folders in it, by name.
    pub fn groups(&self) -> Result<Vec<String>> {
        read_folder(&self.path("")?)
    }

    fn path(&self, name: &str) -> Result<PathBuf> {
        let path = if name.is_empty() { self.root.clone() } else { self.root.join(name) };
        for part in path.ancestors().take_while(|part| *part != self.base) {
            let is_link = fs::symlink_metadata(part).is_ok_and(|about| about.file_type().is_symlink());
            let help = "Vixi Memory uses no links there. Delete it, or choose another folder.";
            ensure!(!is_link, trouble(format!("{} is a link to somewhere else.", part.display()), help));
        }
        Ok(path)
    }
}

impl Route for Folder {
    fn list(&self) -> Result<Vec<Entry>> {
        let mut found = Vec::new();
        for group in self.groups()? {
            if group != "pair" && Name::of(&format!("{group}/report.{:016}", 0)).is_none() {
                continue;
            }
            let folder = self.path(&group)?;
            for file in read_folder(&folder)? {
                let Ok(about) = fs::symlink_metadata(folder.join(&file)) else { continue };
                let time = about.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                let is_old = time.elapsed().is_ok_and(|age| age > Duration::from_secs(3600));
                if is_unfinished(&file) && is_old {
                    // From a program that was stopped while it wrote.
                    let _ = fs::remove_file(folder.join(&file));
                }
                // iCloud shows a file it has not downloaded as `.name.icloud`, others as an empty one.
                let waiting = file.strip_prefix('.').and_then(|name| name.strip_suffix(".icloud"));
                let name = format!("{group}/{}", waiting.unwrap_or(&file));
                if split(&name).is_none() || !about.is_file() || about.len() == 0 {
                    continue;
                }
                // Whatever is only in the cloud was right when it went there.
                let size = waiting.is_none().then_some(about.len());
                found.push(Entry { name, tag: format!("{} {time:?}", about.len()), size });
                ensure!(found.len() <= limits::LISTED, "{} holds too many files", self.root.display());
            }
        }
        Ok(found)
    }

    fn get(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let path = self.path(name)?;
        if placeholder(&path).is_some_and(|file| file.exists()) {
            download(&path)?;
        }
        let mut options = File::options();
        options.read(true);
        // Neither follows a link nor waits for a pipe.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW | libc::O_NONBLOCK);
        let file = match options.open(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            file => file?,
        };
        let about = file.metadata()?;
        ensure!(about.is_file() && about.len() <= limits::BLOB, "{} is not one of our files", path.display());
        let mut bytes = Vec::new();
        file.take(limits::BLOB).read_to_end(&mut bytes)?;
        Ok(Some(bytes))
    }

    fn change(&self, put: &[(String, Vec<u8>)], delete: &[String]) -> Result<()> {
        for (name, bytes) in put {
            let path = self.path(name)?;
            fs::create_dir_all(path.parent().unwrap_or(&self.root))?;
            replace(&path, bytes)?;
        }
        for name in delete {
            let path = self.path(name)?;
            #[cfg(test)]
            super::tests::may_write()?;
            // What iCloud shows for a file that it took off this disk stands for it, also here.
            for path in [Some(path.clone()), placeholder(&path)].into_iter().flatten() {
                match fs::remove_file(path) {
                    Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
                    _ => {}
                }
            }
            // Leaves no empty folders of ours. This fails while something else is in there, which is right.
            for folder in path.ancestors().skip(1).take_while(|folder| *folder != self.base) {
                let _ = fs::remove_dir(folder);
            }
        }
        Ok(())
    }

    fn upload(&self, name: &str) -> Option<Upload> {
        cloud::upload(&self.path(name).ok()?)
    }
}

/// Replaces a file in one step, once all of it is on the disk.
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    #[cfg(test)]
    super::tests::may_write()?;
    let mut file = new_beside(path, bytes)?;
    // On a shared disk, the person's other computer may be another user. Everything here is sealed.
    #[cfg(unix)]
    file.as_file().set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o644))?;
    // Windows refuses while another program, such as a virus scanner, has the old one open.
    let mut tries = if cfg!(windows) { 10 } else { 1 };
    while let Err(error) = file.persist(path) {
        tries -= 1;
        ensure!(tries > 0, error.error);
        file = error.file;
        std::thread::sleep(Duration::from_millis(50));
    }
    #[cfg(unix)]
    if !cfg!(test) {
        File::open(path.parent().unwrap_or(path))?.sync_all()?;
    }
    Ok(())
}

/// The names in a folder; none if it is not there.
pub fn read_folder(path: &Path) -> Result<Vec<String>> {
    match fs::read_dir(path) {
        Ok(entries) => Ok(entries.flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect()),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

/// What iCloud shows for a file it has not downloaded.
fn placeholder(path: &Path) -> Option<PathBuf> {
    Some(path.with_file_name(format!(".{}.icloud", path.file_name()?.to_str()?)))
}

/// Asks iCloud for such a file, and waits a little for it.
fn download(path: &Path) -> Result<()> {
    if cfg!(target_os = "macos") {
        let ask = &mut std::process::Command::new("brctl");
        super::command::run(ask.arg("download").arg(path), &[], Duration::from_secs(5))?;
        for _ in 0..20 {
            if path.exists() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Err(trouble("Some files in the shared folder are not on this computer yet.", "Nothing: the next round gets them."))
}

/// The folders on this computer that something already carries to the person's other ones, with their names.
pub fn places(home: &Path) -> Vec<(String, PathBuf)> {
    let mut found = vec![
        ("iCloud Drive".to_owned(), home.join("Library/Mobile Documents/com~apple~CloudDocs")),
        ("iCloud Drive".to_owned(), home.join("iCloudDrive")),
        ("Dropbox".to_owned(), home.join("Dropbox")),
        ("OneDrive".to_owned(), home.join("OneDrive")),
        ("Google Drive".to_owned(), PathBuf::from(r"G:\My Drive")),
    ];
    // macOS keeps the others here, named `Dropbox`, `OneDrive-Personal` or `GoogleDrive-someone@example.com`.
    let cloud = home.join("Library/CloudStorage");
    for name in read_folder(&cloud).unwrap_or_default() {
        match name.split('-').next() {
            Some("Dropbox") => found.push(("Dropbox".into(), cloud.join(&name))),
            Some("OneDrive") => found.push((name.replacen('-', " ", 1), cloud.join(&name))),
            Some("GoogleDrive") => found.push(("Google Drive".into(), cloud.join(&name).join("My Drive"))),
            _ => {}
        }
    }
    for info in [home.join(".dropbox/info.json"), home.join(r"AppData\Local\Dropbox\info.json")] {
        let accounts: serde_json::Value =
            fs::read(info).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        let paths = accounts.as_object().into_iter().flatten().filter_map(|(_, account)| account["path"].as_str());
        found.extend(paths.map(|path| ("Dropbox".into(), path.into())));
    }
    for config in [
        "Library/Application Support/Syncthing/config.xml",
        ".local/state/syncthing/config.xml",
        ".config/syncthing/config.xml",
        r"AppData\Local\Syncthing\config.xml",
    ] {
        let text = fs::read_to_string(home.join(config)).unwrap_or_default();
        found.extend(syncthing(&text, home));
    }
    found.retain(|(_, path)| path.is_dir());
    let mut seen = std::collections::BTreeSet::new();
    found.retain(|(_, path)| seen.insert(path.canonicalize().unwrap_or(path.clone())));
    found
}

fn syncthing(config: &str, home: &Path) -> Vec<(String, PathBuf)> {
    let Ok(folders) = regex::Regex::new(r#"<folder\s[^>]*\bpath="([^"]+)""#) else { return Vec::new() };
    let paths = folders.captures_iter(config).map(|found| {
        let path = found[1].replace("&#34;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&amp;", "&");
        path.strip_prefix("~/").map_or_else(|| PathBuf::from(&path), |rest| home.join(rest))
    });
    paths.map(|path| (format!("Syncthing: {}", path.file_name().unwrap_or_default().to_string_lossy()), path)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Id;

    const FOLDER: &str = "00000000000000000000000000.0000000000000000";

    fn roster(n: u32) -> String {
        format!("{FOLDER}/roster.{n:016}")
    }

    #[test]
    fn keeps_blobs_and_hides_what_is_not_ours() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::new(home.path(), "Vixi Memory/v");
        assert!(folder.list().unwrap().is_empty());
        let name = format!("pair/{}.0", Id::random());
        folder.change(&[(name.clone(), b"one".to_vec())], &[]).unwrap();
        folder.change(&[(name.clone(), b"two".to_vec()), (roster(1), b"r".to_vec())], &[]).unwrap();
        let there = home.path().join("Vixi Memory/v");
        fs::write(there.join(FOLDER).join("notes.txt"), "mine").unwrap();
        fs::write(there.join(roster(2)), "").unwrap();
        fs::write(there.join(roster(3).replace('/', "/.") + ".icloud"), "x").unwrap();
        fs::create_dir_all(there.join("mine")).unwrap();
        let mut names: Vec<_> = folder.list().unwrap().into_iter().map(|entry| (entry.name, entry.size)).collect();
        let mut expected = [(name.clone(), Some(3)), (roster(1), Some(1)), (roster(3), None)];
        names.sort();
        expected.sort();
        assert_eq!(names, expected);
        assert_eq!(folder.get(&name).unwrap().unwrap(), b"two");
        assert_eq!(folder.get(&roster(4)).unwrap(), None);
        assert!(folder.get(&roster(3)).unwrap_err().to_string().contains("not on this computer yet"));
        folder.change(&[], &[name.clone(), name]).unwrap();
        assert_eq!(folder.list().unwrap().len(), 2);
    }

    #[test]
    fn deleting_everything_leaves_only_the_persons_folder() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::new(home.path(), "Vixi Memory/v");
        folder.change(&[(roster(1), b"r".to_vec())], &[]).unwrap();
        folder.change(&[], &[roster(1)]).unwrap();
        assert!(home.path().exists() && !home.path().join("Vixi Memory").exists());
    }

    /// A link in a shared folder reached files outside of it: they were read, replaced and deleted.
    #[cfg(unix)]
    #[test]
    fn follows_no_link_below_the_chosen_folder() {
        use std::os::unix::fs::symlink;
        let blob = || [(roster(1), b"r".to_vec())];
        for at in ["Vixi Memory", "Vixi Memory/v", &format!("Vixi Memory/v/{FOLDER}")] {
            let (home, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            // Everything below the link is really there, in the other place.
            let file = Path::new("Vixi Memory/v").join(roster(1));
            let mine = outside.path().join(file.strip_prefix(at).unwrap());
            fs::create_dir_all(mine.parent().unwrap()).unwrap();
            fs::write(&mine, "mine").unwrap();
            fs::create_dir_all(home.path().join(at).parent().unwrap()).unwrap();
            symlink(outside.path(), home.path().join(at)).unwrap();
            let folder = Folder::new(home.path(), "Vixi Memory/v");
            assert!(folder.list().is_err() && folder.get(&roster(1)).is_err(), "{at}");
            assert!(folder.change(&blob(), &[]).is_err() && folder.change(&[], &[roster(1)]).is_err());
            assert_eq!(fs::read(mine).unwrap(), b"mine");
        }
        // The folder itself may be one. A file that is one, or a pipe, is none of ours.
        let (home, real) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        symlink(real.path(), home.path().join("Shared")).unwrap();
        let folder = Folder::new(&home.path().join("Shared"), "Vixi Memory/v");
        folder.change(&blob(), &[]).unwrap();
        symlink("/dev/zero", real.path().join("Vixi Memory/v").join(roster(2))).unwrap();
        let pipe = std::process::Command::new("mkfifo").arg(real.path().join("Vixi Memory/v").join(roster(3))).status();
        assert!(pipe.unwrap().success());
        assert_eq!(folder.list().unwrap().len(), 1);
        assert!(folder.get(&roster(2)).is_err() && folder.get(&roster(3)).is_err());
    }

    #[test]
    fn a_tag_changes_with_the_file_and_old_leftovers_go() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::new(home.path(), "v");
        folder.change(&[(roster(1), b"r".to_vec())], &[]).unwrap();
        let there = home.path().join("v").join(FOLDER);
        let (file, part) = (home.path().join("v").join(roster(1)), there.join(".vixi-memory-x"));
        fs::write(&part, "half").unwrap();
        let set = |path: &Path, ago| {
            let time = SystemTime::now() - Duration::from_secs(ago);
            File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
        };
        let tag = || folder.list().unwrap().remove(0).tag;
        let first = tag();
        assert!(first == tag() && part.exists());
        set(&file, 60);
        set(&part, 4000);
        assert_ne!(first, tag());
        assert!(!part.exists());
    }

    #[test]
    fn finds_the_folders_that_exist() {
        let home = tempfile::tempdir().unwrap();
        for folder in ["Library/CloudStorage/GoogleDrive-a@b.c/My Drive", "Sync & Share", ".config/syncthing", "Box"] {
            fs::create_dir_all(home.path().join(folder)).unwrap();
        }
        fs::create_dir_all(home.path().join(".dropbox")).unwrap();
        let info = serde_json::json!({ "personal": { "path": home.path().join("Box") } });
        fs::write(home.path().join(".dropbox/info.json"), info.to_string()).unwrap();
        let config = r#"<folder id="a" label="b" path="~/Sync &amp; Share" type="sendreceive">
            <folder id="c" path="/nowhere/at/all">"#;
        fs::write(home.path().join(".config/syncthing/config.xml"), config).unwrap();
        let labels: Vec<_> = places(home.path()).into_iter().map(|(label, _)| label).collect();
        assert_eq!(labels, ["Google Drive", "Dropbox", "Syncthing: Sync & Share"]);
    }
}
