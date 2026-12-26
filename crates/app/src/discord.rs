//! Talks to the Discord client running on this computer through its local pipe and
//! signs in with the user's own application there. The messages are in `hub_core::discord`.
//! Names, texts and tokens never reach the log.
use crate::{disk, model::{Event, Link}, shell, win::*};
use hub_core::{discord::{self as rpc, Client, Clip, Message}, store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{sync::{mpsc::*, Arc, OnceLock}, time::{Duration, Instant}};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Networking::WinHttp::*,
        Security::Cryptography::*,
        Storage::FileSystem::*,
        UI::Shell::SHCreateMemStream,
        System::{Pipes::*, RemoteDesktop::ProcessIdToSessionId, Threading::*, IO::*},
    },
};

const FILE: &str = "discord.bin";
const HOST: &str = "discord.com";
/// How often to look for Discord while it is not running.
const LOOK: Duration = Duration::from_secs(15);

pub enum Msg {
    /// Ask for permission in Discord.
    Connect,
    Mute(bool),
    Deafen(bool),
    Share,
    Leave,
    Play(Clip),
    /// The people are on screen.
    Watch(bool),
    Messages(bool),
    /// From the pipe with this number; `None` when it closed.
    Frame(u32, Option<(u32, Vec<u8>)>),
    Stop,
}

/// Forgets the permission on this computer.
pub fn forget() {
    disk::later(|| store::remove(&file(FILE)));
}

pub struct Options {
    pub app: String,
    pub messages: bool,
    /// The automated test plays Discord itself and has no server to exchange codes with.
    pub test: bool,
}

pub fn start(bus: Bus, o: Options) -> SyncSender<Msg> {
    let (tx, rx) = sync_channel(256);
    let back = tx.clone();
    spawn("discord", move || {
        let mut me = Me { bus, client: Client::default(), token: load(&o.app), refreshed: false, share: true, verifier: String::new(), shown: None, o };
        let mut number = 0;
        loop {
            match Pipe::find() {
                Some(p) => {
                    number += 1;
                    let p = Arc::new(p);
                    let end = me.session(&p, number, &rx, &back);
                    p.close();
                    if matches!(end, End::Stop) {
                        return;
                    }
                    // A wrong id stays on screen: trying again changes nothing about it.
                    if !matches!(me.shown, Some(Link::Ready("dc.bad_id"))) {
                        me.show(Link::Absent);
                    }
                }
                None => me.show(Link::Absent),
            }
            let until = Instant::now() + LOOK;
            while let Some(left) = until.checked_duration_since(Instant::now()) {
                match rx.recv_timeout(left) {
                    Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                    Ok(m) => me.note(&m),
                    Err(RecvTimeoutError::Timeout) => break,
                }
            }
        }
    });
    tx
}

enum End {
    Closed,
    Stop,
}

#[derive(Clone, Serialize, Deserialize)]
struct Token {
    app: String,
    access: String,
    refresh: String,
}

fn load(app: &str) -> Option<Token> {
    let b = std::fs::read(file(FILE)).ok()?;
    serde_json::from_slice::<Token>(&shell::unprotect(&b)?).ok().filter(|t| t.app == app)
}
fn keep(t: &Token) {
    let Some(b) = serde_json::to_vec(t).ok().and_then(|b| shell::protect(&b)) else { return };
    disk::later(move || {
        if store::write_atomic(&file(FILE), &b).is_err() {
            log("discord", "the permission could not be saved");
        }
    });
}

struct Me {
    bus: Bus,
    o: Options,
    client: Client,
    token: Option<Token>,
    /// The token was renewed in this session already.
    refreshed: bool,
    /// Whether to ask for screen sharing too, which Discord may refuse.
    share: bool,
    verifier: String,
    shown: Option<Link>,
}

impl Me {
    fn show(&mut self, l: Link) {
        if self.shown.as_ref() != Some(&l) {
            self.shown = Some(l.clone());
            self.bus.send(Event::Discord(l));
        }
    }
    /// What has to be remembered also without a connection.
    fn note(&mut self, m: &Msg) {
        match m {
            Msg::Messages(on) => self.o.messages = *on,
            Msg::Watch(on) => drop(self.client.watch(*on)),
            _ => {}
        }
    }

    fn session(&mut self, p: &Arc<Pipe>, number: u32, rx: &Receiver<Msg>, back: &SyncSender<Msg>) -> End {
        let hello = json!({ "v": 1, "client_id": self.o.app });
        if p.send(rpc::HANDSHAKE, &hello).is_err() {
            return End::Closed;
        }
        self.refreshed = false;
        let (reader, tx) = (p.clone(), back.clone());
        spawn("discord-read", move || {
            while let Ok(f) = reader.receive() {
                if tx.send(Msg::Frame(number, Some(f))).is_err() {
                    return;
                }
            }
            // A full queue is emptied soon; a closed one needs no answer.
            let _ = tx.send(Msg::Frame(number, None));
        });
        loop {
            let Ok(m) = rx.recv() else { return End::Stop };
            let on = matches!(self.shown, Some(Link::On(_)));
            let out: Vec<Value> = match m {
                Msg::Stop => return End::Stop,
                Msg::Frame(n, _) if n != number => continue,
                Msg::Frame(_, None) => return End::Closed,
                Msg::Frame(_, Some((rpc::PING, b))) => {
                    if p.write(&rpc::frame(rpc::PONG, &b)).is_err() {
                        return End::Closed;
                    }
                    continue;
                }
                Msg::Frame(_, Some((rpc::CLOSE, b))) => {
                    let code = serde_json::from_slice::<Value>(&b).ok().and_then(|v| v["code"].as_i64()).unwrap_or(0);
                    log("discord", format_args!("closed the connection: {code}"));
                    if code == 4000 {
                        self.show(Link::Ready("dc.bad_id"));
                    }
                    return End::Closed;
                }
                Msg::Frame(_, Some((_, b))) => match serde_json::from_slice(&b) {
                    Ok(v) => self.heard(&v),
                    Err(_) => continue,
                },
                Msg::Connect if matches!(self.shown, Some(Link::Ready(_))) => {
                    self.share = true;
                    self.authorize()
                }
                Msg::Watch(w) => self.client.watch(w),
                Msg::Messages(w) if on && w != self.o.messages => {
                    self.o.messages = w;
                    vec![self.client.messages(w)]
                }
                Msg::Mute(v) if on => vec![self.client.mute(v)],
                Msg::Deafen(v) if on => vec![self.client.deafen(v)],
                Msg::Share if on => vec![self.client.share(None)],
                Msg::Leave if on => vec![self.client.leave()],
                Msg::Play(c) if on => vec![self.client.play(&c)],
                m => {
                    self.note(&m);
                    continue;
                }
            };
            for v in out {
                if p.send(rpc::FRAME, &v).is_err() {
                    return End::Closed;
                }
            }
        }
    }

    fn authorize(&mut self) -> Vec<Value> {
        let mut b = [0u8; 32];
        if unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_err() {
            return vec![];
        }
        self.verifier = rpc::base64url(&b);
        let mut hash = [0u8; 32];
        if unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, self.verifier.as_bytes(), &mut hash) }.is_err() {
            return vec![];
        }
        let scopes: Vec<&str> = rpc::SCOPES.iter().chain(rpc::SHARE_SCOPES.iter().filter(|_| self.share)).copied().collect();
        self.show(Link::Asking);
        let a = json!({ "client_id": self.o.app, "scopes": scopes, "code_challenge": rpc::base64url(&hash), "code_challenge_method": "S256" });
        vec![self.client.ask("AUTHORIZE", a)]
    }
    fn authenticate(&mut self) -> Vec<Value> {
        let Some(t) = &self.token else {
            self.show(Link::Ready(""));
            return vec![];
        };
        let a = json!({ "access_token": t.access });
        vec![self.client.ask("AUTHENTICATE", a)]
    }
    fn renew(&mut self, fields: &[(&str, &str)]) -> std::result::Result<(), &'static str> {
        let t = exchange(&self.o, fields)?;
        keep(&t);
        self.token = Some(t);
        Ok(())
    }

    fn heard(&mut self, v: &Value) -> Vec<Value> {
        let (cmd, evt) = (v["cmd"].as_str().unwrap_or_default(), v["evt"].as_str().unwrap_or_default());
        if evt == "ERROR" {
            // The text may quote what was sent.
            log("discord", format_args!("a request was refused: {}", v["data"]["code"].as_i64().unwrap_or(0)));
        }
        match (cmd, evt) {
            ("DISPATCH", "READY") => self.authenticate(),
            ("AUTHORIZE", "ERROR") => {
                let declined = v["data"]["message"].as_str().is_some_and(|m| m.contains("denied"));
                if self.share && !declined {
                    self.share = false;
                    return self.authorize();
                }
                self.show(Link::Ready(if declined { "dc.declined" } else { "dc.refused" }));
                vec![]
            }
            ("AUTHORIZE", _) => {
                let code = v["data"]["code"].as_str().unwrap_or_default().to_owned();
                let verifier = std::mem::take(&mut self.verifier);
                match self.renew(&[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", rpc::REDIRECT), ("code_verifier", &verifier)]) {
                    Ok(()) => {
                        self.refreshed = true;
                        self.authenticate()
                    }
                    Err(e) => {
                        self.show(Link::Ready(e));
                        vec![]
                    }
                }
            }
            ("AUTHENTICATE", "ERROR") => {
                let old = self.token.as_ref().map(|t| t.refresh.clone()).filter(|r| !r.is_empty());
                if let Some(r) = old.filter(|_| !std::mem::replace(&mut self.refreshed, true)) {
                    match self.renew(&[("grant_type", "refresh_token"), ("refresh_token", &r)]) {
                        Ok(()) => return self.authenticate(),
                        Err("dc.offline") => {
                            // Still good: tried again with the next connection.
                            self.show(Link::Ready("dc.offline"));
                            return vec![];
                        }
                        Err(_) => {}
                    }
                }
                self.token = None;
                forget();
                self.show(Link::Ready("dc.expired"));
                vec![]
            }
            ("AUTHENTICATE", _) => {
                let out = self.client.begin(&v["data"], self.o.messages);
                self.show(Link::On(self.client.voice.clone()));
                out
            }
            (c, "ERROR") => {
                if ["TOGGLE_SCREENSHARE", "PLAY_SOUNDBOARD_SOUND", "SET_VOICE_SETTINGS", "SELECT_VOICE_CHANNEL"].contains(&c) {
                    self.bus.send(Event::DiscordRefused);
                }
                vec![]
            }
            _ => {
                let g = self.client.receive(v);
                if g.changed && matches!(self.shown, Some(Link::On(_))) {
                    self.show(Link::On(self.client.voice.clone()));
                }
                if let Some(Message { title, body }) = g.message.filter(|_| self.o.messages) {
                    self.bus.send(Event::DiscordMessage(title, body));
                }
                g.send
            }
        }
    }
}

fn exchange(o: &Options, fields: &[(&str, &str)]) -> std::result::Result<Token, &'static str> {
    if o.test {
        return Ok(Token { app: o.app.clone(), access: "test".into(), refresh: String::new() });
    }
    let mut f = vec![("client_id", o.app.as_str())];
    f.extend(fields);
    let (status, body) = request(HOST, INTERNET_DEFAULT_HTTPS_PORT, true, "/api/oauth2/token", Some(&rpc::form(&f))).report("discord", "signing in").ok_or("dc.offline")?;
    if status >= 500 || status == 429 {
        return Err("dc.offline");
    }
    let v: Value = serde_json::from_slice(&body).unwrap_or_default();
    match (status, v["access_token"].as_str()) {
        (200, Some(a)) => Ok(Token { app: o.app.clone(), access: a.into(), refresh: v["refresh_token"].as_str().unwrap_or_default().into() }),
        _ => {
            log("discord", format_args!("signing in was refused: {status}"));
            Err("dc.not_public")
        }
    }
}

const PICTURES: &str = "cdn.discordapp.com";

/// Fetches pictures one after another; `id` is `Person::avatar`. They are never saved.
pub fn picture(bus: &Bus, id: &str, test: bool) {
    static Q: OnceLock<SyncSender<(Bus, String, bool)>> = OnceLock::new();
    let q = Q.get_or_init(|| {
        let (tx, rx) = sync_channel::<(Bus, String, bool)>(128);
        spawn("pictures", move || {
            for (bus, id, test) in rx {
                let b = if test {
                    std::fs::read(file(&format!("test-{}.png", id.replace('/', "-")))).ok()
                } else {
                    request(PICTURES, INTERNET_DEFAULT_HTTPS_PORT, true, &format!("/avatars/{id}.png?size=64"), None).report("discord", "loading a picture").filter(|r| r.0 == 200).map(|r| r.1)
                };
                let i = b.and_then(|b| unsafe { SHCreateMemStream(Some(&b)) }).and_then(|s| shell::decode_stream(&s, 64).ok());
                bus.send(Event::Icon(format!("dc:{id}"), i));
            }
        });
        tx
    });
    let _ = q.try_send((bus.clone(), id.to_owned(), test));
}

/// Closes a WinHTTP handle.
struct H(*mut std::ffi::c_void);
impl H {
    fn new(p: *mut std::ffi::c_void) -> Result<Self> {
        if p.is_null() { Err(Error::from_thread()) } else { Ok(Self(p)) }
    }
}
impl Drop for H {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Sends a form, or asks for a file when there is none.
fn request(host: &str, port: u16, tls: bool, path: &str, form: Option<&str>) -> Result<(u32, Vec<u8>)> {
    unsafe {
        let s = H::new(WinHttpOpen(&HSTRING::from(hub_core::brand::ID), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 8000, 8000, 8000, 10_000)?;
        let c = H::new(WinHttpConnect(s.0, &HSTRING::from(host), port, 0))?;
        let flags = if tls { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let q = H::new(WinHttpOpenRequest(c.0, if form.is_some() { w!("POST") } else { w!("GET") }, &HSTRING::from(path), None, None, std::ptr::null(), flags))?;
        let head: Vec<u16> = "Content-Type: application/x-www-form-urlencoded".encode_utf16().collect();
        let body = form.unwrap_or_default();
        let n = body.len() as u32;
        WinHttpSendRequest(q.0, form.map(|_| &head[..]), (n > 0).then_some(body.as_ptr().cast()), n, n, 0)?;
        WinHttpReceiveResponse(q.0, std::ptr::null_mut())?;
        let (mut status, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(q.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some((&raw mut status).cast()), &mut len, std::ptr::null_mut())?;
        let mut out = Vec::new();
        let mut b = [0u8; 4096];
        while out.len() < 512 * 1024 {
            let mut got = 0;
            WinHttpReadData(q.0, b.as_mut_ptr().cast(), b.len() as u32, &mut got)?;
            if got == 0 {
                break;
            }
            out.extend(&b[..got as usize]);
        }
        Ok((status, out))
    }
}

struct Pipe {
    h: HANDLE,
    /// Set once nobody listens any more.
    stop: HANDLE,
}
unsafe impl Send for Pipe {}
unsafe impl Sync for Pipe {}
impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.h);
            let _ = CloseHandle(self.stop);
        }
    }
}

impl Pipe {
    fn find() -> Option<Self> {
        (0..10).find_map(|i| unsafe {
            let name = HSTRING::from(format!(r"\\.\pipe\discord-ipc-{i}"));
            // The other side learns who asks, but cannot act in the user's name.
            let flags = FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
            let h = CreateFileW(&name, (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING, flags, None).ok()?;
            // Pipe names are shared by everyone signed in to the computer.
            let (mut theirs, mut ours) = (0, 0);
            let same = GetNamedPipeServerSessionId(h, &mut theirs).is_ok() && ProcessIdToSessionId(GetCurrentProcessId(), &mut ours).is_ok() && theirs == ours;
            match CreateEventW(None, true, false, None) {
                Ok(stop) if same => Some(Self { h, stop }),
                e => {
                    let _ = e.map(|e| CloseHandle(e));
                    let _ = CloseHandle(h);
                    None
                }
            }
        })
    }
    fn close(&self) {
        let _ = unsafe { SetEvent(self.stop) };
    }

    /// Runs one operation to its end, or cancels it when the pipe is closed or time is up.
    fn io(&self, ms: u32, f: impl FnOnce(*mut OVERLAPPED) -> Result<()>) -> Result<usize> {
        unsafe {
            let ev = CreateEventW(None, true, false, None)?;
            let mut o = OVERLAPPED { hEvent: ev, ..Default::default() };
            let mut n = 0;
            let r = match f(&mut o) {
                Err(e) if e.code() != ERROR_IO_PENDING.to_hresult() => Err(e),
                _ => {
                    if WaitForMultipleObjects(&[ev, self.stop], false, ms) != WAIT_OBJECT_0 {
                        let _ = CancelIoEx(self.h, Some(&o));
                    }
                    // Also after cancelling: until it is over, Windows uses the buffer.
                    GetOverlappedResult(self.h, &o, &mut n, true)
                }
            };
            let _ = CloseHandle(ev);
            r.map(|()| n as usize)
        }
    }
    fn write(&self, mut b: &[u8]) -> Result<()> {
        while !b.is_empty() {
            let n = self.io(5000, |o| unsafe { WriteFile(self.h, Some(b), None, Some(o)) })?;
            if n == 0 {
                return Err(E_FAIL.into());
            }
            b = &b[n..];
        }
        Ok(())
    }
    fn send(&self, op: u32, v: &Value) -> Result<()> {
        self.write(&rpc::frame(op, v.to_string().as_bytes()))
    }
    fn fill(&self, b: &mut [u8]) -> Result<()> {
        let mut at = 0;
        while at < b.len() {
            let n = self.io(INFINITE, |o| unsafe { ReadFile(self.h, Some(&mut b[at..]), None, Some(o)) })?;
            if n == 0 {
                return Err(E_FAIL.into());
            }
            at += n;
        }
        Ok(())
    }
    fn receive(&self) -> Result<(u32, Vec<u8>)> {
        let mut h = [0u8; 8];
        self.fill(&mut h)?;
        let (op, n) = rpc::header(h).ok_or(E_FAIL)?;
        let mut b = vec![0; n];
        self.fill(&mut b)?;
        Ok((op, b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn a_form_reaches_the_server_and_the_answer_comes_back() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let (mut got, mut b) = (Vec::new(), [0; 1024]);
            while !got.ends_with(b"a=1&b=2") {
                let n = s.read(&mut b).unwrap();
                assert!(n > 0);
                got.extend(&b[..n]);
            }
            s.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello").unwrap();
            String::from_utf8(got).unwrap()
        });
        let (status, body) = request("127.0.0.1", port, false, "/x", Some("a=1&b=2")).unwrap();
        assert_eq!((status, &body[..]), (400, &b"hello"[..]));
        let sent = t.join().unwrap();
        assert!(sent.starts_with("POST /x HTTP/1.1") && sent.contains("application/x-www-form-urlencoded"));
    }
}
