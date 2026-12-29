//! For tests: the service on this Mac, as its contract has it ("HTTP", "登入規則",
//! "扣場規則"), without Google, Claude or a database. All in it is made up. It
//! writes down what it is asked, and can be told to go wrong. It only asks for agreements once it
//! is told which ([`Fake::wants`]).

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

use super::account::{Account, Now, Store};
use super::service::{Backend, Service};
use crate::notice::Texts;

/// What happens to a request instead of the usual.
#[derive(Clone, Debug)]
pub enum Plan {
    /// Nothing special: to leave one out.
    Pass,
    /// This status and code, and retry-after in seconds; nothing is done.
    Say(u16, &'static str, Option<u64>),
    /// It is done, and the answer gets lost.
    Lose,
    /// The connection breaks, and nothing is done.
    Drop,
    /// No answer, ever.
    Never,
    /// The usual, this much later.
    Late(Duration),
    /// The usual, once the test says so.
    Held(Arc<AtomicBool>),
}

/// A request as it came.
#[derive(Clone, Debug)]
pub struct Asked {
    /// "start", "token", "refresh", "logout", "me", "delete", "agree", "open",
    /// "messages", "end", "direct" (Claude's own) or "other".
    pub what: &'static str,
    pub id: String,
    pub body: Value,
    pub head: HashMap<String, String>,
    pub bearer: Option<String>,
    /// The number of its connection.
    pub line: usize,
    pub at: Instant,
}

struct Sitting {
    kind: String,
    until: u64,
    ended: bool,
    charged: bool,
}

#[derive(Default)]
struct World {
    asked: Vec<Asked>,
    next: HashMap<&'static str, VecDeque<Plan>>,
    always: HashMap<&'static str, Plan>,
    /// The challenge that a code belongs to.
    codes: HashMap<String, String>,
    /// Until when.
    access: HashMap<String, u64>,
    refresh: HashSet<String>,
    void: HashSet<String>,
    sittings: HashMap<String, Sitting>,
    opened: HashMap<String, usize>,
    left: i64,
    /// The versions that it knows, the ones in force last. None: it is a service that has no
    /// `/v1/agreements`, and asks for nothing.
    versions: Option<Vec<[String; 2]>>,
    told: Vec<[String; 2]>,
    says: VecDeque<Vec<(u64, Vec<u8>)>>,
    hung_up: Vec<Instant>,
    pages: Vec<String>,
}

struct Shared {
    world: Mutex<World>,
    /// Milliseconds that both clocks are ahead, and the service's by itself.
    ahead: AtomicU64,
    alone: AtomicU64,
    count: AtomicUsize,
}

#[derive(Clone, Default)]
pub struct Memory(Arc<Mutex<Option<String>>>);

impl Store for Memory {
    fn exists(&self) -> bool {
        self.0.lock().unwrap().is_some()
    }
    fn read(&self) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn save(&self, text: &str) -> Result<()> {
        *self.0.lock().unwrap() = Some(text.into());
        Ok(())
    }
    fn remove(&self) -> Result<()> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
}

pub struct Fake {
    pub url: String,
    pub dir: PathBuf,
    shared: Arc<Shared>,
    store: Memory,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn clock() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

/// S256, by macOS itself.
fn s256(text: &str) -> String {
    unsafe extern "C" {
        fn CC_SHA256(data: *const u8, len: u32, out: *mut u8) -> *mut u8;
    }
    let mut sum = [0u8; 32];
    // SAFETY: it reads as many bytes as it is told, and writes 32.
    unsafe { CC_SHA256(text.as_ptr(), text.len() as u32, sum.as_mut_ptr()) };
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for c in sum.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        (0..=c.len()).for_each(|i| out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char));
    }
    out
}

/// Of an address.
pub fn param(url: &str, name: &str) -> Option<String> {
    url.split_once('?')?.1.split('&').find_map(|p| p.strip_prefix(name)?.strip_prefix('=').map(String::from))
}

/// Lower case, as `8-4-4-4-12`.
pub fn is_uuid(id: &str) -> bool {
    id.len() == 36 && id.char_indices().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { matches!(c, '0'..='9' | 'a'..='f') })
}

/// One answer of Claude's, as events.
pub fn events(text: &str) -> String {
    [
        json!({"type": "message_start", "message": {"usage": {"input_tokens": 100, "output_tokens": 1}}}),
        json!({"type": "ping"}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}}),
        json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 50}}),
        json!({"type": "message_stop"}),
    ]
    .iter()
    .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
    .collect()
}

/// The beginning of one, and then the service's own error.
pub fn breaks_off(text: &str) -> String {
    let all = events(text);
    let n = all.find("event: message_delta").unwrap();
    all[..n].to_string() + "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"ai_failed\"}}\n\n"
}

pub fn versions(t: &Texts) -> [String; 2] {
    [t.privacy.version(), t.terms.version()]
}

type Fail = (u16, &'static str);
const BAD: Fail = (400, "bad_request");
const OUT: Fail = (401, "signed_out");

impl Fake {
    pub fn new() -> Fake {
        crate::notice::for_tests::agreed();
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("openwhy-service-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        let shared = Arc::new(Shared { world: Mutex::new(World { left: 5, ..World::default() }), ahead: AtomicU64::new(0), alone: AtomicU64::new(0), count: AtomicUsize::new(0) });
        let s = shared.clone();
        std::thread::spawn(move || {
            for (line, c) in server.incoming().flatten().enumerate() {
                let s = s.clone();
                std::thread::spawn(move || {
                    let _ = c.set_nodelay(true);
                    let _ = s.serve(c, line);
                });
            }
        });
        Fake { url, dir, shared, store: Memory(Arc::default()) }
    }

    pub fn store(&self) -> Arc<dyn Store> {
        Arc::new(self.store.clone())
    }

    /// What is in the store.
    pub fn kept(&self) -> Option<String> {
        self.store.0.lock().unwrap().clone()
    }

    /// The App's clock.
    pub fn now(&self) -> Now {
        let s = self.shared.clone();
        Arc::new(move || clock() + s.ahead.load(SeqCst))
    }

    /// Time goes by, for both.
    pub fn later(&self, by: Duration) {
        self.shared.ahead.fetch_add(by.as_millis() as u64, SeqCst);
    }

    /// And only for the service.
    pub fn service_later(&self, by: Duration) {
        self.shared.alone.fetch_add(by.as_millis() as u64, SeqCst);
    }

    /// As the App has it when it opens.
    pub fn account(&self) -> Account {
        Account::new(Service::at(&self.url).unwrap(), self.store(), self.now())
    }

    pub fn signed_in(&self) -> Account {
        let a = self.account();
        a.sign_in(&|url| self.browse(url), Duration::from_secs(5), &Default::default()).unwrap_or_else(|e| panic!("signing in: {}", e.text()));
        a
    }

    /// Where the App remembers its sessions.
    pub fn file(&self) -> PathBuf {
        self.dir.join("sessions.json")
    }

    /// Whoever is in the store; as after the App was opened again.
    pub fn backend(&self) -> Backend {
        Backend::new(self.account(), self.file())
    }

    pub fn ready(&self) -> Backend {
        self.signed_in();
        self.backend()
    }

    pub fn plan(&self, what: &'static str, plans: &[Plan]) {
        self.shared.world.lock().unwrap().next.entry(what).or_default().extend(plans.iter().cloned());
    }

    /// From now on, once there is no other plan; `Pass` ends it.
    pub fn always(&self, what: &'static str, plan: Plan) {
        self.shared.world.lock().unwrap().always.insert(what, plan);
    }

    /// The next answer, in pieces: milliseconds before each. The last one is
    /// given again and again.
    pub fn says(&self, pieces: Vec<(u64, Vec<u8>)>) {
        self.shared.world.lock().unwrap().says.push_back(pieces);
    }

    /// This from now on, and nothing that was to come.
    pub fn only_says(&self, pieces: Vec<(u64, Vec<u8>)>) {
        self.shared.world.lock().unwrap().says = [pieces].into();
    }

    /// From now on it knows these texts, and the last ones are in force.
    pub fn wants(&self, texts: &[Texts]) {
        self.shared.world.lock().unwrap().versions = Some(texts.iter().map(versions).collect());
    }

    /// The versions that the account has agreed to, as far as it knows: the privacy notice's, and
    /// the terms'.
    pub fn told(&self) -> Vec<[String; 2]> {
        self.shared.world.lock().unwrap().told.clone()
    }

    pub fn left(&self) -> i64 {
        self.shared.world.lock().unwrap().left
    }

    pub fn asked(&self, what: &str) -> Vec<Asked> {
        self.all().into_iter().filter(|a| a.what == what).collect()
    }

    pub fn all(&self) -> Vec<Asked> {
        self.shared.world.lock().unwrap().asked.clone()
    }

    /// When the App hung up in the middle of an answer.
    pub fn hung_up(&self) -> Vec<Instant> {
        self.shared.world.lock().unwrap().hung_up.clone()
    }

    /// What the browser was shown in the end.
    pub fn pages(&self) -> Vec<String> {
        self.shared.world.lock().unwrap().pages.clone()
    }

    /// All that is in the files of this folder, with their names.
    pub fn files(&self) -> String {
        let mut out = String::new();
        for e in std::fs::read_dir(&self.dir).unwrap().flatten() {
            out += &format!("{:?}: {}\n", e.file_name(), String::from_utf8_lossy(&std::fs::read(e.path()).unwrap_or_default()));
        }
        out
    }

    /// The browser: goes to the service, and from there to the App, as Google
    /// would have it.
    pub fn browse(&self, url: &str) -> Result<()> {
        let path = url.strip_prefix(&self.url).context("another place")?;
        let said = get(self.url.trim_start_matches("http://"), path)?;
        ensure!(said.starts_with("HTTP/1.1 302"), "the service says {}", said.lines().next().unwrap_or_default());
        let to = said.lines().find_map(|l| l.strip_prefix("location: http://")).context("nowhere to go")?.to_string();
        let (host, path) = to.split_once('/').context("no path")?;
        self.arrive(host.to_string(), format!("/{path}"));
        Ok(())
    }

    /// Somebody asks the App for this.
    pub fn come_back(&self, port: u16, path: &str) -> Result<()> {
        self.arrive(format!("127.0.0.1:{port}"), path.into());
        Ok(())
    }

    fn arrive(&self, host: String, path: String) {
        let s = self.shared.clone();
        std::thread::spawn(move || {
            let page = get(&host, &path).unwrap_or_default();
            // A code that is a real one's page: not of what goes wrong.
            if path.contains("code=code-fake") && page.starts_with("HTTP/1.1 200") {
                s.world.lock().unwrap().pages.push(page);
            }
        });
        // It is there before anything else that is asked for after it.
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn get(host: &str, path: &str) -> Result<String> {
    let mut c = TcpStream::connect(host)?;
    c.set_read_timeout(Some(Duration::from_secs(10)))?;
    c.write_all(format!("GET {path} HTTP/1.1\r\nhost: {host}\r\nconnection: close\r\n\r\n").as_bytes())?;
    let mut all = vec![];
    let _ = c.read_to_end(&mut all);
    Ok(String::from_utf8_lossy(&all).into_owned())
}

fn reply(c: &mut TcpStream, status: u16, more: &str, body: &str) -> std::io::Result<()> {
    c.write_all(format!("HTTP/1.1 {status} X\r\n{more}content-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", body.len()).as_bytes())
}

/// Whether the other side hung up, looking for this long.
fn gone(c: &TcpStream, long: Duration) -> bool {
    let end = Instant::now() + long;
    let _ = c.set_nonblocking(true);
    let gone = loop {
        match c.peek(&mut [0]) {
            Ok(0) => break true,
            Err(e) if e.kind() != std::io::ErrorKind::WouldBlock => break true,
            _ if Instant::now() >= end => break false,
            _ => std::thread::sleep(Duration::from_millis(2).min(end.saturating_duration_since(Instant::now()))),
        }
    };
    let _ = c.set_nonblocking(false);
    gone
}

impl Shared {
    fn now(&self) -> u64 {
        clock() + self.ahead.load(SeqCst) + self.alone.load(SeqCst)
    }

    fn serve(&self, mut c: TcpStream, line: usize) -> Result<()> {
        let mut got = vec![];
        loop {
            let mut b = [0; 16384];
            let (head, body) = loop {
                if let Some(h) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&got[..h]).into_owned();
                    let len = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").and_then(|n| n.trim().parse().ok())).unwrap_or(0);
                    if got.len() >= h + 4 + len {
                        let body = got[h + 4..h + 4 + len].to_vec();
                        got.drain(..h + 4 + len);
                        break (head, body);
                    }
                }
                let n = c.read(&mut b)?;
                if n == 0 {
                    return Ok(());
                }
                got.extend(&b[..n]);
            };
            self.answer(&mut c, line, &head, &body)?;
            if head.to_lowercase().contains("connection: close") {
                return Ok(());
            }
        }
    }

    fn answer(&self, c: &mut TcpStream, line: usize, head: &str, body: &[u8]) -> Result<()> {
        let mut lines = head.lines();
        let mut first = lines.next().unwrap_or_default().split(' ');
        let (method, url) = (first.next().unwrap_or_default().to_string(), first.next().unwrap_or_default().to_string());
        let head: HashMap<String, String> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.to_lowercase(), v.trim().to_string())).collect();
        let path = url.split('?').next().unwrap().to_string();
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let (what, id) = match (method.as_str(), &parts[..]) {
            ("GET", ["v1", "auth", "start"]) => ("start", ""),
            ("POST", ["v1", "auth", "token"]) => ("token", ""),
            ("POST", ["v1", "auth", "refresh"]) => ("refresh", ""),
            ("POST", ["v1", "auth", "logout"]) => ("logout", ""),
            ("GET", ["v1", "me"]) => ("me", ""),
            ("DELETE", ["v1", "me"]) => ("delete", ""),
            ("POST", ["v1", "agreements"]) => ("agree", ""),
            ("PUT", ["v1", "interviews", id]) => ("open", *id),
            ("POST", ["v1", "interviews", id, "messages"]) => ("messages", *id),
            ("POST", ["v1", "interviews", id, "end"]) => ("end", *id),
            // Claude itself, for what is compared with it.
            ("POST", ["v1", "messages"]) => ("direct", ""),
            _ => ("other", ""),
        };
        let body: Value = serde_json::from_slice(body).unwrap_or_default();
        let bearer = head.get("authorization").and_then(|a| a.strip_prefix("Bearer ")).map(String::from);
        let plan = {
            let mut w = self.world.lock().unwrap();
            w.asked.push(Asked { what, id: id.into(), body: body.clone(), head, bearer: bearer.clone(), line, at: Instant::now() });
            w.next.get_mut(what).and_then(VecDeque::pop_front).or_else(|| w.always.get(what).cloned()).unwrap_or(Plan::Pass)
        };
        match plan {
            Plan::Say(status, code, wait) => {
                let more = wait.map(|n| format!("retry-after: {n}\r\n")).unwrap_or_default();
                return Ok(reply(c, status, &more, &json!({"error": {"code": code, "message": "說明"}}).to_string())?);
            }
            Plan::Drop => {
                c.shutdown(std::net::Shutdown::Both)?;
                anyhow::bail!("dropped");
            }
            Plan::Never => {
                gone(c, Duration::from_secs(120));
                anyhow::bail!("never");
            }
            Plan::Late(d) => std::thread::sleep(d),
            Plan::Held(ref go) => {
                while !go.load(SeqCst) {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
            Plan::Pass | Plan::Lose => {}
        }
        let lose = matches!(plan, Plan::Lose);
        if what == "messages" && !lose {
            return match self.allow(id, bearer.as_deref(), &body) {
                Ok(()) => self.stream(c, id),
                Err((status, code)) => Ok(reply(c, status, "", &json!({"error": {"code": code, "message": "說明"}}).to_string())?),
            };
        }
        if what == "direct" {
            // The call without words (`pace`).
            if body["max_tokens"] == 0 {
                let said = json!({"type": "message", "content": [], "stop_reason": "max_tokens", "usage": {"input_tokens": 0, "output_tokens": 0}});
                return Ok(reply(c, 200, "", &said.to_string())?);
            }
            return self.stream(c, id);
        }
        let r = self.act(what, id, &url, &body, bearer.as_deref());
        if lose {
            c.shutdown(std::net::Shutdown::Both)?;
            anyhow::bail!("lost");
        }
        match r {
            Ok((302, to)) => reply(c, 302, &format!("location: {}\r\n", to.as_str().unwrap()), "")?,
            Ok((204, _)) => c.write_all(b"HTTP/1.1 204 X\r\n\r\n")?,
            Ok((status, v)) => reply(c, status, "", &v.to_string())?,
            Err((status, code)) => reply(c, status, "", &json!({"error": {"code": code, "message": "說明"}}).to_string())?,
        }
        Ok(())
    }

    fn who(&self, w: &World, bearer: Option<&str>) -> Result<(), Fail> {
        let good = bearer.and_then(|b| w.access.get(b)).is_some_and(|until| self.now() < *until);
        if good { Ok(()) } else { Err(OUT) }
    }

    fn credentials(&self, w: &mut World) -> Value {
        let n = self.count.fetch_add(1, SeqCst);
        let (access, refresh, until) = (format!("access-fake-{n:04}-abcdefghijklmnop"), format!("refresh-fake-{n:04}-abcdefghijklmnop"), self.now() + 15 * 60_000);
        w.access.insert(access.clone(), until);
        w.refresh.insert(refresh.clone());
        json!({"access": access, "access_expires_at": until, "refresh": refresh})
    }

    fn act(&self, what: &str, id: &str, url: &str, body: &Value, bearer: Option<&str>) -> Result<(u16, Value), Fail> {
        let mut w = self.world.lock().unwrap();
        let w = &mut *w;
        match what {
            "start" => {
                let word = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
                let (challenge, state) = (param(url, "challenge").ok_or(BAD)?, param(url, "state").ok_or(BAD)?);
                let port: u16 = param(url, "port").and_then(|p| p.parse().ok()).ok_or(BAD)?;
                if challenge.len() != 43 || !word(&challenge) || !(16..=128).contains(&state.len()) || !word(&state) || port < 1024 {
                    return Err(BAD);
                }
                let code = format!("code-fake-{}", self.count.fetch_add(1, SeqCst));
                w.codes.insert(code.clone(), challenge);
                Ok((302, format!("http://127.0.0.1:{port}/?code={code}&state={state}").into()))
            }
            "token" => {
                let challenge = body["code"].as_str().and_then(|c| w.codes.remove(c)).ok_or(BAD)?;
                if body["verifier"].as_str().map(s256) != Some(challenge) {
                    return Err(BAD);
                }
                Ok((200, self.credentials(w)))
            }
            "refresh" => {
                let old = body["refresh"].as_str().ok_or(BAD)?;
                if w.void.contains(old) {
                    // Used twice: this device is out.
                    w.refresh.clear();
                    w.access.clear();
                }
                if !w.refresh.remove(old) {
                    return Err(OUT);
                }
                w.void.insert(old.into());
                Ok((200, self.credentials(w)))
            }
            "other" => Err((404, "not_found")),
            _ => {
                self.who(w, bearer)?;
                self.known(w, what, id, body)
            }
        }
    }

    /// For who is signed in.
    fn known(&self, w: &mut World, what: &str, id: &str, body: &Value) -> Result<(u16, Value), Fail> {
        match what {
            "logout" | "delete" => {
                if what == "delete" && body["confirm"] != "me@example.com" {
                    return Err(BAD);
                }
                w.access.clear();
                w.refresh.clear();
                if what == "delete" {
                    w.told.clear();
                }
                Ok((204, Value::Null))
            }
            "agree" => {
                let known = w.versions.as_ref().ok_or((404, "not_found"))?;
                let word = |k: &str| body[k].as_str().filter(|v| v.len() == 43 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))).map(String::from).ok_or(BAD);
                let both = [word("privacy")?, word("terms")?];
                if body.as_object().is_none_or(|o| o.len() != 2) || (0..2).any(|i| !known.iter().any(|k| k[i] == both[i])) {
                    return Err(BAD);
                }
                if !w.told.contains(&both) {
                    w.told.push(both);
                }
                Ok((204, Value::Null))
            }
            "me" => Ok((200, json!({"id": "user-1", "email": "me@example.com", "interviews_left": w.left}))),
            "open" => {
                let kind = body["kind"].as_str().filter(|k| ["interview", "practice", "prep"].contains(k)).ok_or(BAD)?;
                let now = self.now();
                if !is_uuid(id) {
                    return Err(BAD);
                }
                if let Some(s) = w.sittings.get(id) {
                    if s.kind != kind || s.ended || now >= s.until {
                        return Err((409, "conflict"));
                    }
                    return Ok((200, json!({"id": id, "kind": kind, "state": "open", "charged": s.charged})));
                }
                if w.versions.as_ref().and_then(|v| v.last()).is_some_and(|v| !w.told.contains(v)) {
                    return Err((403, "agreement_required"));
                }
                let open = |prep: bool| w.sittings.values().filter(|s| !s.ended && now < s.until && (s.kind == "prep") == prep).count();
                let unpaid = w.sittings.values().filter(|s| s.kind == "interview" && !s.ended && now < s.until && !s.charged).count();
                if kind == "interview" && w.left - (unpaid as i64) < 1 {
                    return Err((402, "no_interviews_left"));
                }
                if open(kind == "prep") >= 2 {
                    return Err((409, "conflict"));
                }
                let most = match kind {
                    "interview" => 20,
                    "practice" => 3,
                    _ => 10,
                };
                let n = w.opened.entry(kind.into()).or_default();
                if *n >= most {
                    return Err((429, "daily_limit"));
                }
                *n += 1;
                w.sittings.insert(id.into(), Sitting { kind: kind.into(), until: now + 4 * 3600_000, ended: false, charged: false });
                Ok((200, json!({"id": id, "kind": kind, "state": "open", "charged": false})))
            }
            "end" => {
                let s = w.sittings.get_mut(id).ok_or((404, "not_found"))?;
                s.ended = true;
                Ok((200, json!({"id": id, "state": "ended", "charged": s.charged})))
            }
            _ => Err((404, "not_found")),
        }
    }

    /// Whether this body may go to Claude.
    fn allow(&self, id: &str, bearer: Option<&str>, body: &Value) -> Result<(), Fail> {
        let w = self.world.lock().unwrap();
        self.who(&w, bearer)?;
        let s = w.sittings.get(id).ok_or((404, "not_found"))?;
        if s.ended || self.now() >= s.until {
            return Err((409, "conflict"));
        }
        const FIELDS: [&str; 7] = ["model", "max_tokens", "system", "messages", "stream", "thinking", "output_config"];
        let most = if s.kind == "prep" { 16_000 } else { 4096 };
        let good = body.as_object().is_some_and(|o| o.keys().all(|k| FIELDS.contains(&k.as_str())))
            && body["stream"] == true
            && ["claude-sonnet-5-6", "claude-haiku-5-5"].iter().any(|m| body["model"] == *m)
            && body["max_tokens"].as_u64().is_some_and(|n| (1..=most).contains(&n))
            && body["messages"].is_array()
            && !body.to_string().contains("\"ttl\"");
        if good { Ok(()) } else { Err(BAD) }
    }

    fn stream(&self, c: &mut TcpStream, id: &str) -> Result<()> {
        let pieces = {
            let mut w = self.world.lock().unwrap();
            if w.says.len() > 1 { w.says.pop_front() } else { w.says.front().cloned() }
        };
        let pieces = pieces.unwrap_or_else(|| vec![(0, events("Q: 幻覺\n- [1] 準確率 92%").into_bytes())]);
        c.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream; charset=utf-8\r\ncache-control: no-store\r\ntransfer-encoding: chunked\r\n\r\n")?;
        let count = pieces.len();
        for (i, (ms, piece)) in pieces.into_iter().enumerate() {
            if gone(c, Duration::from_millis(ms)) {
                self.world.lock().unwrap().hung_up.push(Instant::now());
                anyhow::bail!("hung up");
            }
            if String::from_utf8_lossy(&piece).contains("text_delta") {
                let mut w = self.world.lock().unwrap();
                let first = w.sittings.get_mut(id).is_some_and(|s| s.kind == "interview" && !std::mem::replace(&mut s.charged, true));
                w.left -= first as i64;
            }
            let mut out = format!("{:x}\r\n", piece.len()).into_bytes();
            out.extend(piece);
            out.extend(b"\r\n");
            if i + 1 == count {
                out.extend(b"0\r\n\r\n");
            }
            c.write_all(&out)?;
        }
        Ok(())
    }
}

#[test]
fn the_stand_in_counts_as_rfc_7636_does() {
    assert_eq!(s256("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
}
