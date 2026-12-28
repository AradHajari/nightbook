//! Where a route leads, as it is kept in the settings and named in a pairing code.

use super::folder::{self, Folder};
use super::git::{self, Git};
use super::s3::{self, S3};
use super::tailscale::{PORT, Peer, Server, tailnet};
use super::{Needs, Route, needing, trouble};
use crate::record::Id;
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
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

/// What another computer may know about a place, from a pairing code or a head: nothing secret. A folder goes by its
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
    /// Another computer, which we only read. It may be off, and that is no failure.
    pub peer: bool,
}

/// What opening a place may need from this computer.
pub struct Host<'a> {
    pub home: &'a Path,
    /// The folder `share` in ours.
    pub folder: &'a Path,
    pub server: &'a mut Option<Server>,
}

impl Host<'_> {
    /// Our own copy of a vault's blobs.
    pub fn blobs(&self, vault: &Id) -> Folder {
        Folder::new(self.folder.join(vault.as_str()))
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

    pub fn hint(&self, home: &Path) -> Hint {
        match self {
            Place::Git { url } => Hint::Git { url: url.clone() },
            Place::Tailscale => Hint::Tailscale,
            Place::Folder { path } => {
                let known = folder::places(home).into_iter().find(|(_, place)| place == path);
                Hint::Folder { label: known.map_or_else(|| path.display().to_string(), |(label, _)| label) }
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

    /// The ways to a vault's blobs in this place: one, or for the tailnet one for each computer that answers.
    pub fn open(&self, vault: &Id, host: &mut Host) -> Result<Vec<Way>> {
        let one = |key: &str, route: Box<dyn Route>| Ok(vec![Way { key: key.into(), route, peer: false }]);
        match self {
            Place::Git { url } => one(url, Box::new(Git::open(url, vault, host.folder)?)),
            Place::Folder { path } => {
                let help = "Connect the disk, or start the program that brings the folder here.";
                ensure!(path.is_dir(), trouble(format!("The folder {} is not there.", path.display()), help));
                let blobs = path.join("Nightbook").join(vault.as_str());
                one(&path.to_string_lossy(), Box::new(Folder::new(blobs)))
            }
            Place::S3(key) => one(&format!("{}/{}", key.endpoint, key.bucket), Box::new(S3::open(key, vault)?)),
            Place::Tailscale => {
                let tailnet = tailnet()?;
                let (address, blobs) = ((tailnet.address, PORT).into(), host.blobs(vault));
                match host.server {
                    Some(server) if server.address == address => server.show(vault, blobs),
                    _ => {
                        let start = Server::start(address, vault, blobs);
                        let help = "Close the program that uses that port, or start Nightbook again.";
                        *host.server =
                            Some(start.map_err(|e| trouble(format!("Cannot listen on Tailscale: {e}."), help))?);
                    }
                }
                let peers = tailnet.others.into_iter().map(|(_, address)| (address, PORT).into());
                let way = |address| Way {
                    key: format!("tailscale/{address}"),
                    route: Box::new(Peer::new(address, vault)),
                    peer: true,
                };
                Ok(peers.map(way).collect())
            }
            #[cfg(test)]
            Place::Memory { name } => one(name, Box::new(super::tests::memory(name, vault))),
        }
    }

    /// Whether this vault is there already.
    pub fn holds(&self, vault: &Id, host: &mut Host) -> bool {
        let ways = self.open(vault, host).unwrap_or_default();
        ways.iter().any(|way| way.route.list().is_ok_and(|names| !names.is_empty()))
    }

    /// The vaults already in this place.
    pub fn vaults(&self, host: &Host) -> Result<Vec<Id>> {
        match self {
            Place::Git { url } => Git::vaults(url, host.folder),
            Place::Folder { path } => {
                let names = folder::read_folder(&path.join("Nightbook"))?;
                Ok(names.iter().filter_map(|name| Id::parse(name)).collect())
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
                let gh = super::command::find("gh");
                let gh = gh
                    .ok_or_else(|| trouble("GitHub's command `gh` is not installed.", "Get it from cli.github.com."))?;
                Ok(Place::Git { url: git::github(&gh)? })
            }
            ("tailscale", ..) => Ok(Place::Tailscale),
            ("folder", Some(path), _) => Ok(Place::Folder { path: from_home(path, home) }),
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
                let mut paths =
                    value.map(|path| from_home(path, home)).into_iter().chain(known.into_iter().map(|(_, path)| path));
                let found = paths.find(|path| path.join("Nightbook").join(vault.as_str()).is_dir());
                let path = found.ok_or_else(|| {
                    let help = "Wait until it is up to date, or choose the folder yourself, then try again.";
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

    /// Ends what this computer keeps or runs for a place that is no longer used.
    pub fn close(&self, host: &mut Host) -> Result<()> {
        match self {
            Place::Git { url } => return Git::forget(url, host.folder),
            Place::Tailscale => *host.server = None,
            _ => {}
        }
        Ok(())
    }

    /// Writes, reads and deletes a small file, so that a wrong setting shows now and not later.
    pub fn check(&mut self, vault: &Id, host: &mut Host) -> Result<()> {
        let first = self.try_out(vault, host);
        // Most storage servers take the bucket in the path. A few want it in the server's name.
        if let (Err(_), Place::S3(key)) = (&first, &mut *self) {
            key.virtual_host = !key.virtual_host;
            if self.try_out(vault, host).is_ok() {
                return Ok(());
            }
        }
        first
    }

    fn try_out(&self, vault: &Id, host: &mut Host) -> Result<()> {
        for way in self.open(vault, host)?.iter().filter(|way| !way.peer) {
            let test = (format!("pair/{}.0", Id::random()), rand::random::<[u8; 32]>().to_vec());
            way.route.list()?;
            way.route.change(std::slice::from_ref(&test), &[])?;
            let back = way.route.list()?.contains(&test.0).then(|| way.route.get(&test.0)).transpose()?;
            way.route.change(&[], std::slice::from_ref(&test.0))?;
            let help = "Choose another place to share.";
            ensure!(back == Some(test.1), trouble("What was written there did not come back the same.", help));
        }
        Ok(())
    }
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
        std::fs::create_dir_all(path.join("Nightbook").join(vault.as_str())).unwrap();
        assert_eq!(follow(None).unwrap(), Place::Folder { path: path.clone() });
        let place = Place::Folder { path: path.clone() };
        assert_eq!((follow(path.to_str()).unwrap(), follow(Some("~/Dropbox")).unwrap()), (place.clone(), place));
        assert!(Place::follow(&Hint::Git { url: "ext::sh -c id".into() }, &vault, None, None, home.path()).is_err());
    }

    #[test]
    fn a_leading_tilde_is_the_home_folder() {
        let home = Path::new("/home/me");
        let chosen = |path: &str| Place::choose("folder", Some(path), None, home).unwrap();
        for (typed, meant) in [("~/Shared", "/home/me/Shared"), ("/disk/~", "/disk/~"), ("~other/x", "~other/x")] {
            assert_eq!(chosen(typed), Place::Folder { path: meant.into() });
        }
    }

    #[test]
    fn of_two_folders_the_one_with_that_name_is_meant() {
        let (home, vault) = (tempfile::tempdir().unwrap(), Id::random());
        for name in ["Dropbox", "OneDrive"] {
            std::fs::create_dir_all(home.path().join(name).join("Nightbook").join(vault.as_str())).unwrap();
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
