//! The background process: a local web server for the window and the agents, and the loops that read, embed and rest.

use crate::{
    api,
    app::{App, explain},
    asker, browser, card, float,
    home::Home,
    login::{self, AtLogin},
    mcp,
    recall::lock,
    share::{Needs, Trouble},
    store::{Saved, Store, checkpoints::AnotherWay, plans::Otherwise},
};
use anyhow::{Context, Result};
use axum::{
    Router,
    body::{Body, Bytes},
    extract::{ConnectInfo, Query, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Response, Sse, sse::Event},
    routing::{any, get, post},
};
use include_dir::{Dir, include_dir};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    convert::Infallible,
    fs::{File, TryLockError},
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};
use tokio::sync::{broadcast, mpsc};

pub static WINDOW: Dir = include_dir!("$CARGO_MANIFEST_DIR/web/dist");

/// A chat that shows the map has fetched it by then.
const SHOWN_WITHIN: Duration = Duration::from_secs(4);
/// A ticket opens the window once, within this time.
const TICKET: Duration = Duration::from_secs(60);
/// The process ends after this long without a question or a new message, unless it shares with other computers.
const IDLE: Duration = Duration::from_secs(30 * 60);
/// The models leave memory after this long.
const REST: Duration = Duration::from_secs(5 * 60);
/// How often to ask whether it is time to share. The ways differ.
const SHARE: Duration = Duration::from_secs(20);
/// How often to look whether the computer slept.
const LOOK: Duration = Duration::from_secs(5);
/// Between two tries to download the models: at first, and at most.
const RETRY: Duration = Duration::from_secs(60);
const LATEST_RETRY: Duration = Duration::from_secs(60 * 60);
/// The longest message or request, for the pipe and for this server.
pub const MOST_BYTES: usize = 4 << 20;
/// The log starts again when it is longer than this.
const LONGEST_LOG: u64 = 1 << 20;
/// When told to stop, what is still being answered gets this long. An open window would keep us forever.
const GOODBYE: Duration = Duration::from_secs(2);

/// How to reach the background process. Written when it starts, readable only by the person.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Address {
    pub port: u16,
    pub token: String,
    pub version: String,
    pub process: u32,
}

struct Server {
    app: Arc<App>,
    token: String,
    port: u16,
    tickets: Mutex<HashMap<String, Instant>>,
    stop: tokio::sync::Notify,
}

impl Server {
    fn address(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }

    /// The end of an address that signs one window in.
    fn ticket(&self) -> String {
        let ticket = secret();
        let mut tickets = lock(&self.tickets);
        tickets.retain(|_, made| made.elapsed() < TICKET);
        tickets.insert(ticket.clone(), Instant::now());
        format!("#ticket={ticket}")
    }
}

type Shared = State<Arc<Server>>;

/// macOS keeps what a program has freed, up to 500 MB more each time that the models load. With this set it takes it back,
/// but it only looks when a program starts.
#[cfg(target_os = "macos")]
fn start_again_with_less_memory() {
    use std::os::unix::process::CommandExt;
    const SETTING: &str = "MallocSpaceEfficient";
    if std::env::var_os(SETTING).is_none()
        && let Ok(program) = std::env::current_exe()
    {
        let arguments = std::env::args_os().skip(1);
        // It stays the same process. If this fails, we go on as we are.
        let _ = std::process::Command::new(program).args(arguments).env(SETTING, "1").exec();
    }
}

/// Runs until it is told to stop or nobody needs it. A second one finds the lock taken and leaves at once.
pub fn run(home: Home) -> Result<()> {
    #[cfg(target_os = "macos")]
    start_again_with_less_memory();
    let guard = File::create(home.path("lock"))?;
    match guard.try_lock() {
        Err(TryLockError::WouldBlock) => return Ok(()),
        locked => locked?,
    }
    let log = home.path("log.txt");
    if log.metadata().is_ok_and(|data| data.len() > LONGEST_LOG) {
        File::create(log)?;
    }
    crate::home::private_folder(home.folder())?;
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    let result = runtime.block_on(serve(home));
    runtime.shutdown_timeout(GOODBYE);
    result
}

/// Repairs the memory while no process runs.
pub fn repair(home: &Home) -> Result<Option<Saved>> {
    let guard = File::create(home.path("lock"))?;
    guard.try_lock().context("Vixi Memory is just starting. Try again")?;
    let path = home.path("memory.db");
    let Some((new, saved)) = Store::rescue(&path)? else { return Ok(None) };
    Store::replace(&path, &new)?;
    Ok(Some(saved))
}

async fn serve(home: Home) -> Result<()> {
    let app = Arc::new(App::open(home.clone()).map_err(|error| explain(error, &home))?);
    // Another one each time. While we are not running, somebody else on this computer could sit at an address that the
    // person's browser knows, and leave a program there that waits for us.
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.context("No free port on this computer")?;
    let port = listener.local_addr()?.port();
    // A new one each time: whoever gets hold of an old one has nothing.
    let token = secret();
    let address =
        Address { port, token: token.clone(), version: env!("CARGO_PKG_VERSION").into(), process: std::process::id() };
    app.home.write("process.json", &address)?;
    // The window lives without it.
    let cards = open_door(&app);
    let server =
        Arc::new(Server { app: app.clone(), token, port, tickets: Mutex::default(), stop: tokio::sync::Notify::new() });

    let inside = Router::new()
        .route("/mcp", post(agent))
        .route("/api/changes", get(changes))
        .route("/api/ticket", post(ticket))
        .route("/api/stop", post(stop))
        .route("/api/{*path}", any(window))
        .route_layer(from_fn_with_state(server.clone(), check_token));
    let router = Router::new()
        .route("/api/session", post(session))
        .route("/api/hello", get(hello))
        .merge(inside)
        .fallback(get(page))
        .layer(from_fn_with_state(server.clone(), check_origin))
        .with_state(server.clone())
        .into_make_service_with_connect_info::<SocketAddr>();

    match cards {
        Ok(listener) => drop(tokio::spawn(axum::serve(listener, for_cards(server.clone())).into_future())),
        Err(error) => eprintln!("The way for the cards in chats: {error:#}"),
    }

    std::thread::spawn({
        let app = app.clone();
        move || read_forever(&app)
    });
    std::thread::spawn({
        let app = app.clone();
        move || embed_forever(&app)
    });
    std::thread::spawn({
        let app = app.clone();
        move || share_forever(&app)
    });
    if float::EXISTS {
        let program = crate::home::program()?;
        let server = server.clone();
        tokio::spawn(async move {
            let command = || {
                let mut command = tokio::process::Command::new(&program);
                command.arg("float");
                // Or it would get a terminal of its own.
                #[cfg(windows)]
                command.creation_flags(0x0800_0000);
                command
            };
            float::keep(&server.app, command, || format!("{}float.html{}", server.address(), server.ticket())).await
        });
    }
    std::thread::spawn({
        let app = app.clone();
        move || notice_sleep(&app)
    });
    let (say_ended, ended) = tokio::sync::oneshot::channel::<()>();
    let end = async move {
        let mut minute = tokio::time::interval(Duration::from_secs(30));
        loop {
            tokio::select! {
                _ = server.stop.notified() => return,
                _ = tokio::signal::ctrl_c() => return,
                _ = minute.tick() => {
                    let idle = server.app.idle();
                    if let Err(error) = lock(&server.app.store).tidy() {
                        eprintln!("Overwriting what was erased: {:#}", server.app.explain(error));
                    }
                    if idle > REST {
                        server.app.models.rest();
                        lock(&server.app.store).rest();
                        // Linux keeps what was freed too, but it can be told at any time.
                        #[cfg(all(target_os = "linux", target_env = "gnu"))]
                        unsafe {
                            libc::malloc_trim(0);
                        }
                    }
                    let is_watched = server.app.changes.receiver_count() > 0;
                    let has_cards = server.app.door.get().is_some_and(card::Door::is_needed);
                    if idle > IDLE && !is_watched && !has_cards && !server.app.is_sharing() {
                        return;
                    }
                }
            }
        }
    };
    let end = async move {
        end.await;
        let _ = say_ended.send(());
    };
    let too_long = async move {
        let _ = ended.await;
        tokio::time::sleep(GOODBYE).await;
    };
    tokio::select! {
        done = axum::serve(listener, router).with_graceful_shutdown(end) => done?,
        _ = too_long => {}
    }
    // So that everything is in one file, for whoever copies it. Somebody who still writes is not waited for.
    if let Ok(mut store) = app.store.try_lock() {
        store.rest();
    }
    // The next process may already have written its own.
    if app.home.read::<Address>("process.json").is_some_and(|there| there.process == std::process::id()) {
        let _ = std::fs::remove_file(app.home.path("process.json"));
    }
    Ok(())
}

pub fn secret() -> String {
    data_encoding::BASE64URL_NOPAD.encode(&rand::random::<[u8; 32]>())
}

/// Shows that this process knows the key, without saying it. Under the former name, because version 0.2 may ask.
pub fn proof(token: &str, nonce: &str) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(format!("nightbook {token} {nonce}")))
}

fn read_forever(app: &App) {
    loop {
        if let Err(error) = app.read() {
            eprintln!("Reading: {:#}", app.explain(error));
        }
        // Quick while the person works, slow when nothing happens.
        app.read_now.wait(Duration::from_secs(if app.idle() < Duration::from_secs(300) { 2 } else { 15 }));
    }
}

fn embed_forever(app: &App) {
    let mut retry = RETRY;
    loop {
        if lock(&app.settings).models && !app.models.ready() {
            match app.download_models(retry) {
                Ok(()) => retry = RETRY,
                Err(error) => {
                    eprintln!("Downloading: {error:#}");
                    app.models_now.wait(retry);
                    retry = (retry * 2).min(LATEST_RETRY);
                }
            }
            continue;
        }
        match app.embed_some() {
            Ok(true) => app.tell("models"),
            Ok(false) => drop(app.models_now.wait(Duration::from_secs(2))),
            Err(error) => {
                eprintln!("Embedding: {:#}", app.explain(error));
                // A model that turned out to be damaged is gone, and comes again at once.
                if app.models.ready() {
                    app.models_now.wait(RETRY);
                }
            }
        }
    }
}

/// Shares at once when something was said here, and else now and then.
fn share_forever(app: &App) {
    let (mut at_login, mut asked) = (AtLogin::default(), true);
    loop {
        at_login.settle(app.share(asked), login::set);
        asked = app.share_now.wait(SHARE);
    }
}

/// Waiting stands still while the computer sleeps, and the clock of the day goes on. Somebody who sets that clock is
/// taken for sleep too, which only costs one more look.
fn notice_sleep(app: &App) {
    loop {
        let before = SystemTime::now();
        std::thread::sleep(LOOK);
        if before.elapsed().is_err() || before.elapsed().is_ok_and(|passed| passed > LOOK * 3) {
            app.look_now();
        }
    }
}

// ---- who may ask ----

/// Only pages this process served may talk to it. A website that points its own name at 127.0.0.1 sends its own Host.
fn is_ours(headers: &HeaderMap, port: u16) -> bool {
    let ours = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    let value = |name| headers.get(name).map(|value| value.to_str().unwrap_or("?"));
    value(header::HOST).is_some_and(|host| ours.iter().any(|our| our == host))
        && value(header::ORIGIN).is_none_or(|origin| ours.iter().any(|our| origin == format!("http://{our}")))
}

async fn check_origin(State(server): Shared, request: Request, next: Next) -> Response {
    if !is_ours(request.headers(), server.port) {
        return fail(StatusCode::FORBIDDEN, "This request did not come from Vixi Memory", None);
    }
    let mut answer = next.run(request).await;
    let headers = answer.headers_mut();
    let policy = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data:; \
                  connect-src 'self'; worker-src 'self' blob:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
    headers.insert(header::CONTENT_SECURITY_POLICY, policy.parse().unwrap());
    headers.insert(header::X_FRAME_OPTIONS, "DENY".parse().unwrap());
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    headers.insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
    // Or a browser writes answers to its disk, where what the person erases would stay.
    headers.entry(header::CACHE_CONTROL).or_insert("no-store".parse().unwrap());
    answer
}

async fn check_token(State(server): Shared, request: Request, next: Next) -> Response {
    let given =
        request.headers().get(header::AUTHORIZATION).and_then(|value| value.to_str().ok()?.strip_prefix("Bearer "));
    if !given.is_some_and(|given| same(given, &server.token)) {
        return fail(StatusCode::UNAUTHORIZED, "This window is not signed in", Some("Run: vixi-memory open"));
    }
    if request.uri().path() != "/api/changes" {
        server.app.touch();
    }
    next.run(request).await
}

/// Takes the same time wherever two secrets differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

fn fail(status: StatusCode, error: &str, help: Option<&str>) -> Response {
    (status, axum::Json(json!({"error": error, "help": help}))).into_response()
}

async fn hello(State(server): Shared, Query(query): Query<HashMap<String, String>>) -> Response {
    let nonce = query.get("nonce").map(String::as_str).unwrap_or_default();
    axum::Json(json!({"proof": proof(&server.token, nonce)})).into_response()
}

async fn ticket(State(server): Shared) -> Response {
    axum::Json(json!({"url": server.address() + &server.ticket()})).into_response()
}

async fn session(State(server): Shared, ConnectInfo(them): ConnectInfo<SocketAddr>, body: Bytes) -> Response {
    let Some(body) = json(&body) else { return not_json() };
    if !browser::is_the_person(them, server.port) {
        return fail(StatusCode::FORBIDDEN, "This memory belongs to somebody else on this computer", None);
    }
    let made = body["ticket"].as_str().and_then(|ticket| lock(&server.tickets).remove(ticket));
    match made {
        Some(made) if made.elapsed() < TICKET => axum::Json(json!({"token": server.token})).into_response(),
        _ => fail(StatusCode::UNAUTHORIZED, "This link was already used or is too old", Some("Run: vixi-memory open")),
    }
}

// ---- the cards in chats ----

/// The header with the key of a card, which goes into no address and so into no log.
const KEY: &str = "x-card";
/// Who guesses a key waits so long for each answer.
const WRONG: Duration = Duration::from_millis(300);

fn open_door(app: &App) -> Result<tokio::net::TcpListener> {
    let listener = card::listen(&app.home)?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let door = card::Door::new(&lock(&app.store), port)?;
    let listener = tokio::net::TcpListener::from_std(listener)?;
    let _ = app.door.set(door);
    Ok(listener)
}

/// Nothing but the cards is at their port. It stays the same, so that the cards of older chats find it, and the window has
/// another one each time.
fn for_cards(server: Arc<Server>) -> axum::extract::connect_info::IntoMakeServiceWithConnectInfo<Router, SocketAddr> {
    Router::new().fallback(card).with_state(server).into_make_service_with_connect_info::<SocketAddr>()
}

/// A card is a page without an origin, in an app that we do not know. So any page may ask, and only the key counts.
async fn card(server: Shared, them: ConnectInfo<SocketAddr>, request: Request) -> Response {
    let mut answer = if request.method() == Method::OPTIONS {
        StatusCode::NO_CONTENT.into_response()
    } else {
        with_key(server, them, request).await
    };
    for (name, value) in [
        ("access-control-allow-origin", "*"),
        ("access-control-allow-headers", "x-card, content-type"),
        ("access-control-allow-private-network", "true"),
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
    ] {
        answer.headers_mut().insert(name, value.parse().unwrap());
    }
    answer
}

async fn with_key(State(server): Shared, ConnectInfo(them): ConnectInfo<SocketAddr>, request: Request) -> Response {
    let did = server.app.door.get().and_then(|door| {
        let text = |name: &str| request.headers().get(name)?.to_str().ok();
        let is_right = request.uri().path().starts_with("/card/")
            && text("host")? == format!("127.0.0.1:{}", door.port)
            && browser::is_the_person(them, door.port);
        door.open(text(KEY)?).filter(|_| is_right)
    });
    // The same answer whatever was wrong.
    let Some(did) = did else {
        tokio::time::sleep(WRONG).await;
        return fail(StatusCode::FORBIDDEN, "This is not for you", None);
    };
    server.app.touch();
    asked(server, request, "/card/", move |app, method, path, query, body| {
        card::handle(app, &did, method, path, query, body)
    })
    .await
}

// ---- answers ----

/// Nothing at all is fine, and something that is not JSON is not.
fn json(body: &[u8]) -> Option<Value> {
    if body.is_empty() { Some(Value::Null) } else { serde_json::from_slice(body).ok() }
}

fn not_json() -> Response {
    fail(StatusCode::BAD_REQUEST, "This is not JSON", None)
}

/// Runs work that uses the disk or the models away from the threads that serve requests.
async fn work<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> Result<T, Response> {
    let done = tokio::task::spawn_blocking(job).await;
    done.map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "Vixi Memory made a mistake. Please report it", None))
}

async fn window(State(server): Shared, request: Request) -> Response {
    asked(server, request, "/api/", |app, method, path, query, body| {
        api::handle(app, api::Viewer::Person, method, path, query, body)
    })
    .await
}

async fn asked(
    server: Arc<Server>,
    request: Request,
    start: &'static str,
    answer: impl FnOnce(&App, &str, &str, &HashMap<String, String>, &Value) -> Result<Value> + Send + 'static,
) -> Response {
    let (parts, body) = request.into_parts();
    let Ok(body) = axum::body::to_bytes(body, MOST_BYTES).await else {
        return fail(StatusCode::PAYLOAD_TOO_LARGE, "That is too much at once", None);
    };
    let Some(body) = json(&body) else { return not_json() };
    let done = work(move || {
        let query: HashMap<String, String> = Query::try_from_uri(&parts.uri).map(|query| query.0).unwrap_or_default();
        let path = parts.uri.path().trim_start_matches(start);
        answer(&server.app, parts.method.as_str(), path, &query, &body)
            .map_err(|error| (api::status(&error), server.app.explain(error)))
    });
    match done.await {
        Ok(Ok(value)) => axum::Json(value).into_response(),
        Ok(Err((status, error))) => {
            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            let Trouble { text, help, needs } = Trouble::of(&error);
            let mut answer = json!({"error": text, "help": help, "needs": needs});
            if let Some(Otherwise(plan)) = error.downcast_ref() {
                (answer["needs"], answer["plan"]) = (json!(Needs::Reading), json!(plan));
            }
            if let Some(AnotherWay(way)) = error.downcast_ref() {
                (answer["needs"], answer["checkpoint"]) = (json!(Needs::Reading), json!(way));
            }
            (status, axum::Json(answer)).into_response()
        }
        Err(answer) => answer,
    }
}

async fn agent(State(server): Shared, headers: HeaderMap, request: Request) -> Response {
    let text = |name: &str| {
        headers.get(name).and_then(|value| {
            Some(String::from_utf8_lossy(&data_encoding::BASE64.decode(value.as_bytes()).ok()?).into_owned())
        })
    };
    let [session, thread] = asker::named(text);
    let client = mcp::Client {
        agent: text("x-agent").unwrap_or_default(),
        session,
        thread,
        folder: text("x-folder").map(Into::into),
        process: headers.get("x-process").and_then(|value| value.to_str().ok()?.parse().ok()),
        first: headers.contains_key("x-first"),
        shows: headers.contains_key("x-shows"),
    };
    let Ok(body) = axum::body::to_bytes(request.into_body(), MOST_BYTES).await else {
        return (StatusCode::PAYLOAD_TOO_LARGE, axum::Json(mcp::too_long(Value::Null))).into_response();
    };
    let Some(call) = json(&body) else { return not_json() };
    if call["method"] == "tools/call" && call["params"]["name"] == "show" && !client.shows {
        tokio::spawn(open_unless_shown(server.clone(), Instant::now()));
    }
    match work(move || mcp::handle(&server.app, &call, &client)).await {
        Ok(Some(answer)) => axum::Json(answer).into_response(),
        Ok(None) => StatusCode::ACCEPTED.into_response(),
        Err(answer) => answer,
    }
}

/// A chat that can show the map fetches it right after `show`. T3 Code does so for some of its agents and not for others,
/// and a terminal never does. Then the map opens in the browser, so that whoever asks for it always sees it.
async fn open_unless_shown(server: Arc<Server>, asked: Instant) {
    tokio::time::sleep(SHOWN_WITHIN).await;
    {
        // Looked at and written in one step, or two who ask at the same moment would open it twice.
        let mut shown = lock(&server.app.shown);
        if shown.is_some_and(|shown| shown >= asked) {
            return;
        }
        *shown = Some(Instant::now());
    }
    let url = server.address() + &server.ticket();
    if let Ok(Err(error)) = tokio::task::spawn_blocking(move || browser::open(&url)).await {
        eprintln!("The map did not open: {error:#}");
    }
}

async fn changes(State(server): Shared) -> Response {
    let mut news = follow(server.app.changes.subscribe());
    let event = |what| Ok::<_, Infallible>(Event::default().data(json!({"what": what}).to_string()));
    let stream = futures_util::stream::poll_fn(move |context| news.poll_recv(context).map(|what| what.map(event)));
    Sse::new(stream).keep_alive(Default::default()).into_response()
}

/// Passes on what changed until the window is closed. One that is too slow to hear everything is told to fetch it all.
fn follow(mut changes: broadcast::Receiver<&'static str>) -> mpsc::Receiver<&'static str> {
    let (send, receive) = mpsc::channel(16);
    tokio::spawn(async move {
        loop {
            let what = tokio::select! {
                _ = send.closed() => return,
                what = changes.recv() => match what {
                    Ok(what) => what,
                    Err(broadcast::error::RecvError::Lagged(_)) => "all",
                    Err(broadcast::error::RecvError::Closed) => return,
                }
            };
            if send.send(what).await.is_err() {
                return;
            }
        }
    });
    receive
}

async fn stop(State(server): Shared) -> Response {
    server.stop.notify_one();
    StatusCode::ACCEPTED.into_response()
}

async fn page(request: Request) -> Response {
    let path = request.uri().path().trim_start_matches('/');
    let Some(file) = WINDOW.get_file(if path.is_empty() { "index.html" } else { path }) else {
        return fail(StatusCode::NOT_FOUND, "There is nothing here", None);
    };
    let kind = match path.rsplit('.').next().unwrap_or_default() {
        "js" => "text/javascript",
        "css" => "text/css",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        "png" => "image/png",
        "json" => "application/json",
        _ => "text/html; charset=utf-8",
    };
    // File names carry a hash of their content, except the page itself.
    let keep = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, keep)], Body::from(file.contents())).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_window_that_fell_behind_fetches_everything() {
        let (tell, changes) = broadcast::channel(2);
        for what in ["memory", "models", "models", "models"] {
            tell.send(what).unwrap();
        }
        drop(tell);
        let (mut news, mut heard) = (follow(changes), vec![]);
        while let Some(what) = news.recv().await {
            heard.push(what);
        }
        assert_eq!(heard, ["all", "models", "models"]);
    }
}
