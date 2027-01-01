//! The Windows installer, with a release that this test serves itself.
#![cfg(windows)]

use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::process::Command;

#[test]
fn an_update_that_fails_halfway_puts_the_old_program_back() {
    let place = tempfile::tempdir().unwrap();
    let (folder, zip) = (place.path().join("tools"), place.path().join("release.zip"));
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("vixi-memory.exe"), "the old one").unwrap();
    fs::write(folder.join("editor.old"), "of another program").unwrap();
    fs::write(folder.join("msvcp140.dll"), "the old runtime").unwrap();
    fs::write(place.path().join("vixi-memory.exe"), "the new one").unwrap();
    fs::write(place.path().join("msvcp140.dll"), "the new runtime").unwrap();
    let pack =
        format!("Compress-Archive '{0}/vixi-memory.exe', '{0}/msvcp140.dll' '{0}/release.zip'", place.path().display());
    assert!(Command::new("powershell").args(["-NoProfile", "-Command", &pack]).status().unwrap().success());

    let release = fs::read(zip).unwrap();
    let sum: String = Sha256::digest(&release).iter().map(|byte| format!("{byte:02x}")).collect();
    let sums =
        ["aarch64", "x86_64"].map(|machine| format!("{sum}  vixi-memory-{machine}-pc-windows-msvc.zip\n")).concat();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for connection in server.incoming() {
            let mut connection = connection.unwrap();
            let lines = BufReader::new(connection.try_clone().unwrap()).lines().map(Result::unwrap);
            let head: Vec<_> = lines.take_while(|line| !line.is_empty()).collect();
            let body = if head[0].contains("SHA256SUMS") { sums.as_bytes() } else { &release };
            write!(connection, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", body.len())
                .unwrap();
            connection.write_all(body).unwrap();
        }
    });

    // The old program can be moved away, but the new one cannot take its place.
    let script = format!(
        "function Rename-Item($Path, $Name) {{
            if ($Path -like '*vixi-memory.exe.new') {{ throw 'It is in use.' }}
            Microsoft.PowerShell.Management\\Rename-Item $Path $Name
        }}
        & '{}/install.ps1'",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut install = Command::new("powershell");
    // Where a newer PowerShell started the tests, this one would look for its commands in the wrong place.
    install.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]).env_remove("PSModulePath");
    let done = install.env("VIXI_MEMORY_RELEASES", address).env("VIXI_MEMORY_FOLDER", &folder).output().unwrap();
    let error = String::from_utf8_lossy(&done.stderr);
    assert!(error.contains("It is in use."), "{error}");
    assert_eq!(fs::read_to_string(folder.join("vixi-memory.exe")).unwrap(), "the old one");
    assert_eq!(fs::read_to_string(folder.join("msvcp140.dll")).unwrap(), "the new runtime");
    assert!(folder.join("editor.old").exists());
    // And the old runtime, which the old program may still use. The next update deletes it.
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 4);
}
