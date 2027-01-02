//! The folder where everything lives, readable only by the person: `~/.vixi/memory`, or `VIXI_MEMORY_HOME`. And the
//! folders where the agents keep their files.

use crate::share::Trouble;
use anyhow::{Context, Result, bail, ensure};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    ffi::OsString,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

/// What this program puts in its folder. The database is there from the first start on.
pub const DATABASE: &str = "memory.db";
/// What the person chose, also which chats not to read.
pub const SETTINGS: &str = "settings.json";
/// How the name of a file that is still being written begins. One stays behind if the program is killed then. Version
/// 0.2 had the other one.
const UNFINISHED: [&str; 2] = [".vixi-memory-", ".nightbook-"];
const FILES: [&str; 9] =
    [crate::card::PORT, "lock", "log.txt", "models", "process.json", SETTINGS, "share", "token.json", ".DS_Store"];

#[derive(Clone, Debug)]
pub struct Home(PathBuf);

impl Home {
    pub fn open() -> Result<Home> {
        match chosen() {
            Some(folder) => Home::at(folder),
            None => Home::at(crate::former::settle(&user_home()?)?),
        }
    }

    /// The path is made absolute here, once: the background process starts in another folder than its caller.
    pub fn at(folder: PathBuf) -> Result<Home> {
        let folder = std::path::absolute(folder).context("VIXI_MEMORY_HOME does not name a folder")?;
        leads_somewhere(&folder.join(DATABASE), "Connect the disk with your memory.")?;
        let is_new = !folder.join(DATABASE).exists();
        if is_new && folder.exists() {
            for entry in fs::read_dir(&folder)? {
                ensure!(
                    is_ours(&entry?.file_name().to_string_lossy()),
                    "{} holds something else. Choose an empty folder for VIXI_MEMORY_HOME.",
                    folder.display()
                );
            }
        }
        // Windows takes a moment for this, and what is made in a private folder is private.
        if is_new || cfg!(unix) {
            private_folder(&folder)?;
        }
        Ok(Home(folder))
    }

    pub fn folder(&self) -> &Path {
        &self.0
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// `None` when the file is missing or not what we wrote.
    pub fn read<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_slice(&fs::read(self.path(name)).ok()?).ok()
    }

    /// What the person chose. `None` only when the file is missing: one that is damaged may have said no to something.
    pub fn read_chosen<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let path = self.path(name);
        leads_somewhere(&path, "Bring that file back, or delete the link to start with the usual settings.")?;
        let bytes = match fs::read(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            bytes => bytes.with_context(|| format!("Cannot read {}", path.display()))?,
        };
        serde_json::from_slice(&bytes).map(Some).map_err(|error| {
            let text = format!("{} is damaged: {error}.", path.display());
            let help = "Correct the file, or delete it to start with the usual settings.".to_string();
            Trouble { text, help: Some(help), needs: None }.into()
        })
    }

    pub fn write(&self, name: &str, value: &impl Serialize) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(value)?;
        write_private(&self.path(name), &bytes)
    }
}

/// What a path leads to is not there, or cannot be there because a file has the name of a folder on the way.
pub fn is_missing(error: &std::io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// A link may lead to a disk that is not connected now. What it leads to is not missing then, and nobody wants an empty one
/// instead. A link to itself is none of the person's, see [`crate::former`].
pub fn leads_somewhere(link: &Path, help: &str) -> Result<()> {
    if let Ok(target) = fs::read_link(link)
        && target != link
        && matches!(fs::metadata(link), Err(error) if is_missing(&error))
    {
        let text = format!("{} leads to {}, which is not there.", link.display(), target.display());
        bail!(Trouble { text, help: Some(help.into()), needs: None });
    }
    Ok(())
}

/// Our own folder does not take what we write.
#[derive(Debug)]
pub struct NotWritten(PathBuf);

impl NotWritten {
    /// The folder in which something should have been made.
    fn beside(path: &Path) -> NotWritten {
        NotWritten(path.parent().unwrap_or(path).into())
    }
}

impl std::fmt::Display for NotWritten {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Vixi Memory cannot write in {}", self.0.display())
    }
}

/// The database counts too, with the files that SQLite keeps beside it: another process may be making them right now.
pub fn is_ours(name: &str) -> bool {
    FILES.contains(&name) || name.starts_with(DATABASE) || is_unfinished(name)
}

pub fn is_unfinished(name: &str) -> bool {
    UNFINISHED.iter().any(|start| name.starts_with(start))
}

/// This program, as the AI apps and the login should start it. A chat or settings from before 0.3 may have started it by
/// the link that carries its former name.
pub fn program() -> std::io::Result<PathBuf> {
    let program = std::env::current_exe()?;
    let named = program.with_file_name(format!("vixi-memory{}", std::env::consts::EXE_SUFFIX));
    Ok(if named.exists() { named } else { program })
}

/// What the person set in the environment, such as `VIXI_MEMORY_HOME` for `HOME`. The name from before 0.3 counts too:
/// scripts use it to stay away from the person's own memory.
pub fn setting(name: &str) -> Option<OsString> {
    ["VIXI_MEMORY", "NIGHTBOOK"].iter().find_map(|start| std::env::var_os(format!("{start}_{name}")))
}

/// The folder that the person chose for the memory, if it is not the usual one.
pub fn chosen() -> Option<PathBuf> {
    setting("HOME").filter(|folder| !folder.is_empty()).map(PathBuf::from)
}

pub fn user_home() -> Result<PathBuf> {
    std::env::home_dir().context("This computer does not say where your home folder is. Set VIXI_MEMORY_HOME")
}

pub fn user_folder(path: &str) -> PathBuf {
    std::env::home_dir().unwrap_or_default().join(path)
}

/// The folder an environment variable names. An empty one names nothing, and what a relative one means depends on where
/// the agent was started, which we do not know.
pub fn variable(name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os(name)?);
    let path = path.strip_prefix("~").map(|rest| user_folder("").join(rest)).unwrap_or(path);
    path.is_absolute().then_some(path)
}

/// Where an agent keeps its files: where its own variable says, or else the usual place. Detecting it, reading its
/// sessions and changing its settings all ask here.
pub fn agent_folder(agent: &str) -> PathBuf {
    let moved = |name: &str, usual: &str| variable(name).unwrap_or_else(|| user_folder(usual));
    match agent {
        "claude" => moved("CLAUDE_CONFIG_DIR", ".claude"),
        "codex" => moved("CODEX_HOME", ".codex"),
        "gemini" => moved("GEMINI_CLI_HOME", "").join(".gemini"),
        "antigravity" => moved("GEMINI_HOME", ".gemini"),
        "claude-desktop" => claude_desktop(),
        "pi" => moved("PI_CODING_AGENT_DIR", ".pi/agent"),
        "opencode" => {
            variable("OPENCODE_CONFIG_DIR").unwrap_or_else(|| moved("XDG_CONFIG_HOME", ".config").join("opencode"))
        }
        other => user_folder(&format!(".{other}")),
    }
}

/// As on https://modelcontextprotocol.io/docs/develop/connect-local-servers, and for the package from Microsoft's store the
/// folder that Windows gives it in place of the usual one.
fn claude_desktop() -> PathBuf {
    if cfg!(target_os = "macos") {
        return user_folder("Library/Application Support/Claude");
    }
    if !cfg!(windows) {
        return variable("XDG_CONFIG_HOME").unwrap_or_else(|| user_folder(".config")).join("Claude");
    }
    let local = variable("LOCALAPPDATA").unwrap_or_else(|| user_folder(r"AppData\Local"));
    let packaged = local.join(r"Packages\Claude_pzs8sxrjxfjjc\LocalCache\Roaming\Claude");
    let usual = || variable("APPDATA").unwrap_or_else(|| user_folder(r"AppData\Roaming")).join("Claude");
    if packaged.exists() { packaged } else { usual() }
}

/// Makes a folder that only the person can open. Files in it are private with it.
pub fn private_folder(path: &Path) -> Result<()> {
    fs::create_dir_all(path).with_context(|| NotWritten::beside(path))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(windows)]
    only_for_its_owner(path).with_context(|| format!("Windows did not make {} private", path.display()))?;
    Ok(())
}

/// Takes all rights to a folder and what is in it from everybody but its owner. In one step: a program such as `icacls`
/// takes two, and a file that another process makes between them would keep the rights from before.
#[cfg(windows)]
fn only_for_its_owner(path: &Path) -> windows::core::Result<()> {
    use windows::{
        Win32::{
            Foundation::{HLOCAL, LocalFree},
            Security::{
                Authorization::{
                    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1, SE_FILE_OBJECT,
                    SetNamedSecurityInfoW,
                },
                DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, PROTECTED_DACL_SECURITY_INFORMATION,
                PSECURITY_DESCRIPTOR,
            },
        },
        core::{HSTRING, w},
    };
    let (mut rights, mut list) = (PSECURITY_DESCRIPTOR::default(), std::ptr::null_mut());
    let (mut is_there, mut is_usual) = Default::default();
    // Nothing from the folder above (P), and for the owner (OW) everything (FA), also in files (OI) and folders (CI) in it.
    let text = w!("D:P(A;OICI;FA;;;OW)");
    let what = DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(text, SDDL_REVISION_1, &mut rights, None)?;
        let done = GetSecurityDescriptorDacl(rights, &mut is_there, &mut list, &mut is_usual).and_then(|()| {
            SetNamedSecurityInfoW(&HSTRING::from(path), SE_FILE_OBJECT, what, None, None, Some(list), None).ok()
        });
        LocalFree(Some(HLOCAL(rights.0)));
        done
    }
}

/// Makes sure a file is there that only the person can read, for programs that would create it open to everybody.
pub fn create_private(path: &Path) -> Result<()> {
    let mut options = fs::File::options();
    options.append(true).create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).with_context(|| format!("Cannot open {}", path.display()))?;
    Ok(())
}

/// Replaces a file in one step, so a crash leaves the old one or the new one. On Windows the home folder's own
/// permissions keep other people out.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let done = new_beside(path, bytes).and_then(|file| Ok(file.persist(path).map(drop)?));
    done.with_context(|| NotWritten::beside(path))?;
    // Its place in the folder has to be on the disk too, before something else relies on it. Not every disk can do this.
    #[cfg(all(unix, not(test)))]
    let _ = fs::File::open(path.parent().context("no folder")?).and_then(|folder| folder.sync_all());
    Ok(())
}

/// A new file with a name of its own in the same folder, readable only by the person, to be moved to `path`. It is
/// deleted if that does not happen.
pub fn new_beside(path: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
    let folder = path.parent().context("no folder")?;
    let mut file = tempfile::Builder::new()
        .prefix(UNFINISHED[0])
        .tempfile_in(folder)
        .with_context(|| format!("Cannot write in {}", folder.display()))?;
    file.write_all(bytes)?;
    // The tests do not cut the power, and would mostly wait for this.
    if !cfg!(test) {
        file.as_file().sync_all()?;
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_holds_something_else_is_refused_and_left_as_it_is() {
        let place = tempfile::tempdir().unwrap();
        fs::write(place.path().join("thesis.txt"), "mine").unwrap();
        #[cfg(unix)]
        fs::set_permissions(place.path(), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let before = fs::metadata(place.path()).unwrap().permissions();
        assert!(Home::at(place.path().into()).unwrap_err().to_string().contains("holds something else"));
        assert_eq!(fs::metadata(place.path()).unwrap().permissions(), before);

        fs::write(place.path().join(DATABASE), "").unwrap();
        Home::at(place.path().into()).unwrap();
    }

    #[test]
    fn a_file_that_was_being_written_when_the_program_was_killed_does_not_stop_the_next_start() {
        let place = tempfile::tempdir().unwrap();
        new_beside(&place.path().join("settings.json"), b"{").unwrap().keep().unwrap();
        Home::at(place.path().into()).unwrap();
    }

    /// One looks for the database, the other makes it, and the first one lists the folder.
    #[test]
    fn a_database_that_another_process_is_making_is_not_something_else() {
        for name in ["memory.db", "memory.db-journal", "memory.db-wal", "memory.db-shm"] {
            assert!(is_ours(name), "{name}");
        }
        assert!(!is_ours("thesis.txt"));
    }

    #[test]
    fn the_folder_is_private_and_absolute() {
        let place = tempfile::tempdir_in(".").unwrap();
        let relative = Path::new(place.path().file_name().unwrap()).join("state");
        let home = Home::at(relative.clone()).unwrap();
        assert_eq!(home.folder(), std::env::current_dir().unwrap().join(relative));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(home.folder()).unwrap().permissions().mode() & 0o777, 0o700);
        }
        #[cfg(windows)]
        {
            let output = std::process::Command::new("icacls").arg(home.folder()).output().unwrap();
            let rights = String::from_utf8_lossy(&output.stdout).into_owned();
            assert_eq!(rights.matches(":(").count(), 1, "only the owner: {rights}");
        }
    }

    /// What it says may be a no to something, such as reading the chats of an app.
    #[cfg(unix)]
    #[test]
    fn settings_behind_a_link_are_not_missing_because_they_cannot_be_found() {
        use std::os::unix::fs::symlink;
        let place = tempfile::tempdir().unwrap();
        let home = Home::at(place.path().join("memory")).unwrap();
        symlink("../choices.json", home.path("settings.json")).unwrap();
        let read = || home.read_chosen::<serde_json::Value>("settings.json");
        assert!(read().unwrap_err().to_string().contains("leads to ../choices.json, which is not there."));
        fs::write(place.path().join("choices.json"), "{}").unwrap();
        assert!(read().unwrap().is_some());
        symlink("/not/connected/memory.db", home.path(DATABASE)).unwrap();
        assert!(Home::at(home.folder().into()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_beside_a_file_is_not_followed() {
        let place = tempfile::tempdir().unwrap();
        let (file, other) = (place.path().join("a.json"), place.path().join("other"));
        fs::write(&other, "mine").unwrap();
        // The name that was used before.
        let part = file.with_extension(format!("{}.new", std::process::id()));
        std::os::unix::fs::symlink(&other, part).unwrap();
        write_private(&file, b"new").unwrap();
        assert_eq!((fs::read(&file).unwrap(), fs::read(&other).unwrap()), (b"new".to_vec(), b"mine".to_vec()));
    }
}
