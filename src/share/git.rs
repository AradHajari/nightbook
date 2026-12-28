//! Blobs in a git repository: `<group>/<leaf>` is the file `<leaf>` on the branch `nightbook/<vault>/<group>`.
//! Each branch is one commit without a parent, replaced as a whole, so no history builds up.

use super::command::{find, run};
use super::{Route, split, trouble};
use crate::record::Id;
use anyhow::{Context, Result, bail};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const NETWORK: Duration = Duration::from_secs(600);
const LOCAL: Duration = Duration::from_secs(120);
const GITHUB: &str = "https://github.com/";
const ABOUT: &str = "# Nightbook\n\nThe other branches hold a memory that coding agents share, encrypted. Nightbook \
                     writes and deletes them by itself.\nOnly the computers that share it can read it.\n";

pub struct Git {
    git: PathBuf,
    url: String,
    vault: Id,
    /// Our own hidden repository, only a stop on the way.
    repository: PathBuf,
    /// Options that let git sign in to GitHub as `gh` does.
    sign_in: Vec<String>,
}

impl Git {
    pub fn open(url: &str, vault: &Id, folder: &Path) -> Result<Git> {
        let repository = Git::repository(url, folder);
        let git = Git { git: git()?, url: url.into(), vault: vault.clone(), repository, sign_in: sign_in(url) };
        if !git.repository.join("HEAD").exists() {
            std::fs::create_dir_all(&git.repository)?;
            git.run(&["init", "--quiet", "--bare", "--template="], &[], LOCAL)?;
        }
        Ok(git)
    }

    /// The vaults that a repository holds.
    pub fn vaults(url: &str, folder: &Path) -> Result<Vec<Id>> {
        let git = Git::open(url, &Id::default(), folder)?;
        let refs = git.text(&["ls-remote", url, "refs/heads/nightbook/*"], NETWORK)?;
        let ids = refs.lines().filter_map(|line| line.split('/').nth(3)).filter_map(Id::parse);
        Ok(ids.collect::<BTreeSet<_>>().into_iter().collect())
    }

    /// Deletes our hidden repository for this address.
    pub fn forget(url: &str, folder: &Path) -> Result<()> {
        Ok(std::fs::remove_dir_all(Git::repository(url, folder))?)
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
            .env("GIT_SSH_COMMAND", self.ssh())
            .env("LC_ALL", "C")
            .args(["-c", "core.hooksPath=/dev/null", "-c", "core.bigFileThreshold=1", "-c", "gc.auto=200"])
            .args(["-c", "gc.pruneExpire=now", "-c", "gc.autoDetach=false", "-c", "maintenance.autoDetach=false"])
            .args(["-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=30"])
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

    /// The person's own way to run ssh, but never asking anything.
    fn ssh(&self) -> String {
        let set = std::env::var("GIT_SSH_COMMAND").ok().or_else(|| {
            let done = run(Command::new(&self.git).args(["config", "core.sshCommand"]), &[], LOCAL).ok()?;
            String::from_utf8(done.out).ok().map(|text| text.trim().to_owned())
        });
        let ssh = set.filter(|command| !command.is_empty()).unwrap_or_else(|| "ssh".into());
        format!("{ssh} -oBatchMode=yes -oConnectTimeout=20 -oServerAliveInterval=15")
    }

    /// The files of a branch as we last saw it: name and object.
    fn files(&self, group: &str) -> Result<BTreeMap<String, String>> {
        // Lines of `100644 blob <object>\t<name>`.
        let tree = self.text(&["ls-tree", &self.local(group)], LOCAL)?;
        let files = tree.lines().filter_map(|line| line.strip_prefix("100644 blob ")?.split_once('\t'));
        Ok(files.map(|(object, name)| (name.into(), object.into())).collect())
    }

    /// The groups we last saw, with the commit of each.
    fn groups(&self) -> Result<BTreeMap<String, String>> {
        let refs =
            self.text(&["for-each-ref", "--format=%(objectname) %(refname:lstrip=3)", &self.local("")], LOCAL)?;
        Ok(refs.lines().filter_map(|line| line.split_once(' ')).map(|(id, name)| (name.into(), id.into())).collect())
    }

    /// Where our repository keeps what it last saw of a branch.
    fn local(&self, group: &str) -> String {
        format!("refs/nightbook/{}/{group}", self.vault)
    }
}

impl Route for Git {
    fn list(&self) -> Result<Vec<String>> {
        let branches = format!("+refs/heads/nightbook/{}/*:{}", self.vault, self.local("*"));
        let fetch = ["fetch", "--quiet", "--prune", "--no-tags", "--no-write-fetch-head", "--"];
        self.run(&[&fetch[..], &[&self.url, &branches]].concat(), &[], NETWORK)?;
        let mut names = Vec::new();
        for group in self.groups()?.keys() {
            names.extend(self.files(group)?.keys().map(|leaf| format!("{group}/{leaf}")));
        }
        Ok(names)
    }

    fn get(&self, name: &str) -> Result<Vec<u8>> {
        let (group, leaf) = split(name).context("not a blob's name")?;
        self.run(&["cat-file", "blob", &format!("{}:{leaf}", self.local(group))], &[], LOCAL)
    }

    fn change(&self, put: &[(String, Vec<u8>)], delete: &[String]) -> Result<()> {
        let names = put.iter().map(|(name, _)| name).chain(delete);
        let changed: BTreeSet<&str> = names.filter_map(|name| split(name)).map(|(group, _)| group).collect();
        let groups = self.groups()?;
        if groups.is_empty() {
            self.greet()?;
        }
        let (mut push, mut after) = (Vec::new(), Vec::new());
        for group in changed {
            let old = groups.get(group);
            let mut files = if old.is_some() { self.files(group)? } else { BTreeMap::new() };
            for (name, bytes) in put {
                if let Some(leaf) = name.strip_prefix(group).and_then(|rest| rest.strip_prefix('/')) {
                    let object = self.run(&["hash-object", "-w", "--stdin"], bytes, LOCAL)?;
                    files.insert(leaf.into(), String::from_utf8(object)?.trim().into());
                }
            }
            for name in delete {
                if let Some(leaf) = name.strip_prefix(group).and_then(|rest| rest.strip_prefix('/')) {
                    files.remove(leaf);
                }
            }
            // No files is no branch.
            let new = if files.is_empty() { String::new() } else { self.commit(&files)? };
            if new.is_empty() && old.is_none() {
                continue;
            }
            let branch = format!("refs/heads/nightbook/{}/{group}", self.vault);
            // Only over what we saw: if another computer wrote in between, nothing is lost and we try again later.
            push.push(format!("--force-with-lease={branch}:{}", old.map_or("", String::as_str)));
            after.push((self.local(group), new.clone()));
            push.push(format!("{new}:{branch}"));
        }
        let (leases, branches): (Vec<&str>, Vec<&str>) =
            push.iter().map(String::as_str).partition(|a| a.starts_with('-'));
        if branches.is_empty() {
            return Ok(());
        }
        self.run(&[&["push", "--quiet"], &leases[..], &["--", &self.url], &branches].concat(), &[], NETWORK)?;
        for (name, commit) in &after {
            let update =
                if commit.is_empty() { vec!["update-ref", "-d", name] } else { vec!["update-ref", name, commit] };
            self.run(&update, &[], LOCAL)?;
        }
        if !delete.is_empty() {
            self.run(&["gc", "--quiet", "--prune=now"], &[], LOCAL)?;
        }
        Ok(())
    }
}

impl Git {
    /// A git server makes the first branch of an empty repository its main one, and then refuses to delete it. So the
    /// first one is none of ours, and tells people who look there what this is.
    fn greet(&self) -> Result<()> {
        if !self.text(&["ls-remote", "--", &self.url], NETWORK)?.is_empty() {
            return Ok(());
        }
        let about = self.run(&["hash-object", "-w", "--stdin"], ABOUT.as_bytes(), LOCAL)?;
        let commit = self.commit(&[("README.md".into(), String::from_utf8(about)?.trim().into())].into())?;
        self.run(&["push", "--quiet", "--", &self.url, &format!("{commit}:refs/heads/main")], &[], NETWORK).map(drop)
    }

    fn commit(&self, files: &BTreeMap<String, String>) -> Result<String> {
        let tree: String = files.iter().map(|(name, object)| format!("100644 blob {object}\t{name}\n")).collect();
        let tree = String::from_utf8(self.run(&["mktree"], tree.as_bytes(), LOCAL)?)?;
        let who = ["-c", "user.name=Nightbook", "-c", "user.email=nightbook@localhost"];
        self.text(&[&who[..], &["commit-tree", "-m", "Nightbook", tree.trim()]].concat(), LOCAL)
    }
}

/// Accepts the addresses git itself is safe with, and none that carries a password, because the pairing code shows it.
pub fn check_url(url: &str) -> Result<()> {
    let bad = |text: &str, help: &str| Err(trouble(text, help));
    let example = "Use one like https://example.com/me/memory.git or git@example.com:me/memory.git.";
    if url.starts_with('-') || url.contains(char::is_whitespace) || url.contains(char::is_control) {
        return bad("This is not the address of a git repository.", example);
    }
    if let Some((scheme, rest)) = url.split_once("://") {
        let server = rest.split('/').next().unwrap_or_default();
        return match scheme {
            "https" | "http" if server.contains('@') => {
                bad("The address holds a name or password.", "Leave it out, and let git remember how to sign in.")
            }
            "https" | "http" | "ssh" if !server.is_empty() && !server.starts_with('-') => Ok(()),
            _ => bad("This is not the address of a git repository.", example),
        };
    }
    let short = url.split_once(':').is_some_and(|(server, path)| {
        server.len() > 1 && !path.is_empty() && !path.starts_with(':') && !server.contains(['/', '\\'])
    });
    // `//server` and `\\server` would make Windows sign in to that server.
    let file = Path::new(url).is_absolute() && !url.starts_with("//") && !url.starts_with(r"\\");
    if short || file { Ok(()) } else { bad("This is not the address of a git repository.", example) }
}

/// The installed git, if it is one that works.
pub fn git() -> Result<PathBuf> {
    let missing = || trouble("Git is not installed.", "Get it from git-scm.com.");
    let git = find("git").ok_or_else(missing)?;
    // Without Apple's tools, this one only opens a window that offers to install them.
    if git == Path::new("/usr/bin/git") && cfg!(target_os = "macos") {
        let tools = run(Command::new("xcode-select").arg("-p"), &[], LOCAL)?;
        if !tools.ok {
            return Err(trouble("Git is not installed.", "Run `xcode-select --install` in a terminal."));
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

/// The person's private repository `nightbook-vault` on GitHub, made if it is not there.
pub fn github(program: &Path) -> Result<String> {
    let sign_in = "Run `gh auth login` in a terminal, then try again.";
    let user = github_user(program).ok_or_else(|| trouble("GitHub's command `gh` is not signed in.", sign_in))?;
    let name = format!("{user}/nightbook-vault");
    let look = || gh(program, &["repo", "view", &name, "--json", "isPrivate", "--jq", ".isPrivate"]);
    let mut found = look()?;
    if !found.ok {
        let about = "Encrypted memory of my coding agents, kept by Nightbook";
        let made = gh(program, &["repo", "create", &name, "--private", "--disable-wiki", "--description", about])?;
        if !made.ok {
            return Err(trouble(format!("GitHub did not make {name}: {}", last_line(&made.err)), sign_in));
        }
        found = look()?;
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
    let has = |parts: &[&str]| parts.iter().any(|part| said.contains(part));
    if has(&["stale info", "fetch first", "cannot lock ref", "failed to update ref", "reference already exists"]) {
        trouble("Another computer wrote at the same moment.", "Nothing: the next round goes through.")
    } else if has(&["Host key verification failed"]) {
        trouble("This computer has not met the git server before.", "Connect to it once with ssh and accept its key.")
    } else if has(&["not found", "does not exist", "does not appear to be a git repository"]) {
        trouble(format!("There is no repository at {url}, or this account may not see it."), "Check the address.")
    } else if has(&[
        "Authentication failed",
        "could not read Username",
        "Permission denied",
        "error: 403",
        "error: 401",
    ]) {
        let help = if url.starts_with(GITHUB) {
            "Run `gh auth login` in a terminal.".to_owned()
        } else {
            format!("Make `git ls-remote {url}` work in a terminal.")
        };
        trouble("The git server did not accept this computer.", help)
    } else if has(&[
        "Could not resolve host",
        "unable to access",
        "Connection",
        "timed out",
        "Could not read from remote",
    ]) {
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
    fn only_safe_addresses_pass() {
        for good in ["https://github.com/a/b.git", "git@host:a/b.git", "ssh://git@host/a", "http://10.0.0.1/a"] {
            check_url(good).unwrap_or_else(|e| panic!("{good}: {e}"));
        }
        for bad in [
            "ext::sh -c id",
            "ext::sh",
            "--upload-pack=id",
            "https://me:secret@host/a",
            "https://token@host/a",
            "ssh://-oProxyCommand=id/a",
            "file://server/share",
            r"\\server\share",
            "//server/share",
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
    fn makes_the_private_repository_once() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("gh");
        let script = r#"#!/bin/sh
cd "$(dirname "$0")"
case "$1 $2" in
  "config get") echo someone ;;
  "repo view") cat made 2>/dev/null ;;
  "repo create") [ "$3 $4" = "someone/nightbook-vault --private" ] && echo true > made && echo x >> times ;;
esac
"#;
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        for _ in 0..2 {
            assert_eq!(github(&program).unwrap(), "https://github.com/someone/nightbook-vault.git");
        }
        assert_eq!(std::fs::read_to_string(folder.path().join("times")).unwrap(), "x\n");
        std::fs::write(folder.path().join("made"), "false\n").unwrap();
        assert!(github(&program).unwrap_err().to_string().ends_with("is public."));
    }
}
