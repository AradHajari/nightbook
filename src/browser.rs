//! Opens the window in the person's browser. The address holds a ticket, and on a shared computer everybody can see with
//! which words a program was started. So the ticket goes another way, or it is worth nothing to anybody else.

use anyhow::{Context, Result};
use std::net::SocketAddr;

pub fn open(url: &str) -> Result<()> {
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
