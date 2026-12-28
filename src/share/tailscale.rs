//! Blobs straight from the person's other computers: each one serves what it has on its tailnet address, read only.

use super::command::{Done, find, run};
use super::folder::Folder;
use super::{Entry, Route, limits, lock, split, trouble};
use crate::record::Id;
use anyhow::{Context, Result, ensure};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Json, Router, routing::get};
use std::net::{IpAddr, SocketAddr, TcpListener};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tokio::sync::{Semaphore, oneshot};

pub const PORT: u16 = 7433;

pub struct Tailnet {
    pub name: String,
    pub address: IpAddr,
    /// The person's other computers that are online.
    pub others: Vec<(String, IpAddr)>,
}

/// Asks the installed Tailscale who is there.
pub fn tailnet() -> Result<Tailnet> {
    let app = PathBuf::from("/Applications/Tailscale.app/Contents/MacOS/Tailscale");
    let program = find("tailscale").or_else(|| app.is_file().then_some(app));
    let program = program.ok_or_else(|| trouble("Tailscale is not installed.", "Get it from tailscale.com."))?;
    // The app's own program opens a window unless told that it is a command.
    let mut command = Command::new(program);
    command.env("TAILSCALE_BE_CLI", "1").args(["status", "--json"]);
    let Done { out, .. } = run(&mut command, &[], Duration::from_secs(10))?;
    read_status(&out)
}

fn read_status(json: &[u8]) -> Result<Tailnet> {
    let off = || trouble("Tailscale is not connected.", "Open Tailscale and sign in.");
    let status: serde_json::Value = serde_json::from_slice(json).map_err(|_| off())?;
    ensure!(status["BackendState"] == "Running", off());
    let me = &status["Self"];
    let address = |computer: &serde_json::Value| computer["TailscaleIPs"][0].as_str()?.parse::<IpAddr>().ok();
    let name = |computer: &serde_json::Value| computer["HostName"].as_str().unwrap_or("a computer").to_owned();
    let tagged = |computer: &serde_json::Value| computer["Tags"].as_array().is_some_and(|tags| !tags.is_empty());
    // A server is often tagged, and then belongs to nobody. Other people's computers are left alone.
    let ours = |peer: &serde_json::Value| peer["UserID"] == me["UserID"] || tagged(peer);
    let peers = status["Peer"].as_object().into_iter().flatten().map(|(_, peer)| peer);
    let others = peers.filter(|peer| peer["Online"] == true && ours(peer));
    Ok(Tailnet {
        name: name(me),
        address: address(me).ok_or_else(off)?,
        others: others.filter_map(|peer| Some((name(peer), address(peer)?))).take(64).collect(),
    })
}

/// What is served, and how many answers are made at once, so that nobody can fill the memory by asking.
#[derive(Clone)]
struct Shown {
    vault: Arc<Mutex<(Id, Folder)>>,
    turns: Arc<Semaphore>,
}

/// Serves one vault's blobs until it is dropped. They are sealed, so it does not ask who reads them.
pub struct Server {
    pub address: SocketAddr,
    shown: Shown,
    _stop: oneshot::Sender<()>,
}

impl Server {
    pub fn start(address: SocketAddr, vault: &Id, blobs: Folder) -> Result<Server> {
        let listener = TcpListener::bind(address).with_context(|| format!("{address} is in use"))?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let shown = Shown { vault: Arc::new(Mutex::new((vault.clone(), blobs))), turns: Arc::new(Semaphore::new(4)) };
        let (stop, stopped) = oneshot::channel::<()>();
        let app = Router::new()
            .route("/1/{vault}", get(list))
            .route("/1/{vault}/{group}/{leaf}", get(blob))
            .with_state(shown.clone());
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        thread::spawn(move || {
            runtime.block_on(async {
                let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { return };
                let serving = axum::serve(listener, app);
                tokio::select! {
                    _ = serving.into_future() => {}
                    _ = stopped => {}
                }
            });
        });
        Ok(Server { address, shown, _stop: stop })
    }

    /// Serves this vault from now on.
    pub fn show(&self, vault: &Id, blobs: Folder) {
        *lock(&self.shown.vault) = (vault.clone(), blobs);
    }
}

async fn list(State(shown): State<Shown>, Path(vault): Path<String>) -> Result<Json<Vec<Entry>>, StatusCode> {
    read(shown, vault, Folder::list).await.map(Json)
}

async fn blob(
    State(shown): State<Shown>,
    Path((vault, group, leaf)): Path<(String, String, String)>,
) -> Result<Vec<u8>, StatusCode> {
    let name = format!("{group}/{leaf}");
    split(&name).ok_or(StatusCode::NOT_FOUND)?;
    read(shown, vault, move |blobs| blobs.get(&name)).await?.ok_or(StatusCode::NOT_FOUND)
}

/// Reads from the disk without keeping the others waiting.
async fn read<T: Send + 'static>(
    shown: Shown,
    vault: String,
    read: impl FnOnce(&Folder) -> Result<T> + Send + 'static,
) -> Result<T, StatusCode> {
    let (ours, blobs) = lock(&shown.vault).clone();
    if ours.as_str() != vault {
        return Err(StatusCode::NOT_FOUND);
    }
    let turn = shown.turns.acquire_owned().await;
    let done = tokio::task::spawn_blocking(move || {
        let _turn = turn;
        read(&blobs).ok()
    });
    done.await.ok().flatten().ok_or(StatusCode::NOT_FOUND)
}

/// One other computer.
pub struct Peer {
    url: String,
    agent: ureq::Agent,
}

impl Peer {
    pub fn new(address: SocketAddr, vault: &Id) -> Peer {
        let agent = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_global(Some(Duration::from_secs(60)))
            .build()
            .into();
        Peer { url: format!("http://{address}/1/{vault}"), agent }
    }

    fn read(&self, url: &str, most: u64) -> Result<Vec<u8>> {
        Ok(self.agent.get(url).call()?.body_mut().with_config().limit(most).read_to_vec()?)
    }
}

impl Route for Peer {
    fn list(&self) -> Result<Vec<Entry>> {
        Ok(serde_json::from_slice(&self.read(&self.url, 300 * limits::LISTED as u64)?)?)
    }

    fn get(&self, name: &str) -> Result<Option<Vec<u8>>> {
        match self.read(&format!("{}/{name}", self.url), limits::BLOB) {
            Err(e) if matches!(e.downcast_ref(), Some(ureq::Error::StatusCode(404))) => Ok(None),
            blob => blob.map(Some),
        }
    }

    /// Nothing is ever written to another computer. It comes and reads.
    fn change(&self, _put: &[(String, Vec<u8>)], _delete: &[String]) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_its_blobs_and_nothing_else() {
        let home = tempfile::tempdir().unwrap();
        let blobs = Folder::new(home.path(), "blobs");
        std::fs::write(home.path().join("keys.json"), "secret").unwrap();
        let name = format!("{}.{:016}/report.{:016}", Id::random(), 0, 0);
        blobs.change(&[(name.clone(), vec![1; 3 << 20])], &[]).unwrap();
        let vault = Id::random();
        let server = Server::start("127.0.0.1:0".parse().unwrap(), &vault, blobs.clone()).unwrap();
        let peer = Peer::new(server.address, &vault);
        assert!(peer.list().unwrap().iter().map(|entry| &entry.name).eq([&name]));
        assert_eq!(peer.get(&name).unwrap().unwrap().len(), 3 << 20);
        for bad in ["../keys.json", "..%2Fkeys.json", "pair/..%2F..%2Fkeys.json", "pair/9", "pair/%00"] {
            assert!(!peer.get(bad).is_ok_and(|blob| blob.is_some()), "{bad}");
        }
        assert!(Peer::new(server.address, &Id::random()).list().is_err());
        assert!(ureq::put(&format!("{}/{name}", peer.url)).send(&b"x"[..]).is_err());
        let other = Id::random();
        server.show(&other, blobs);
        assert!(peer.list().is_err() && Peer::new(server.address, &other).list().is_ok());
    }

    #[test]
    fn finds_the_persons_computers() {
        let peer = |name: &str, user: u32, online: bool, tags: &[&str]| {
            serde_json::json!({ "HostName": name, "UserID": user, "Online": online, "Tags": tags,
                                "TailscaleIPs": ["100.64.0.9", "fd7a::9"] })
        };
        let status = serde_json::json!({
            "BackendState": "Running",
            "Self": { "HostName": "laptop", "UserID": 1, "TailscaleIPs": ["100.64.0.1"] },
            "Peer": { "a": peer("desk", 1, true, &[]), "b": peer("off", 1, false, &[]),
                      "c": peer("colleague", 2, true, &[]), "d": peer("server", 3, true, &["tag:server"]) }
        });
        // On a computer that is itself tagged, everybody's computers used to count as the person's own.
        let mut tagged = status.clone();
        tagged["Self"]["Tags"] = serde_json::json!(["tag:server"]);
        let tailnet = read_status(status.to_string().as_bytes()).unwrap();
        let names: Vec<_> = tailnet.others.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!((tailnet.address.to_string().as_str(), names), ("100.64.0.1", vec!["desk", "server"]));
        assert_eq!(read_status(tagged.to_string().as_bytes()).unwrap().others.len(), 2);
        for off in ["", "[]", r#"{"BackendState":"Stopped"}"#, r#"{"BackendState":"Running"}"#] {
            assert!(read_status(off.as_bytes()).is_err());
        }
    }
}
