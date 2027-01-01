//! Where a route leads, as it is kept in the settings and named in a pairing code.

use super::folder::{self, Folder};
use super::git::{self, Git};
use super::s3::{self, S3};
use super::tailscale::{PORT, Peer, Server, tailnet};
use super::{Entry, Needs, Route, Trouble, needing, trouble};
use crate::record::Id;
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Place {
    Git {
        url: String,
    },
    Tailscale,
    Folder {
        path: PathBuf,
    },
    S3(s3::Key),
    #[cfg(test)]
    Memory {
        name: String,
    },
}

/// What another computer may know about a place, from a pairing code or a report: nothing secret. A folder goes by its
/// label, because another computer has other paths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Hint {
    Git {
        url: String,
    },
    Tailscale,
    Folder {
        label: String,
    },
    S3 {
        endpoint: String,
        region: String,
        bucket: String,
        virtual_host: bool,
    },
    #[cfg(test)]
    Memory {
        name: String,
    },
}

/// A route that is ready for use.
pub struct Way {
    /// Tells its blobs from those of other routes. Each computer on the tailnet has its own.
    pub key: String,
    pub route: Box<dyn Route>,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// What it has taken is stored for everybody.
    Server,
    /// Somebody else carries it from here to the others, later.
    Folder,
    /// What this computer serves on the tailnet. Nobody else writes there.
    Own,
    /// Another computer, which we only read. It may be off, and that is no failure.
    Peer,
}

/// A place that did not open. It answers everything with the reason.
struct Closed(Trouble);

impl Route for Closed {
    fn list(&self) -> Result<Vec<Entry>> {
        Err(self.0.clone().into())
    }

    fn get(&self, _: &str) -> Result<Option<Vec<u8>>> {
        Err(self.0.clone().into())
    }

    fn change(&self, _: &[(String, Vec<u8>)], _: &[String]) -> Result<()> {
        Err(self.0.clone().into())
    }
}

/// What opening a place may need from this computer.
pub struct Host<'a> {
    pub home: &'a Path,
    /// The folder `share` in ours.
    pub folder: &'a Path,
    pub server: &'a mut Option<Server>,
    /// Whether others may visit this computer now.
    pub serves: bool,
}

impl Host<'_> {
    /// What this computer serves of a vault.
    pub fn blobs(&self, vault: &Id) -> Folder {
        Folder::new(self.folder, vault.as_str())
    }
}

impl Hint {
    /// What the person sees, and what tells whether two computers mean the same place.
    pub fn label(&self) -> String {
        match self {
            // The same repository by https and by ssh.
            Hint::Git { url } => {
                let url = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
                let user = url.split_once('@').filter(|(user, _)| !user.contains('/'));
                let url = user.map_or(url, |(_, rest)| rest).replacen(':', "/", 1);
                url.trim_end_matches('/').trim_end_matches(".git").into()
            }
            Hint::Tailscale => "Tailscale".into(),
            Hint::Folder { label } => label.clone(),
            Hint::S3 { endpoint, bucket, .. } => {
                format!("{bucket} at {}", endpoint.trim_start_matches("https://").trim_end_matches('/'))
            }
            #[cfg(test)]
            Hint::Memory { name } => name.clone(),
        }
    }
}

impl Place {
    pub fn kind(&self) -> &'static str {
        match self {
            Place::Git { .. } => "git",
            Place::Tailscale => "tailscale",
            Place::Folder { .. } => "folder",
            Place::S3(_) => "s3",
            #[cfg(test)]
            Place::Memory { .. } => "memory",
        }
    }

    pub fn label(&self, home: &Path) -> String {
        self.hint(home).label()
    }

    /// What the person here sees, who may have two folders with one name.
    pub fn title(&self, home: &Path) -> String {
        let label = self.label(home);
        match self {
            Place::Folder { path } if path.ends_with(&label) => path.display().to_string(),
            _ => label,
        }
    }

    pub fn hint(&self, home: &Path) -> Hint {
        match self {
            Place::Git { url } => Hint::Git { url: url.clone() },
            Place::Tailscale => Hint::Tailscale,
            Place::Folder { path } => {
                let known = folder::places(home).into_iter().find(|(_, place)| place == path);
                // Not the whole path, which often holds the person's name.
                let last = || path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
                Hint::Folder { label: known.map_or_else(last, |(label, _)| label) }
            }
            Place::S3(s3::Key { endpoint, region, bucket, virtual_host, .. }) => Hint::S3 {
                endpoint: endpoint.clone(),
                region: region.clone(),
                bucket: bucket.clone(),
                virtual_host: *virtual_host,
            },
            #[cfg(test)]
            Place::Memory { name } => Hint::Memory { name: name.clone() },
        }
    }

    /// The ways to a vault's blobs in this place: one, or for the tailnet one for each computer.
    pub fn open(&self, vault: &Id, host: &mut Host) -> Vec<Way> {
        self.ways(vault, host).unwrap_or_else(|e| {
            let route = Box::new(Closed(Trouble::of(&e)));
            vec![Way { key: self.label(host.home), route, kind: Kind::Server }]
        })
    }

    fn ways(&self, vault: &Id, host: &mut Host) -> Result<Vec<Way>> {
        let one = |key: &str, kind, route: Box<dyn Route>| Ok(vec![Way { key: key.into(), route, kind }]);
        match self {
            Place::Git { url } => one(url, Kind::Server, Box::new(Git::open(url, vault, host.folder)?)),
            Place::Folder { path } => {
                let help = "Connect the disk, or start the program that brings the folder here.";
                ensure!(path.is_dir(), trouble(format!("The folder {} is not there.", path.display()), help));
                one(&path.to_string_lossy(), Kind::Folder, Box::new(Folder::new(path, blobs(path, vault))))
            }
            Place::S3(key) => {
                let name = format!("{}/{}", key.endpoint, key.bucket);
                one(&name, Kind::Server, Box::new(S3::open(key, vault)?))
            }
            Place::Tailscale => {
                let tailnet = tailnet()?;
                let (address, blobs) = ((tailnet.address, PORT).into(), host.blobs(vault));
                match host.server {
                    _ if !host.serves => {}
                    Some(server) if server.address == address => server.show(vault, blobs),
                    _ => {
                        let start = Server::start(address, vault, blobs);
                        let help = "Close the program that uses that port, or start Vixi Memory again.";
                        *host.server =
                            Some(start.map_err(|e| trouble(format!("Cannot listen on Tailscale: {e}."), help))?);
                    }
                }
                let peers = tailnet.others.into_iter().map(|(_, address)| (address, PORT).into());
                let way = |address| Way {
                    key: format!("tailscale/{address}"),
                    route: Box::new(Peer::new(address, vault)),
                    kind: Kind::Peer,
                };
                let own = Way { key: "tailscale".into(), route: Box::new(host.blobs(vault)), kind: Kind::Own };
                Ok([own].into_iter().chain(peers.map(way)).collect())
            }
            #[cfg(test)]
            Place::Memory { name } => {
                let kind = if name.starts_with("cloud") { Kind::Folder } else { Kind::Server };
                one(name, kind, Box::new(super::tests::memory(name, vault, host.folder)))
            }
        }
    }

    /// Whether this vault is there already, for others too.
    pub fn holds(&self, vault: &Id, host: &mut Host) -> bool {
        self.open(vault, host)
            .iter()
            .any(|way| way.kind != Kind::Own && way.route.list().is_ok_and(|names| !names.is_empty()))
    }

    /// The vaults already in this place.
    pub fn vaults(&self, host: &Host) -> Result<Vec<Id>> {
        match self {
            Place::Git { url } => Git::vaults(url, host.folder),
            Place::Folder { path } => {
                let mut found = BTreeSet::new();
                for name in NAMES {
                    found.extend(Folder::new(path, name).groups()?.iter().filter_map(|name| Id::parse(name)));
                }
                Ok(found.into_iter().collect())
            }
            Place::S3(key) => S3::open(key, &Id::default())?.vaults(),
            Place::Tailscale => Ok(Vec::new()),
            #[cfg(test)]
            Place::Memory { name } => Ok(super::tests::vaults(name)),
        }
    }

    /// Makes a place from what the person chose in the window.
    pub fn choose(kind: &str, value: Option<&str>, s3: Option<s3::Key>, home: &Path) -> Result<Place> {
        let value = value.map(str::trim).filter(|value| !value.is_empty());
        match (kind, value, s3) {
            ("git", Some(url), _) => {
                git::check_url(url)?;
                Ok(Place::Git { url: url.into() })
            }
            ("git", None, _) => {
                let missing = || trouble("GitHub's command `gh` is not installed.", "Get it from cli.github.com.");
                let gh = super::command::find("gh").ok_or_else(missing)?;
                Ok(Place::Git { url: git::github(&gh)? })
            }
            ("tailscale", ..) => Ok(Place::Tailscale),
            ("folder", Some(path), _) => {
                let path = from_home(path, home);
                // Vixi Memory works in the background, somewhere else.
                ensure!(path.is_absolute(), trouble("This is not a whole path.", "Begin at the disk, or with ~/."));
                Ok(Place::Folder { path })
            }
            ("s3", _, Some(key)) => Ok(Place::S3(key)),
            #[cfg(test)]
            ("memory", Some(name), _) => Ok(Place::Memory { name: name.into() }),
            _ => bail!(trouble("Something is missing.", "Fill in where to share.")),
        }
    }

    /// Finds the place another computer speaks of on this one. `value` is a folder and `s3` a key, if the person gave one.
    pub fn follow(hint: &Hint, vault: &Id, value: Option<&str>, s3: Option<&s3::Key>, home: &Path) -> Result<Place> {
        match hint {
            Hint::Git { url } => Place::choose("git", Some(url), None, home),
            Hint::Tailscale => Ok(Place::Tailscale),
            Hint::Folder { label } => {
                let mut known = folder::places(home);
                known.sort_by_key(|(name, _)| name != label);
                // Often it is in the home folder of both. The name comes from the other computer, so only a plain one counts.
                let is_plain = Path::new(label).components().eq([std::path::Component::Normal(label.as_ref())]);
                let mut paths = (value.map(|path| from_home(path, home)).into_iter())
                    .chain(known.into_iter().map(|(_, path)| path))
                    .chain(is_plain.then(|| home.join(label)));
                let is_right = |path: &Path| path.join(blobs(path, vault)).is_dir();
                let found = paths.find(|path| path.is_absolute() && is_right(path));
                let path = found.ok_or_else(|| {
                    let help = "Wait until it is there, or write down where it is on this computer.";
                    needing(Needs::Folder, format!("The shared folder ({label}) has not reached this computer."), help)
                })?;
                Ok(Place::Folder { path })
            }
            Hint::S3 { endpoint, region, bucket, virtual_host } => {
                let help = "Enter a key for it, then try again.";
                let text = format!("The bucket {bucket} at {endpoint} needs a key.");
                let key = s3.ok_or_else(|| needing(Needs::Key, text, help))?;
                Ok(Place::S3(s3::Key {
                    endpoint: endpoint.clone(),
                    region: region.clone(),
                    bucket: bucket.clone(),
                    virtual_host: *virtual_host,
                    ..key.clone()
                }))
            }
            #[cfg(test)]
            Hint::Memory { name } => Ok(Place::Memory { name: name.clone() }),
        }
    }

    /// Whether there are files of this computer. Over the tailnet the others only read what is here.
    pub fn keeps_files(&self) -> bool {
        *self != Place::Tailscale
    }

    /// Where a vault's files are when this computer does not use the place any more, for a person who wants to delete them.
    pub fn stays(&self, vault: &Id) -> Option<String> {
        match self {
            Place::Git { url } => {
                Some(format!("{}, branches nightbook/{vault}/…", Hint::Git { url: url.clone() }.label()))
            }
            Place::Folder { path } => Some(path.join(blobs(path, vault)).display().to_string()),
            Place::S3(key) => Some(format!("{}/{}/nightbook/{vault}/", key.endpoint.trim_end_matches('/'), key.bucket)),
            // Each computer keeps its own.
            Place::Tailscale => None,
            #[cfg(test)]
            Place::Memory { name } => Some(name.clone()),
        }
    }

    /// Forgets what opens the place, and keeps where it is.
    pub fn forget_key(&mut self) {
        if let Place::S3(key) = self {
            (key.key, key.secret) = (String::new(), String::new());
        }
    }

    /// Ends what this computer keeps or runs for a place that is no longer used.
    pub fn close(&self, host: &mut Host) -> Result<()> {
        match self {
            Place::Git { url } => return Git::forget(url, host.folder),
            Place::Tailscale => *host.server = None,
            _ => {}
        }
        Ok(())
    }

    /// Uses the place once, so that a wrong setting shows now and not later. If somebody `writes` there afterwards, this
    /// also writes a small file, reads it and deletes it. Answers with the one of the `others` where that file is too: it is
    /// the same place under another name, such as a folder and a link to it.
    pub fn check(&mut self, vault: &Id, host: &mut Host, writes: bool, others: &[Place]) -> Result<Option<Place>> {
        let first = self.try_out(vault, host, writes, others);
        // Most storage servers take the bucket in the path. A few want it in the server's name.
        if let (Err(_), Place::S3(key)) = (&first, &mut *self) {
            key.virtual_host = !key.virtual_host;
            return self.try_out(vault, host, writes, others).or(first);
        }
        first
    }

    fn try_out(&self, vault: &Id, host: &mut Host, writes: bool, others: &[Place]) -> Result<Option<Place>> {
        let mut same = None;
        for way in self.open(vault, host).iter().filter(|way| way.kind != Kind::Peer) {
            way.route.list()?;
            if !writes {
                continue;
            }
            let test = (format!("pair/{}.0", Id::random()), rand::random::<[u8; 32]>().to_vec());
            way.route.change(std::slice::from_ref(&test), &[])?;
            let shows = |way: &Way| Ok::<_, anyhow::Error>(way.route.list()?.iter().any(|entry| entry.name == test.0));
            let back = shows(way)?.then(|| way.route.get(&test.0)).transpose()?.flatten();
            for other in others.iter().filter(|other| other.kind() == self.kind()) {
                let ways = other.open(vault, host);
                same = same.or(ways.iter().any(|way| shows(way).unwrap_or_default()).then(|| other.clone()));
            }
            way.route.change(&[], std::slice::from_ref(&test.0))?;
            let help = "Choose another place to share.";
            ensure!(back == Some(test.1), trouble("What was written there did not come back the same.", help));
        }
        Ok(same)
    }
}

/// Our folder in one that is shared, as it is called now and as version 0.2 called it.
const NAMES: [&str; 2] = ["Vixi Memory", "Nightbook"];

/// Where a vault's files are in a shared folder. One that is there under the former name stays there, because a
/// computer with version 0.2 looks nowhere else.
fn blobs(path: &Path, vault: &Id) -> PathBuf {
    let [new, former] = NAMES.map(|name| Path::new(name).join(vault.as_str()));
    if path.join(&former).is_dir() { former } else { new }
}

/// A path as a person types it, who may mean their home folder by `~`.
fn from_home(path: &str, home: &Path) -> PathBuf {
    Path::new(path).strip_prefix("~").map_or_else(|_| path.into(), |rest| home.join(rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_holds_no_secret_of_a_bucket_and_asks_for_it() {
        let key = s3::Key {
            endpoint: "https://s3.example.com".into(),
            region: "auto".into(),
            bucket: "mine".into(),
            key: "the-key".into(),
            secret: "the-secret".into(),
            virtual_host: true,
        };
        let (home, vault) = (tempfile::tempdir().unwrap(), Id::random());
        let hint = Place::S3(key.clone()).hint(home.path());
        let text = serde_json::to_string(&hint).unwrap();
        assert!(text.contains("mine") && !text.contains("the-"), "{text}");
        let error = Place::follow(&hint, &vault, None, None, home.path()).unwrap_err();
        assert_eq!(error.to_string(), "The bucket mine at https://s3.example.com needs a key.");
        assert_eq!(super::super::Trouble::of(&error).needs, Some(Needs::Key));
        // Only the key and the secret are the person's to give. Where they are used is up to the code.
        let typed = s3::Key { endpoint: String::new(), bucket: String::new(), virtual_host: false, ..key.clone() };
        assert_eq!(Place::follow(&hint, &vault, None, Some(&typed), home.path()).unwrap(), Place::S3(key));
    }

    #[test]
    fn a_folder_is_found_by_the_vault_in_it() {
        let (home, vault) = (tempfile::tempdir().unwrap(), Id::random());
        let hint = Hint::Folder { label: "Dropbox".into() };
        let follow = |value| Place::follow(&hint, &vault, value, None, home.path());
        let error = follow(None).unwrap_err();
        assert!(error.to_string().contains("(Dropbox) has not reached this computer"));
        assert_eq!(super::super::Trouble::of(&error).needs, Some(Needs::Folder));
        let path = home.path().join("Dropbox");
        std::fs::create_dir_all(path.join("Vixi Memory").join(vault.as_str())).unwrap();
        assert_eq!(follow(None).unwrap(), Place::Folder { path: path.clone() });
        let place = Place::Folder { path: path.clone() };
        assert_eq!((follow(path.to_str()).unwrap(), follow(Some("~/Dropbox")).unwrap()), (place.clone(), place));
        assert!(Place::follow(&Hint::Git { url: "ext::sh -c id".into() }, &vault, None, None, home.path()).is_err());
    }

    /// A computer with version 0.2 looks nowhere else.
    #[test]
    fn a_vault_that_is_shared_under_the_former_name_stays_there() {
        let (home, old, new) = (tempfile::tempdir().unwrap(), Id::random(), Id::random());
        let place = Place::Folder { path: home.path().join("Dropbox") };
        let (former, now) = (home.path().join("Dropbox/Nightbook"), home.path().join("Dropbox/Vixi Memory"));
        std::fs::create_dir_all(former.join(old.as_str())).unwrap();
        let mut server = None;
        let mut host = Host { home: home.path(), folder: home.path(), serves: false, server: &mut server };
        for vault in [&old, &new] {
            let put = [(format!("pair/{}.0", Id::random()), b"something".to_vec())];
            place.open(vault, &mut host)[0].route.change(&put, &[]).unwrap();
        }
        assert!(former.join(old.as_str()).join("pair").exists() && !now.join(old.as_str()).exists());
        assert!(now.join(new.as_str()).join("pair").exists() && !former.join(new.as_str()).exists());
        let all = |vaults: Vec<Id>| vaults.into_iter().collect::<BTreeSet<_>>();
        assert_eq!(all(place.vaults(&host).unwrap()), all(vec![old.clone(), new]), "both are found with the words");
        let hint = Hint::Folder { label: "Dropbox".into() };
        assert_eq!(Place::follow(&hint, &old, None, None, home.path()).unwrap(), place);
        assert_eq!(place.stays(&old), Some(former.join(old.as_str()).display().to_string()));
    }

    #[test]
    fn a_folder_of_the_same_name_in_the_home_folder_needs_no_question() {
        let (home, vault) = (tempfile::tempdir().unwrap(), Id::random());
        let follow = |label: &str| {
            Place::follow(&Hint::Folder { label: label.into() }, &vault, None, None, &home.path().join("me"))
        };
        for path in ["me/Shared", "other"] {
            std::fs::create_dir_all(home.path().join(path).join("Vixi Memory").join(vault.as_str())).unwrap();
        }
        assert_eq!(follow("Shared").unwrap(), Place::Folder { path: home.path().join("me/Shared") });
        let outside = home.path().join("other").display().to_string();
        for label in ["../other", &outside, "Shared/../../other", "."] {
            assert!(follow(label).is_err(), "{label}");
        }
    }

    /// The same path would be another folder for the program in the background.
    #[test]
    fn a_folder_that_is_given_with_a_code_needs_its_whole_path() {
        let (vault, here) = (Id::random(), std::env::current_dir().unwrap());
        let shared = tempfile::tempdir_in(&here).unwrap();
        std::fs::create_dir_all(shared.path().join("Vixi Memory").join(vault.as_str())).unwrap();
        let hint = Hint::Folder { label: "Shared".into() };
        let follow = |path: &Path| Place::follow(&hint, &vault, path.to_str(), None, shared.path());
        assert!(follow(shared.path()).is_ok() && follow(shared.path().strip_prefix(&here).unwrap()).is_err());
    }

    #[test]
    fn a_leading_tilde_is_the_home_folder() {
        let home = Path::new(if cfg!(windows) { r"C:\Users\me" } else { "/home/me" });
        let chosen = |path: &str| Place::choose("folder", Some(path), None, home);
        let elsewhere = home.join("disk/~");
        for (typed, meant) in [("~/Shared", home.join("Shared")), (elsewhere.to_str().unwrap(), elsewhere.clone())] {
            assert_eq!(chosen(typed).unwrap(), Place::Folder { path: meant });
        }
        assert!(["~other/x", "Shared", "./x"].iter().all(|typed| chosen(typed).is_err()));
    }

    #[test]
    fn of_two_folders_the_one_with_that_name_is_meant() {
        let (home, vault) = (tempfile::tempdir().unwrap(), Id::random());
        for name in ["Dropbox", "OneDrive"] {
            std::fs::create_dir_all(home.path().join(name).join("Vixi Memory").join(vault.as_str())).unwrap();
            let hint = Hint::Folder { label: name.into() };
            let place = Place::follow(&hint, &vault, None, None, home.path()).unwrap();
            assert_eq!(place, Place::Folder { path: home.path().join(name) });
            assert_eq!(place.hint(home.path()), hint);
        }
    }

    #[test]
    fn the_same_repository_has_one_label() {
        let label = |url: &str| Hint::Git { url: url.into() }.label();
        for url in [
            "https://git.example.com/me/memory.git",
            "git@git.example.com:me/memory",
            "ssh://git.example.com/me/memory/",
        ] {
            assert_eq!(label(url), "git.example.com/me/memory");
        }
        assert_eq!(label("/disk/a@b/memory.git"), "/disk/a@b/memory");
    }
}
