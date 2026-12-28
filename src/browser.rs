//! Opens the window in the person's browser. The address holds a ticket, and on a shared computer everybody can see with
//! which words a program was started. So the ticket goes another way, or it is worth nothing to anybody else.

use anyhow::{Context, Result};
use std::net::SocketAddr;

/// Tests and scripts set `NIGHTBOOK_NO_BROWSER`, so that nothing appears on the screen of whoever sits there.
pub fn open(url: &str) -> Result<()> {
    anyhow::ensure!(std::env::var_os("NIGHTBOOK_NO_BROWSER").is_none(), "NIGHTBOOK_NO_BROWSER is set");
    #[cfg(unix)]
    anyhow::ensure!(std::env::home_dir().is_some_and(|home| is_own(&home)), "HOME is not this person's folder");
    #[cfg(target_os = "macos")]
    {
        use std::{io::Write, process::Stdio};
        // What is written to a program cannot be seen from outside.
        let mut script = std::process::Command::new("/usr/bin/osascript").stdin(Stdio::piped()).spawn()?;
        script.stdin.take().context("no input")?.write_all(format!("open location \"{url}\"\n").as_bytes())?;
        anyhow::ensure!(script.wait()?.success(), "The browser did not open");
        Ok(())
    }
    // On Windows other people cannot see it, and on Linux `is_the_person` looks who brings the ticket.
    #[cfg(not(target_os = "macos"))]
    open::that(url).context("The browser did not open")
}

/// Whether this is the folder that the system knows as the person's home. A browser that is started from here gets our
/// `HOME`. With another one Chrome still opens the person's profile, does not find the key to it in their keychain, and
/// deletes every login it holds.
#[cfg(unix)]
fn is_own(home: &std::path::Path) -> bool {
    use std::{ffi::CStr, os::unix::ffi::OsStrExt, path::Path};
    let mut person: libc::passwd = unsafe { std::mem::zeroed() };
    let (mut text, mut found) = ([0; 4096], std::ptr::null_mut());
    unsafe { libc::getpwuid_r(libc::getuid(), &mut person, text.as_mut_ptr(), text.len(), &mut found) };
    if found.is_null() || person.pw_dir.is_null() {
        return false;
    }
    // It points into `text`.
    let own = Path::new(std::ffi::OsStr::from_bytes(unsafe { CStr::from_ptr(person.pw_dir) }.to_bytes()));
    home == own || matches!((home.canonicalize(), own.canonicalize()), (Ok(home), Ok(own)) if home == own)
}

/// Whether the program at the other end of a connection runs as the same person as we do. Only Linux tells; there it is
/// needed too.
#[cfg(target_os = "linux")]
pub fn is_the_person(them: SocketAddr, port: u16) -> bool {
    use std::os::unix::fs::MetadataExt;
    let table = std::fs::read_to_string("/proc/net/tcp").unwrap_or_default();
    let me = std::fs::metadata("/proc/self").map(|data| data.uid().to_string()).unwrap_or_default();
    let owner = owner(&table, them.port(), port);
    // Under WSL the connection of a Windows browser comes from the system. The system can read everything anyway.
    owner.is_some_and(|owner| owner == me || owner == "0")
}

#[cfg(not(target_os = "linux"))]
pub fn is_the_person(_: SocketAddr, _: u16) -> bool {
    true
}

/// Who owns the end of a connection inside this computer, from the system's list of them: number, local address, remote
/// address, state, queues, timer, retries, owner.
#[cfg(any(target_os = "linux", test))]
fn owner(table: &str, from: u16, to: u16) -> Option<&str> {
    let (from, to) = (format!("0100007F:{from:04X}"), format!("0100007F:{to:04X}"));
    table.lines().find_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        (words.get(1) == Some(&from.as_str()) && words.get(2) == Some(&to.as_str())).then(|| words.get(7).copied())?
    })
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn a_browser_is_opened_only_from_the_persons_own_home() {
        // Without the variable the system is asked. It is read only here, because other tests read it at the same time.
        let ask = std::process::Command::new("sh").arg("-c").arg("eval echo ~$(id -un)").output().unwrap();
        let own = String::from_utf8(ask.stdout).unwrap();
        assert!(super::is_own(own.trim().as_ref()), "{own}");
        let other = tempfile::tempdir().unwrap();
        assert!(!super::is_own(other.path()));
        assert!(!super::is_own("".as_ref()));
        let link = other.path().join("link");
        std::os::unix::fs::symlink(own.trim(), &link).unwrap();
        assert!(super::is_own(&link));
    }

    #[test]
    fn the_owner_of_a_connection_is_the_one_who_opened_it() {
        let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1D08 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 22111 1 0 100 0 0 10 0
   1: 0100007F:1D08 0100007F:C350 01 00000000:00000000 00:00000000 00000000  1000        0 22112 1 0 20 4 30 10 -1
   2: 0100007F:C350 0100007F:1D08 01 00000000:00000000 00:00000000 00000000  1001        0 22113 1 0 20 4 30 10 -1";
        assert_eq!(super::owner(table, 50000, 7432), Some("1001"));
        assert_eq!(super::owner(table, 7432, 50000), Some("1000"));
        assert_eq!(super::owner(table, 50001, 7432), None);
    }
}
