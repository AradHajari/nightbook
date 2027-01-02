//! Starts Vixi Memory when the person signs in to their computer, while sharing is on. Without it, what their other
//! computers wrote would only arrive once an agent starts.

use anyhow::Result;
use std::path::Path;

/// What starts at login, as far as this process knows.
#[derive(Default)]
pub struct AtLogin {
    is_on: Option<bool>,
}

impl AtLogin {
    /// Brings it in line with whether sharing is on. The first time it always looks, because the last process may have
    /// ended before it could, and an update can put the program in another place. What fails is tried again next time.
    pub fn settle(&mut self, on: bool, set: impl FnOnce(bool) -> Result<()>) {
        if self.is_on == Some(on) {
            return;
        }
        match set(on) {
            Ok(()) => self.is_on = Some(on),
            Err(error) => eprintln!("Starting at login: {error:#}"),
        }
    }
}

/// Adds this program to what starts at login, or takes it out.
pub fn set(on: bool) -> Result<()> {
    // A memory in another folder is somebody's test. It must not start by itself.
    if crate::home::chosen().is_some() {
        return Ok(());
    }
    let program = crate::home::program()?;
    if cfg!(windows) { windows(on, &program) } else { file(on, &program, &crate::home::user_home()?) }
}

fn file(on: bool, program: &Path, home: &Path) -> Result<()> {
    let program = program.to_string_lossy();
    // The one of version 0.2, in the same folder.
    let former =
        |path: &Path| path.with_file_name(format!("nightbook.{}", path.extension().unwrap_or_default().display()));
    let (path, text) = if cfg!(target_os = "macos") {
        let program = program.replace('&', "&amp;").replace('<', "&lt;");
        let text = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>vixi-memory</string>
  <key>ProgramArguments</key><array><string>{program}</string><string>daemon</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Background</string>
</dict>
</plist>
"#
        );
        (home.join("Library/LaunchAgents/vixi-memory.plist"), text)
    } else if Path::new("/run/systemd/system").exists() {
        // In the folder of what is wanted at login, so that nothing has to be switched on.
        (home.join(".config/systemd/user/default.target.wants/vixi-memory.service"), service(&program))
    } else {
        let text =
            format!("[Desktop Entry]\nType=Application\nName=Vixi Memory\nExec=\"{program}\" daemon\nNoDisplay=true\n");
        (home.join(".config/autostart/vixi-memory.desktop"), text)
    };
    if on && std::fs::read_to_string(&path).map_or(true, |there| there != text) {
        std::fs::create_dir_all(path.parent().unwrap_or(home))?;
        std::fs::write(&path, text)?;
    }
    for gone in [Some(former(&path)), (!on).then_some(path)].into_iter().flatten().filter(|path| path.exists()) {
        std::fs::remove_file(gone)?;
    }
    Ok(())
}

/// Without `KillMode`, systemd would end a browser with us that we opened for the map, and everything in it.
fn service(program: &str) -> String {
    format!("[Unit]\nDescription=Vixi Memory\n\n[Service]\nExecStart=\"{program}\" daemon\nKillMode=process\n")
}

fn windows(on: bool, program: &Path) -> Result<()> {
    let change = |what: &str, name: &str, more: &[&str]| {
        const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let mut command = std::process::Command::new("reg");
        command.args([what, KEY, "/f", "/v", name]).args(more);
        crate::share::command::run(&mut command, &[], std::time::Duration::from_secs(20))
    };
    if on {
        // Started by itself, a program without a window of its own would get one.
        let line = format!("conhost.exe --headless \"{}\" daemon", program.display());
        let done = change("add", "Vixi Memory", &["/d", &line])?;
        anyhow::ensure!(done.ok, "Windows did not start Vixi Memory at login: {}", done.err);
    } else {
        change("delete", "Vixi Memory", &[])?;
    }
    // The one of version 0.2.
    change("delete", "Nightbook", &[]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::bail;

    #[test]
    fn it_looks_at_the_start_and_remembers_only_what_worked() {
        let mut at_login = AtLogin::default();
        let mut asked = vec![];
        // What the last process left behind is taken out, although sharing was never on in this one.
        for (on, works) in [(false, false), (false, true), (false, true), (true, false), (true, true), (true, true)] {
            at_login.settle(on, |on| {
                asked.push(on);
                if works { Ok(()) } else { bail!("no") }
            });
        }
        assert_eq!(asked, [false, false, true, true]);
    }

    #[test]
    fn a_browser_that_was_opened_outlives_the_service() {
        assert!(service("/bin/vixi-memory").contains("\"/bin/vixi-memory\" daemon\nKillMode=process\n"));
    }

    #[test]
    #[cfg(not(windows))]
    fn the_file_follows_the_program_and_goes_when_sharing_ends() {
        fn files(folder: &Path) -> Vec<std::path::PathBuf> {
            let paths = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
            paths.flat_map(|path| if path.is_dir() { files(&path) } else { vec![path] }).collect()
        }
        let home = tempfile::tempdir().unwrap();
        file(true, Path::new("/old/vixi-memory"), home.path()).unwrap();
        // As version 0.2 left it.
        let [path] = &files(home.path())[..] else { panic!("one file") };
        let former =
            path.with_file_name(path.file_name().unwrap().to_str().unwrap().replace("vixi-memory", "nightbook"));
        std::fs::rename(path, &former).unwrap();
        for program in ["/old/vixi-memory", "/new/vixi-memory", "/new/vixi-memory"] {
            file(true, Path::new(program), home.path()).unwrap();
            let [path] = &files(home.path())[..] else { panic!("one file") };
            assert!(std::fs::read_to_string(path).unwrap().contains(program));
        }
        file(false, Path::new("/new/vixi-memory"), home.path()).unwrap();
        file(false, Path::new("/new/vixi-memory"), home.path()).unwrap();
        assert!(files(home.path()).is_empty());
        std::fs::write(&former, "").unwrap();
        file(false, Path::new("/new/vixi-memory"), home.path()).unwrap();
        assert!(files(home.path()).is_empty(), "sharing ended before the update");
    }
}
