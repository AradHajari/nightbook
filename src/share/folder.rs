//! Blobs as files: in our own folder, and in one that a cloud drive, Syncthing or a disk carries around.

use super::{LARGEST, Route, split, trouble};
use anyhow::{Context, Result, ensure};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone)]
pub struct Folder {
    root: PathBuf,
}

impl Folder {
    pub fn new(root: PathBuf) -> Folder {
        Folder { root }
    }

    pub fn has(&self, name: &str) -> bool {
        self.root.join(name).is_file()
    }

    pub fn size(&self, name: &str) -> u64 {
        fs::metadata(self.root.join(name)).map_or(0, |file| file.len())
    }
}

impl Route for Folder {
    fn list(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        for group in read_folder(&self.root)? {
            for file in read_folder(&self.root.join(&group))? {
                // iCloud shows a file it has not downloaded as `.name.icloud`, others as an empty one.
                let waiting = file.strip_prefix('.').and_then(|name| name.strip_suffix(".icloud"));
                let name = format!("{group}/{}", waiting.unwrap_or(&file));
                if split(&name).is_some() && (waiting.is_some() || self.size(&name) > 0) {
                    names.push(name);
                }
            }
        }
        Ok(names)
    }

    fn get(&self, name: &str) -> Result<Vec<u8>> {
        let path = self.root.join(name);
        if placeholder(&path).is_some_and(|file| file.exists()) {
            download(&path)?;
        }
        // A link or a pipe could lead anywhere, or never end.
        let about = fs::symlink_metadata(&path)?;
        ensure!(about.is_file() && about.len() <= LARGEST, "{} is not one of our files", path.display());
        let mut bytes = Vec::new();
        File::open(&path)?.take(LARGEST).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    fn change(&self, put: &[(String, Vec<u8>)], delete: &[String]) -> Result<()> {
        for (name, bytes) in put {
            let path = self.root.join(name);
            fs::create_dir_all(path.parent().unwrap_or(&self.root))?;
            // On a shared disk, the person's other computer may be another user. Everything here is sealed.
            replace(&path, bytes, true)?;
        }
        for name in delete {
            let path = self.root.join(name);
            match fs::remove_file(&path) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
            // Leaves no empty folders of ours. This fails while something else is in there, which is right.
            let ours = self.root.parent().filter(|folder| folder.ends_with("Nightbook"));
            for folder in [path.parent(), Some(&self.root), ours].into_iter().flatten() {
                let _ = fs::remove_dir(folder);
            }
        }
        Ok(())
    }
}

/// Replaces a file in one step, once all of it is on the disk. Others may read it only if it is `shared`.
#[cfg_attr(not(unix), allow(unused_variables))]
pub fn replace(path: &Path, bytes: &[u8], shared: bool) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().context("a file is in a folder")?)?;
    #[cfg(unix)]
    if shared {
        file.as_file().set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o644))?;
    }
    file.write_all(bytes)?;
    // The tests do not cut the power, and would mostly wait for this.
    if !cfg!(test) {
        file.as_file().sync_all()?;
    }
    file.persist(path)?;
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

    #[test]
    fn keeps_blobs_and_hides_what_is_not_ours() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::new(home.path().join("Nightbook/v"));
        assert!(folder.list().unwrap().is_empty());
        let name = format!("{}/head", Id::random());
        folder.change(&[(name.clone(), b"one".to_vec())], &[]).unwrap();
        folder.change(&[(name.clone(), b"two".to_vec()), ("roster/1".into(), b"r".to_vec())], &[]).unwrap();
        fs::write(home.path().join("Nightbook/v/roster/notes.txt"), "mine").unwrap();
        fs::write(home.path().join("Nightbook/v/roster/2"), "").unwrap();
        fs::write(home.path().join("Nightbook/v/roster/.3.icloud"), "x").unwrap();
        let mut names = folder.list().unwrap();
        let mut expected = [name.clone(), "roster/1".into(), "roster/3".into()];
        names.sort();
        expected.sort();
        assert_eq!(names, expected);
        assert_eq!(folder.get(&name).unwrap(), b"two");
        assert!(folder.get("roster/3").unwrap_err().to_string().contains("not on this computer yet"));
        folder.change(&[], &[name.clone(), name]).unwrap();
        assert_eq!(folder.list().unwrap().len(), 2);
        assert!(!home.path().join("Nightbook/v").join("head").exists());
    }

    #[test]
    fn deleting_everything_leaves_only_the_persons_folder() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::new(home.path().join("Nightbook/v"));
        folder.change(&[("roster/1".into(), b"r".to_vec())], &[]).unwrap();
        folder.change(&[], &["roster/1".into()]).unwrap();
        assert!(home.path().exists() && !home.path().join("Nightbook").exists());
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_a_link() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join("roster")).unwrap();
        std::os::unix::fs::symlink("/dev/zero", home.path().join("roster/1")).unwrap();
        assert!(Folder::new(home.path().into()).get("roster/1").is_err());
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
