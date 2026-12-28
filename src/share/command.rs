//! Runs the programs we lean on (git, gh, tailscale): never a prompt, never a window, never for ever.

use anyhow::{Context, Result, bail};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub struct Done {
    pub ok: bool,
    pub out: Vec<u8>,
    pub err: String,
}

/// Finds a program. What starts at login has a short PATH, so the usual places are searched too.
pub fn find(program: &str) -> Option<PathBuf> {
    let usual: &[&str] = if cfg!(windows) {
        &[r"C:\Program Files\Git\cmd", r"C:\Program Files\GitHub CLI", r"C:\Program Files\Tailscale"]
    } else {
        &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/home/linuxbrew/.linuxbrew/bin"]
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(usual.iter().map(PathBuf::from))
        .map(|folder| folder.join(format!("{program}{}", std::env::consts::EXE_SUFFIX)))
        .find(|file| file.is_file())
}

/// Runs a command to its end, or stops it after `limit`. Output beyond [`super::LARGEST`] is an error.
pub fn run(command: &mut Command, input: &[u8], limit: Duration) -> Result<Done> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let name = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("{name} did not start"))?;
    let (mut stdin, input) = (child.stdin.take().context("no input")?, input.to_vec());
    // A program may stop reading early. What it says then is what counts.
    thread::spawn(move || drop(stdin.write_all(&input)));
    let out = drain(child.stdout.take().context("no output")?);
    let err = drain(child.stderr.take().context("no output")?);

    let end = Instant::now() + limit;
    let mut read = |pipe: mpsc::Receiver<Vec<u8>>| match pipe.recv_timeout(end - Instant::now().min(end)) {
        Ok(bytes) => Ok(bytes),
        Err(_) => {
            let _ = child.kill();
            bail!("{name} took more than {} seconds", limit.as_secs())
        }
    };
    let (out, err) = (read(out)?, read(err)?);
    let ok = child.wait()?.success();
    if out.len() as u64 > super::LARGEST {
        bail!("{name} said more than we read");
    }
    Ok(Done { ok, out, err: String::from_utf8_lossy(&err).into_owned() })
}

fn drain(mut pipe: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = (&mut pipe).take(super::LARGEST + 1).read_to_end(&mut bytes);
        let _ = send.send(bytes);
        // Emptied to the end, so that the program is not stuck writing.
        let _ = std::io::copy(&mut pipe, &mut std::io::sink());
    });
    receive
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_command_that_hangs_is_stopped() {
        let started = Instant::now();
        assert!(run(Command::new("sleep").arg("20"), &[], Duration::from_millis(100)).is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn input_and_output_pass_whole() {
        let bytes = vec![7; 1 << 20];
        let done = run(&mut Command::new("cat"), &bytes, Duration::from_secs(20)).unwrap();
        assert!(done.ok && done.out == bytes);
    }
}
