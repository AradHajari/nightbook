//! The other side of the background process: finds it, starts it when needed, and passes agents' messages to it.

use crate::{
    asker,
    home::{Home, chosen, program},
    mcp,
    server::{self, Address, MOST_BYTES},
    share::Trouble,
};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::sync_channel,
    },
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct Client {
    home: Home,
    http: ureq::Agent,
    /// This program. Asked for at the start, because an update replaces the file while agents still run the old one.
    program: PathBuf,
}

impl Client {
    pub fn new(home: Home) -> Client {
        // Straight to this computer: a proxy from the environment would get to see the key and the memory.
        let settings = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(2)))
            .proxy(None)
            .max_redirects(0);
        Client { home, http: settings.build().new_agent(), program: program().unwrap_or_default() }
    }

    /// What the process wrote that started last. It may be gone.
    pub fn last(&self) -> Option<Address> {
        self.home.read("process.json")
    }

    /// Asks a process to end. Whether it does shows by its lock.
    pub fn stop(&self, address: &Address) {
        let _ = self.send(address, "POST", "/api/stop", &[], vec![]);
    }

    /// The running process, or `None`. When one crashed, its file stays and another program can get its port. So it has to
    /// show that it knows the key before it is sent anything.
    pub fn running(&self) -> Option<Address> {
        let address = self.last()?;
        let nonce = server::secret();
        let hello = self.http.get(format!("http://127.0.0.1:{}/api/hello?nonce={nonce}", address.port));
        let mut answer = hello.config().timeout_global(Some(Duration::from_secs(5))).build().call().ok()?;
        let answer: Value = serde_json::from_str(&answer.body_mut().read_to_string().ok()?).ok()?;
        (answer["proof"].as_str()? == server::proof(&address.token, &nonce)).then_some(address)
    }

    /// The running process, started now if there is none. One from an older version of Vixi Memory is replaced; a newer
    /// one is used as it is, or two agents started before and after an update would keep stopping each other's.
    pub fn address(&self) -> Result<Address> {
        let is_new = |address: &Address| !is_older(&address.version);
        if let Some(address) = self.running() {
            if is_new(&address) {
                return Ok(address);
            }
            self.stop(&address);
        }
        let start = Instant::now();
        let log = self.home.path("log.txt");
        // What earlier ones said stays in the log and is not what went wrong now.
        let said = log.metadata().map_or(0, |data| data.len());
        let mut child = self.start()?;
        let mut started = Instant::now();
        while start.elapsed() < Duration::from_secs(20) {
            if let Some(address) = self.running().filter(is_new) {
                return Ok(address);
            }
            std::thread::sleep(Duration::from_millis(50));
            match child.exited()? {
                // It leaves without an error while another one holds the lock.
                Some(true) => {
                    if started.elapsed() > Duration::from_millis(250) {
                        (child, started) = (self.start()?, Instant::now());
                    }
                }
                Some(false) => break,
                None => {}
            }
        }
        let mut words = vec![];
        let mut file = File::open(&log)?;
        file.seek(SeekFrom::Start(said))?;
        file.read_to_end(&mut words)?;
        let words = String::from_utf8_lossy(&words).split_whitespace().collect::<Vec<_>>().join(" ");
        bail!(Trouble {
            text: format!("Vixi Memory's background process did not start. {words}").trim_end().into(),
            help: Some(format!("The whole log is in {}", log.display())),
            needs: None,
        })
    }

    fn start(&self) -> Result<Running> {
        let log = File::options().append(true).create(true).open(self.home.path("log.txt"))?;
        spawn_daemon(&self.program, &self.home, log).context("Vixi Memory could not start its background process")
    }

    /// Asks the local API, starting the process if needed.
    pub fn ask(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
        let body = body.map(|body| body.to_string().into_bytes()).unwrap_or_default();
        Ok(self.send(&self.address()?, method, path, &[], body)?.unwrap_or_default())
    }

    /// Passes a message of an agent on. The process can end between two questions, for an update or because it was told to.
    /// Then the next one gets the message. Whoever hears it twice does no harm: a note that is there is not saved again.
    fn pass(&self, headers: &[(&str, String)], message: Vec<u8>) -> Result<Option<Value>> {
        for _ in 0..2 {
            match self.send(&self.address()?, "POST", "/mcp", headers, message.clone()) {
                Err(error) if error.is::<ureq::Error>() => {}
                answer => return answer,
            }
        }
        self.send(&self.address()?, "POST", "/mcp", headers, message)
    }

    /// `None` when there is nothing to say.
    fn send(
        &self,
        to: &Address,
        method: &str,
        path: &str,
        headers: &[(&str, String)],
        body: Vec<u8>,
    ) -> Result<Option<Value>> {
        let url = format!("http://127.0.0.1:{}{path}", to.port);
        let mut request = ureq::http::Request::builder()
            .method(method)
            .uri(url)
            .header("Authorization", format!("Bearer {}", to.token));
        for (name, value) in headers {
            request = request.header(*name, value);
        }
        let mut answer = self.http.run(request.header("Content-Type", "application/json").body(body)?)?;
        let text = answer.body_mut().with_config().limit(1 << 30).read_to_string()?;
        let answer: Option<Value> = (!text.is_empty()).then(|| serde_json::from_str(&text)).transpose()?;
        match answer {
            Some(answer) if answer["error"].is_string() => Err(serde_json::from_value::<Trouble>(answer)?.into()),
            answer => Ok(answer),
        }
    }
}

pub fn is_older(version: &str) -> bool {
    let numbers = |version: &str| version.split('.').map(|part| part.parse().unwrap_or(0)).collect::<Vec<u32>>();
    numbers(version) < numbers(env!("CARGO_PKG_VERSION"))
}

/// `vixi-memory mcp`: one JSON message a line, in and out. Calls run side by side, as agents make them.
pub fn pipe(home: Home) -> Result<()> {
    let client = Client::new(home);
    let folder = std::env::current_dir().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
    let chat = asker::NAMES.map(|(header, name)| (header, std::env::var(name).unwrap_or_default()));
    let agent = Arc::new(Mutex::new(String::new()));
    let recalled = Arc::new(AtomicBool::new(false));
    let can_show = AtomicBool::new(false);
    let encode = |text: &str| data_encoding::BASE64.encode(text.as_bytes());
    // As many calls at once as an agent could sensibly make. The next one waits until one of them is done.
    let (begin, end) = sync_channel::<()>(16);
    let end = Mutex::new(end);
    let mut input = std::io::stdin().lock();
    std::thread::scope(|threads| -> Result<()> {
        loop {
            let Some(line) = next_line(&mut input)? else { return Ok(()) };
            let line = match line {
                Ok(line) => line,
                Err(id) => {
                    say(&mcp::too_long(id));
                    continue;
                }
            };
            let Ok(call) = serde_json::from_slice::<Value>(&line) else {
                say(
                    &json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "This is not a JSON message"}}),
                );
                continue;
            };
            if call["method"] == "initialize" {
                let shows = &call["params"]["capabilities"]["extensions"]["io.modelcontextprotocol/ui"];
                can_show.store(!shows.is_null(), Relaxed);
                *agent.lock().unwrap() = name_of(call["params"]["clientInfo"]["name"].as_str().unwrap_or("an agent"));
            }
            let mut headers = vec![
                ("x-folder", encode(&folder)),
                ("x-agent", encode(&agent.lock().unwrap())),
                ("x-process", std::process::id().to_string()),
            ];
            headers.extend(chat.iter().map(|(header, name)| (*header, encode(name))));
            if can_show.load(Relaxed) {
                headers.push(("x-shows", "1".into()));
            }
            // One without a word is asked again at once.
            let is_asked = call["params"]["arguments"]["query"].as_str().is_some_and(|query| !query.trim().is_empty());
            if call["params"]["name"] == "recall" && is_asked && !recalled.swap(true, Relaxed) {
                headers.push(("x-first", "1".into()));
            }
            let (client, end) = (client.clone(), &end);
            begin.send(())?;
            threads.spawn(move || {
                let answer = client.pass(&headers, line).unwrap_or_else(|error| {
                    let id = call.get("id")?;
                    Some(
                        json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": format!("{error:#}")}}),
                    )
                });
                answer.iter().for_each(say);
                let _ = end.lock().map(|end| end.recv());
            });
        }
    })
}

/// The next message without the end of its line, or the id of one that is too long. `None` at the end.
fn next_line(input: &mut impl BufRead) -> Result<Option<Result<Vec<u8>, Value>>> {
    let mut line = vec![];
    // One more than the limit, for the end of the line.
    if input.take(MOST_BYTES as u64 + 1).read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    if line.pop_if(|last| *last == b'\n').is_some() || line.len() <= MOST_BYTES {
        return Ok(Some(Ok(line)));
    }
    #[derive(Deserialize)]
    struct Call {
        #[serde(default)]
        id: Value,
    }
    // Many programs write the id last, so the rest is read too, without keeping it.
    let mut rest = RestOfLine { input, is_over: false };
    let call: Option<Call> = serde_json::from_reader(BufReader::new(line.chain(&mut rest))).ok();
    io::copy(&mut rest, &mut io::sink())?;
    Ok(Some(Err(call.map(|call| call.id).unwrap_or_default())))
}

/// Reads up to the end of the line, and past it.
struct RestOfLine<'a, R> {
    input: &'a mut R,
    is_over: bool,
}

impl<R: BufRead> Read for RestOfLine<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.is_over {
            return Ok(0);
        }
        let there = self.input.fill_buf()?;
        let there = &there[..there.len().min(out.len())];
        let end = there.iter().position(|byte| *byte == b'\n');
        let count = end.unwrap_or(there.len());
        out[..count].copy_from_slice(&there[..count]);
        self.is_over = end.is_some() || there.is_empty();
        self.input.consume(count + end.is_some() as usize);
        Ok(count)
    }
}

fn say(answer: &Value) {
    let mut out = std::io::stdout().lock();
    // An agent that closed its side does not want the answer any more.
    let _ = writeln!(out, "{answer}").and_then(|_| out.flush());
}

/// Agents introduce themselves by program names. We store the short name their sessions carry.
fn name_of(client: &str) -> String {
    let client = client.to_lowercase();
    if client == "claude-ai" {
        return "claude-desktop".into();
    }
    crate::agents::AGENTS.iter().find(|agent| client.contains(agent.id)).map_or(client, |agent| agent.id.into())
}

#[cfg(not(windows))]
struct Running(std::process::Child);

#[cfg(not(windows))]
impl Running {
    /// Whether it ended without an error, once it has ended.
    fn exited(&mut self) -> Result<Option<bool>> {
        Ok(self.0.try_wait()?.map(|status| status.success()))
    }
}

#[cfg(not(windows))]
fn spawn_daemon(program: &std::path::Path, home: &Home, log: std::fs::File) -> Result<Running> {
    use std::process::{Command, Stdio};
    let mut command = Command::new(program);
    command.arg("daemon").stdin(Stdio::null()).stdout(Stdio::null()).stderr(log).current_dir(home.folder());
    // It starts in another folder than this program, where a relative path would mean something else.
    if chosen().is_some() {
        command.env("VIXI_MEMORY_HOME", home.folder());
    }
    // It must outlive the agent that started it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    Ok(Running(command.spawn()?))
}

#[cfg(windows)]
struct Running(*mut std::ffi::c_void);

#[cfg(windows)]
impl Running {
    /// Whether it ended without an error, once it has ended.
    fn exited(&mut self) -> Result<Option<bool>> {
        unsafe extern "system" {
            fn WaitForSingleObject(handle: *mut std::ffi::c_void, millis: u32) -> u32;
            fn GetExitCodeProcess(handle: *mut std::ffi::c_void, code: *mut u32) -> i32;
        }
        if unsafe { WaitForSingleObject(self.0, 0) } != 0 {
            return Ok(None);
        }
        let mut code = 0;
        if unsafe { GetExitCodeProcess(self.0, &mut code) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(Some(code == 0))
    }
}

#[cfg(windows)]
impl Drop for Running {
    fn drop(&mut self) {
        unsafe extern "system" {
            fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        }
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// Starts the background process inheriting only its log file, so callers capturing our output do not hang.
#[cfg(windows)]
fn spawn_daemon(program: &std::path::Path, home: &Home, log: std::fs::File) -> Result<Running> {
    use std::{
        ffi::{OsStr, c_void},
        os::windows::{ffi::OsStrExt, io::AsRawHandle},
        ptr::null_mut,
    };
    #[repr(C)]
    struct StartupInfo {
        cb: u32,
        reserved: *mut u16,
        desktop: *mut u16,
        title: *mut u16,
        x: u32,
        y: u32,
        x_size: u32,
        y_size: u32,
        x_chars: u32,
        y_chars: u32,
        fill: u32,
        flags: u32,
        show: u16,
        reserved2_len: u16,
        reserved2: *mut u8,
        stdin: *mut c_void,
        stdout: *mut c_void,
        stderr: *mut c_void,
    }
    #[repr(C)]
    struct StartupInfoEx {
        info: StartupInfo,
        attributes: *mut c_void,
    }
    #[repr(C)]
    struct ProcessInfo {
        process: *mut c_void,
        thread: *mut c_void,
        process_id: u32,
        thread_id: u32,
    }
    unsafe extern "system" {
        fn SetHandleInformation(handle: *mut c_void, mask: u32, flags: u32) -> i32;
        fn InitializeProcThreadAttributeList(list: *mut c_void, count: u32, flags: u32, size: *mut usize) -> i32;
        fn UpdateProcThreadAttribute(
            list: *mut c_void,
            flags: u32,
            attribute: usize,
            value: *mut c_void,
            size: usize,
            previous: *mut c_void,
            returned: *mut usize,
        ) -> i32;
        fn DeleteProcThreadAttributeList(list: *mut c_void);
        fn CreateProcessW(
            app: *const u16,
            cmdline: *mut u16,
            proc_attr: *mut c_void,
            thread_attr: *mut c_void,
            inherit: i32,
            flags: u32,
            env: *mut c_void,
            dir: *const u16,
            startup: *mut StartupInfo,
            info: *mut ProcessInfo,
        ) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    let wide = |text: &OsStr| text.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let app = wide(program.as_os_str());
    let mut cmdline: Vec<u16> = Some(b'"' as u16)
        .into_iter()
        .chain(program.as_os_str().encode_wide())
        .chain("\" daemon\0".encode_utf16())
        .collect();
    let cwd = wide(home.folder().as_os_str());
    let mut env = windows_env(home);
    let mut handle = log.as_raw_handle();
    if unsafe { SetHandleInformation(handle, 1, 1) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let mut bytes = 0usize;
    unsafe { InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut bytes) };
    let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
    let list = storage.as_mut_ptr().cast::<c_void>();
    if unsafe { InitializeProcThreadAttributeList(list, 1, 0, &mut bytes) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    struct Guard(*mut c_void);
    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { DeleteProcThreadAttributeList(self.0) };
        }
    }
    let _guard = Guard(list);
    // PROC_THREAD_ATTRIBUTE_HANDLE_LIST = 0x0002_0002
    let ok = unsafe {
        UpdateProcThreadAttribute(
            list,
            0,
            0x0002_0002,
            (&raw mut handle).cast(),
            size_of::<*mut c_void>(),
            null_mut(),
            null_mut(),
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let mut startup: StartupInfoEx = unsafe { std::mem::zeroed() };
    startup.info.cb = size_of::<StartupInfoEx>() as u32;
    startup.info.flags = 0x0000_0100; // STARTF_USESTDHANDLES
    startup.info.stderr = handle;
    startup.attributes = list;
    let mut info: ProcessInfo = unsafe { std::mem::zeroed() };
    // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | EXTENDED_STARTUPINFO_PRESENT
    let mut flags = 0x0000_0008 | 0x0000_0200 | 0x0008_0000;
    let env_ptr = match env.as_mut() {
        Some(block) => {
            flags |= 0x0000_0400; // CREATE_UNICODE_ENVIRONMENT
            block.as_mut_ptr().cast()
        }
        None => null_mut(),
    };
    let ok = unsafe {
        CreateProcessW(
            app.as_ptr(),
            cmdline.as_mut_ptr(),
            null_mut(),
            null_mut(),
            1,
            flags,
            env_ptr,
            cwd.as_ptr(),
            &raw mut startup.info,
            &raw mut info,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    unsafe { CloseHandle(info.thread) };
    Ok(Running(info.process))
}

#[cfg(windows)]
fn windows_env(home: &Home) -> Option<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    chosen()?;
    let folder = home.folder().as_os_str().to_owned();
    let mut pairs: Vec<_> = std::env::vars_os()
        .filter(|(name, _)| !name.eq_ignore_ascii_case("VIXI_MEMORY_HOME"))
        .chain([("VIXI_MEMORY_HOME".into(), folder)])
        .collect();
    pairs.sort_by_key(|(a, _)| a.to_string_lossy().to_uppercase());
    let mut block = Vec::new();
    for (name, value) in pairs {
        block.extend(name.encode_wide());
        block.push(b'=' as u16);
        block.extend(value.encode_wide());
        block.push(0);
    }
    block.push(0);
    Some(block)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_known_by_what_it_calls_itself() {
        let known = [("claude-code", "claude"), ("claude-ai", "claude-desktop"), ("codex-mcp-client", "codex")];
        for (name, id) in known {
            assert_eq!(name_of(name), id);
        }
        assert_eq!(name_of("Another app"), "another app");
    }

    #[test]
    fn a_message_at_the_limit_goes_through_and_a_longer_one_is_named() {
        let call = |length: usize| {
            let call = |pad: &str| format!(r#"{{"method":"ping","params":"{pad}","id":7}}"#);
            call(&"x".repeat(length - call("").len()))
        };
        for (length, fits) in
            [(MOST_BYTES - 1, true), (MOST_BYTES, true), (MOST_BYTES + 1, false), (MOST_BYTES * 2, false)]
        {
            let input = format!("{}\nnext\n", call(length));
            let mut input = input.as_bytes();
            match next_line(&mut input).unwrap().unwrap() {
                Ok(line) => assert!(fits && line.len() == length, "{length}"),
                Err(id) => assert!(!fits && id == 7, "{length} {id}"),
            }
            assert_eq!(next_line(&mut input).unwrap().unwrap().unwrap(), b"next", "{length}");
            assert!(next_line(&mut input).unwrap().is_none());
        }
        // Without an id, or cut off at the end.
        let long = "x".repeat(MOST_BYTES + 5);
        assert_eq!(next_line(&mut long.as_bytes()).unwrap().unwrap(), Err(Value::Null));
    }
}
