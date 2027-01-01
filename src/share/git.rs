//! Blobs in a git repository. Each one is a branch of its own, `nightbook/<vault>/<name>`: one commit without a parent
//! that holds one file. So a list costs one question, a new blob uploads only itself, and one that is deleted is gone.

use super::command::{find, run};
use super::{Entry, Route, limits, trouble};
use crate::record::{Id, now};
use anyhow::{Result, bail, ensure};
use std::cell::{Cell, OnceCell};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const NETWORK: Duration = Duration::from_secs(600);
const LOCAL: Duration = Duration::from_secs(120);
/// The one file in each commit.
const FILE: &str = "blob";
/// Said when somebody has just deleted a branch that we wanted.
const GONE: &str = "Another computer changed something there at the same moment.";
const GITHUB: &str = "https://github.com/";
const ABOUT: &str = "# Vixi Memory\n\nThe other branches hold a memory that AI apps share, encrypted. Vixi Memory \
                     writes and deletes them by itself.\nOnly the computers that share it can read it.\n";

/// Only over these ways. Each object is a file of its own, so that a deleted one goes at once and nothing is packed again.
#[rustfmt::skip]
const OPTIONS: [&str; 13] = [
    "protocol.allow=never", "protocol.https.allow=always", "protocol.ssh.allow=always", "protocol.http.allow=always",
    "http.followRedirects=false", "http.lowSpeedLimit=1000", "http.lowSpeedTime=30", "core.quotePath=true", "gc.auto=0",
    "maintenance.auto=false", "fetch.unpackLimit=1000000", "core.looseCompression=0", "core.bigFileThreshold=1",
];

pub struct Git {
    git: PathBuf,
    url: String,
    vault: Id,
    /// Our own hidden repository, only a stop on the way.
    repository: PathBuf,
    /// Options that let git sign in to GitHub as `gh` does.
    sign_in: Vec<String>,
    ssh: OnceCell<String>,
    /// Something of ours is there, so this is no empty repository.
    is_used: Cell<bool>,
    /// Something is in our own repository.
    is_full: Cell<bool>,
}

impl Git {
    pub fn open(url: &str, vault: &Id, folder: &Path) -> Result<Git> {
        let repository = Git::repository(url, folder);
        let (git, sign_in, is_used, is_full) = (git()?, sign_in(url), Cell::new(false), Cell::new(false));
        let (url, vault, ssh) = (url.into(), vault.clone(), OnceCell::new());
        let git = Git { git, url, vault, repository, sign_in, ssh, is_used, is_full };
        if !git.repository.join("HEAD").exists() {
            std::fs::create_dir_all(&git.repository)?;
            git.run(&["init", "--quiet", "--bare", "--template="], &[], LOCAL)?;
        }
        Ok(git)
    }

    /// The vaults that a repository holds.
    pub fn vaults(url: &str, folder: &Path) -> Result<Vec<Id>> {
        let git = Git::open(url, &Id::default(), folder)?;
        let refs = git.text(&["ls-remote", "--", url, "refs/heads/nightbook/*"], NETWORK)?;
        let ids = refs.lines().filter_map(|line| line.split('/').nth(3)).filter_map(Id::parse);
        Ok(ids.collect::<BTreeSet<_>>().into_iter().collect())
    }

    /// Deletes our hidden repository for this address.
    pub fn forget(url: &str, folder: &Path) -> Result<()> {
        let repository = Git::repository(url, folder);
        if repository.exists() { Ok(std::fs::remove_dir_all(repository)?) } else { Ok(()) }
    }

    fn repository(url: &str, folder: &Path) -> PathBuf {
        folder.join("git").join(Id::of(&[url]).as_str())
    }

    fn run(&self, arguments: &[&str], input: &[u8], limit: Duration) -> Result<Vec<u8>> {
        let mut command = Command::new(&self.git);
        // Variables of a hook or a shell that we happen to be started from would point git elsewhere.
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GIT_") && name != "GIT_SSH_COMMAND" {
                command.env_remove(name);
            }
        }
        command
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ASKPASS", "")
            .env("GCM_INTERACTIVE", "never")
            .env("GIT_SSH_COMMAND", self.ssh.get_or_init(|| ssh(&self.git)))
            .env("LC_ALL", "C")
            // Nobody has to know in which part of the world this is.
            .env("GIT_AUTHOR_DATE", format!("{} +0000", now() / 1000))
            .env("GIT_COMMITTER_DATE", format!("{} +0000", now() / 1000))
            .args(OPTIONS.iter().flat_map(|option| ["-c", option]))
            // There is no such folder, and so there are no hooks.
            .arg("-c")
            .arg(format!("core.hooksPath={}", self.repository.join("no-hooks").display()))
            .args(["-c", "protocol.file.allow=always"].iter().filter(|_| cfg!(test)))
            .args(self.sign_in.iter().flat_map(|option| ["-c", option]))
            .arg("--git-dir")
            .arg(&self.repository)
            .args(arguments);
        let done = run(&mut command, input, limit)?;
        if !done.ok {
            return Err(explain(&done.err, &self.url));
        }
        Ok(done.out)
    }

    fn text(&self, arguments: &[&str], limit: Duration) -> Result<String> {
        Ok(String::from_utf8(self.run(arguments, &[], limit)?)?.trim_end().to_owned())
    }

    /// Where a blob is on the server, and where our repository keeps it until it was read.
    fn places(&self, name: &str) -> [String; 2] {
        ["heads", "read"].map(|kind| format!("refs/{kind}/nightbook/{}/{name}", self.vault))
    }

    fn fetch(&self, names: &[String]) -> Result<()> {
        self.is_full.set(true);
        let places = names.iter().map(|name| self.places(name).join(":")).collect::<Vec<_>>();
        let places = places.iter().map(String::as_str);
        let fetch = ["fetch", "--quiet", "--no-tags", "--depth=1", "--no-write-fetch-head", "--", &self.url];
        self.run(&fetch.into_iter().chain(places).collect::<Vec<_>>(), &[], NETWORK).map(drop)
    }

    fn push(&self, places: &[String]) -> Result<()> {
        // A command cannot be as long as one likes.
        for places in places.chunks(limits::AT_ONCE) {
            let push = ["push", "--quiet", "--force", "--", &self.url];
            self.run(&push.into_iter().chain(places.iter().map(String::as_str)).collect::<Vec<_>>(), &[], NETWORK)?;
        }
        Ok(())
    }

    /// A git server makes the first branch of an empty repository its main one, and then refuses to delete it. So the
    /// first one is none of ours, and tells people who look there what this is.
    fn greet(&self) -> Result<()> {
        if self.text(&["ls-remote", "--", &self.url], NETWORK)?.is_empty() {
            self.push(&[format!("{}:refs/heads/main", self.commit("README.md", ABOUT.as_bytes())?)])?;
        }
        Ok(())
    }

    /// A commit without a parent that holds one file.
    fn commit(&self, file: &str, bytes: &[u8]) -> Result<String> {
        self.is_full.set(true);
        let object = String::from_utf8(self.run(&["hash-object", "-w", "--stdin"], bytes, LOCAL)?)?;
        let tree = format!("100644 blob {}\t{file}\n", object.trim());
        let tree = String::from_utf8(self.run(&["mktree"], tree.as_bytes(), LOCAL)?)?;
        let who = ["-c", "user.name=Vixi Memory", "-c", "user.email=vixi-memory@localhost"];
        self.text(&[&who[..], &["commit-tree", "-m", "Vixi Memory", tree.trim()]].concat(), LOCAL)
    }

    /// Empties our repository, which is only a stop on the way. Some of it may be text that was erased since.
    fn clean(&self) -> Result<()> {
        self.is_full.set(false);
        let old = self.text(&["for-each-ref", "--format=delete %(refname)", "refs/read"], LOCAL)?;
        if !old.is_empty() {
            self.run(&["update-ref", "--stdin"], (old + "\n").as_bytes(), LOCAL)?;
        }
        self.run(&["prune", "--expire=now"], &[], LOCAL).map(drop)
    }
}

/// The person's own way to run ssh, but never asking anything.
fn ssh(git: &Path) -> String {
    let set = std::env::var("GIT_SSH_COMMAND").ok().or_else(|| {
        let done = run(Command::new(git).args(["config", "core.sshCommand"]), &[], LOCAL).ok()?;
        String::from_utf8(done.out).ok().map(|text| text.trim().to_owned())
    });
    let ssh = set.filter(|command| !command.is_empty()).unwrap_or_else(|| "ssh".into());
    format!("{ssh} -oBatchMode=yes -oConnectTimeout=20 -oServerAliveInterval=15")
}

impl Drop for Git {
    fn drop(&mut self) {
        if self.is_full.get() {
            // If that fails now, the next round does it.
            let _ = self.clean();
        }
    }
}

impl Route for Git {
    fn list(&self) -> Result<Vec<Entry>> {
        let [branches, _] = self.places("");
        let there = self.text(&["ls-remote", "--", &self.url, &format!("{branches}*")], NETWORK)?;
        let there = there.lines().filter_map(|line| line.split_once('\t'));
        let entry = |(commit, name): (&str, &str)| {
            Some(Entry { name: name.strip_prefix(&branches)?.into(), tag: commit.into(), size: None })
        };
        let there: Vec<_> = there.filter_map(entry).collect();
        ensure!(there.len() <= limits::LISTED, "{} has too many branches", self.url);
        self.is_used.set(!there.is_empty());
        Ok(there)
    }

    fn prepare(&self, names: &[String]) -> Result<()> {
        self.clean()?;
        // If one of them was deleted just now, git brings none. Then they come one by one.
        self.fetch(names).or_else(|e| if is_missing(&e) { Ok(()) } else { Err(e) })
    }

    fn get(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let [_, place] = self.places(name);
        if self.text(&["for-each-ref", &place], LOCAL)?.is_empty() {
            match self.fetch(&[name.to_owned()]) {
                Err(e) if is_missing(&e) => return Ok(None),
                done => done?,
            }
        }
        self.run(&["cat-file", "blob", &format!("{place}:{FILE}")], &[], LOCAL).map(Some)
    }

    fn change(&self, put: &[(String, Vec<u8>)], delete: &[String]) -> Result<()> {
        let branch = |name: &String| self.places(name)[0].clone();
        if !put.is_empty() && !self.is_used.get() {
            self.greet()?;
        }
        let new = put.iter().map(|(name, bytes)| Ok(format!("{}:{}", self.commit(FILE, bytes)?, branch(name))));
        self.push(&new.collect::<Result<Vec<_>>>()?)?;
        if !delete.is_empty() {
            // Git refuses to delete what is not there.
            let there: BTreeSet<String> = self.list()?.into_iter().map(|entry| entry.name).collect();
            let old = delete.iter().filter(|name| there.contains(*name));
            self.push(&old.map(|name| format!(":{}", branch(name))).collect::<Vec<_>>())?;
        }
        self.clean()
    }
}

/// Whether git says that a branch is not there.
fn is_missing(error: &anyhow::Error) -> bool {
    error.to_string() == GONE
}

/// Accepts only a server, by https or ssh, and nothing that carries a password. Other computers and the pairing code get
/// to see the address, and one that they send must not lead to a program or a folder here.
pub fn check_url(url: &str) -> Result<()> {
    let bad = |text: &str, help: &str| Err(trouble(text, help));
    let example = "Use one like https://example.com/me/memory.git or git@example.com:me/memory.git.";
    let no_url = || bad("This is not the address of a git repository.", example);
    let secret = || bad("The address holds a name or password.", "Leave it out, and let git remember how to sign in.");
    // The tests have no server.
    if cfg!(test) && url.ends_with("-for-tests.git") {
        return Ok(());
    }
    if url.starts_with('-') || url.contains(|c: char| c.is_whitespace() || c.is_control() || "?#\\".contains(c)) {
        return no_url();
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        // `user@server:path`, as ssh has it. With one letter before the colon, it is a disk.
        return match url.split_once(':') {
            Some((_, path)) if path.contains('@') => secret(),
            // The name of a server that begins with a dash would be an option for ssh.
            Some((server, path))
                if server.len() > 1
                    && !server.contains('/')
                    && !server.split('@').any(|part| part.starts_with('-'))
                    && !path.is_empty()
                    && !path.starts_with(':') =>
            {
                Ok(())
            }
            _ if Path::new(url).is_absolute() => {
                bad("A repository on this computer is not shared with others.", "Choose A folder instead.")
            }
            _ => no_url(),
        };
    };
    let server = rest.split('/').next().unwrap_or_default();
    let (user, host) = server.rsplit_once('@').map_or((None, server), |(user, host)| (Some(user), host));
    let name = host
        .rsplit_once(':')
        .filter(|(_, port)| port.bytes().all(|c| c.is_ascii_digit()))
        .map_or(host, |(name, _)| name);
    if name.is_empty() || server.starts_with('-') || host.starts_with('-') {
        return no_url();
    }
    match (scheme, user) {
        ("https" | "http", Some(_)) => secret(),
        ("ssh", Some(user)) if user.contains(':') => secret(),
        ("https" | "ssh", _) => Ok(()),
        ("http", _) if ["localhost", "127.0.0.1", "[::1]"].contains(&name) => Ok(()),
        ("http", _) => bad("The way to this git server is not encrypted.", "Use an address that begins with https://."),
        _ => no_url(),
    }
}

/// The window looks for these words, to hide what needs git.
const NO_GIT: &str = "Git is not installed.";

/// The installed git, if it is one that works.
pub fn git() -> Result<PathBuf> {
    let missing = || trouble(NO_GIT, "Get it from git-scm.com.");
    let git = find("git").ok_or_else(missing)?;
    // Without Apple's tools, this one only opens a window that offers to install them.
    if git == Path::new("/usr/bin/git") && cfg!(target_os = "macos") {
        let tools = run(Command::new("xcode-select").arg("-p"), &[], LOCAL)?;
        if !tools.ok {
            return Err(trouble(NO_GIT, "Run `xcode-select --install` in a terminal."));
        }
    }
    Ok(git)
}

fn gh(program: &Path, arguments: &[&str]) -> Result<super::command::Done> {
    let mut command = Command::new(program);
    command.env("GH_PROMPT_DISABLED", "1").env("GH_NO_UPDATE_NOTIFIER", "1").args(arguments);
    run(&mut command, &[], Duration::from_secs(60))
}

/// Who `gh` is signed in as.
pub fn github_user(program: &Path) -> Option<String> {
    let done = gh(program, &["config", "get", "user", "-h", "github.com"]).ok()?;
    let user = String::from_utf8(done.out).ok()?.trim().to_owned();
    (done.ok && !user.is_empty()).then_some(user)
}

fn sign_in(url: &str) -> Vec<String> {
    let Some(program) = find("gh").filter(|gh| url.starts_with(GITHUB) && github_user(gh).is_some()) else {
        return Vec::new();
    };
    let program = program.to_string_lossy().replace('\\', "/");
    // The empty one drops helpers that may know another account.
    let helper = "credential.https://github.com.helper=";
    vec!["credential.helper=".into(), helper.into(), format!("{helper}!'{program}' auth git-credential")]
}

/// The person's private repository on GitHub: `nightbook-vault` if version 0.2 made one, or else `vixi-memory-vault`,
/// which is made if it is not there.
pub fn github(program: &Path) -> Result<String> {
    let sign_in = "Run `gh auth login` in a terminal, then try again.";
    let user = github_user(program).ok_or_else(|| trouble("GitHub's command `gh` is not signed in.", sign_in))?;
    let look = |name: &str| gh(program, &["repo", "view", name, "--json", "isPrivate", "--jq", ".isPrivate"]);
    let mut name = format!("{user}/nightbook-vault");
    let mut found = look(&name)?;
    if !found.ok {
        // Any other answer does not say that it is not there, and a second one would part the computers.
        if !found.err.contains("Could not resolve to a Repository") {
            return Err(trouble(format!("GitHub did not answer: {}", last_line(&found.err)), sign_in));
        }
        name = format!("{user}/vixi-memory-vault");
        found = look(&name)?;
    }
    if !found.ok {
        let about = "Encrypted memory of my AI, kept by Vixi Memory";
        let made = gh(program, &["repo", "create", &name, "--private", "--disable-wiki", "--description", about])?;
        if !made.ok {
            return Err(trouble(format!("GitHub did not make {name}: {}", last_line(&made.err)), sign_in));
        }
        found = look(&name)?;
    }
    if found.out.trim_ascii() != b"true" {
        bail!(trouble(format!("{name} on GitHub is public."), "Make it private in its settings, then try again."));
    }
    Ok(format!("{GITHUB}{name}.git"))
}

fn last_line(text: &str) -> &str {
    text.lines().rev().map(str::trim).find(|line| !line.is_empty()).unwrap_or("no reason given")
}

/// Turns what git says into one sentence and one line of help.
fn explain(said: &str, url: &str) -> anyhow::Error {
    let has = |parts: &str| parts.split('|').any(|part| said.contains(part));
    if has("cannot lock ref|failed to update ref|reference already exists|remote ref") {
        trouble(GONE, "Nothing: the next round goes through.")
    } else if has("Host key verification failed") {
        trouble("This computer has not met the git server before.", "Connect to it once with ssh and accept its key.")
    } else if has("not found|does not exist|does not appear to be a git repository") {
        trouble(format!("There is no repository at {url}, or this account may not see it."), "Check the address.")
    } else if has("Authentication failed|could not read Username|Permission denied|error: 403|error: 401") {
        let help = if url.starts_with(GITHUB) {
            "Run `gh auth login` in a terminal.".to_owned()
        } else {
            format!("Make `git ls-remote {url}` work in a terminal.")
        };
        trouble("The git server did not accept this computer.", help)
    } else if has("Could not resolve host|unable to access|Connection|timed out|Could not read from remote") {
        trouble("The git server cannot be reached.", "Check the connection. Sharing goes on by itself.")
    } else {
        let reason = said.lines().find_map(|line| line.trim().strip_prefix("! [remote rejected]"));
        let reason = reason.map_or(last_line(said), str::trim);
        trouble(format!("Git failed: {reason}"), format!("Try `git ls-remote {url}` in a terminal."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_knows_how_missing_git_is_called() {
        assert!(include_str!("../../web/src/settings/ways.tsx").contains(NO_GIT));
    }

    #[test]
    fn only_safe_addresses_pass() {
        for good in [
            "https://github.com/a/b.git",
            "https://git.example.com:8443/a",
            "git@host:a/b.git",
            "ssh://git@host/a",
            "ssh://git@host:2222/a",
            "http://127.0.0.1:3000/a",
        ] {
            check_url(good).unwrap_or_else(|e| panic!("{good}: {e}"));
        }
        for bad in [
            "ext::sh -c id",
            "ext::sh",
            "--upload-pack=id",
            "https://me:secret@host/a",
            "https://token@host/a",
            "ssh://me:secret@host/a",
            "me:secret@host:a",
            "https://host/a?token=x",
            "http://10.0.0.1/a",
            "http://git.example.com/a",
            "http://localhost.example.com/a",
            "ssh://-oProxyCommand=id/a",
            "ssh://x@-oProxyCommand=id/a",
            "x@-oProxyCommand=id:a",
            "file:///home/me/a.git",
            "file://server/share",
            r"\\server\share",
            "//server/share",
            "/home/me/a.git",
            r"C:\a.git",
            "C:/a.git",
            "relative/path",
            "",
        ] {
            assert!(check_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn failures_are_plain() {
        let folder = tempfile::tempdir().unwrap();
        let nowhere = folder.path().join("nowhere.git").to_string_lossy().into_owned();
        let error = Git::open(&nowhere, &Id::random(), folder.path()).unwrap().list().unwrap_err();
        assert!(error.to_string().starts_with("There is no repository at"), "{error}");
        let refused = "fatal: could not read Username for 'https://github.com': terminal prompts disabled";
        assert_eq!(explain(refused, GITHUB).to_string(), "The git server did not accept this computer.");
        let rule = "To https://github.com/a/b\n ! [remote rejected] x -> x (push declined)\nerror: failed to push";
        assert_eq!(explain(rule, GITHUB).to_string(), "Git failed: x -> x (push declined)");
    }

    /// A stand-in for `gh`, so that nothing is made on GitHub.
    #[cfg(unix)]
    #[test]
    fn makes_the_private_repository_once_and_keeps_to_one_from_before() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("gh");
        let script = r#"#!/bin/sh
cd "$(dirname "$0")"
case "$1 $2" in
  "config get") echo someone ;;
  "repo view") cat "${3#*/}" 2>/dev/null && exit
    { cat trouble || echo "GraphQL: Could not resolve to a Repository"; } >&2; exit 1 ;;
  "repo create") [ "$3 $4" = "someone/vixi-memory-vault --private" ] && echo true > "${3#*/}" && echo x >> times ;;
esac
"#;
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        for _ in 0..2 {
            assert_eq!(github(&program).unwrap(), "https://github.com/someone/vixi-memory-vault.git");
        }
        assert_eq!(std::fs::read_to_string(folder.path().join("times")).unwrap(), "x\n");
        std::fs::write(folder.path().join("vixi-memory-vault"), "false\n").unwrap();
        assert!(github(&program).unwrap_err().to_string().ends_with("is public."));

        // Nobody knows whether there is one from before.
        std::fs::write(folder.path().join("trouble"), "error connecting to api.github.com").unwrap();
        assert!(github(&program).unwrap_err().to_string().contains("error connecting"));
        std::fs::write(folder.path().join("nightbook-vault"), "true\n").unwrap();
        assert_eq!(github(&program).unwrap(), "https://github.com/someone/nightbook-vault.git");
    }
}
