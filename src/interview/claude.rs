//! Claude's Messages API, streamed, over macOS's own networking; and the API
//! key, which is only ever in the login keychain.
//!
//! Why a call failed goes to the window, so a [`Trouble`] says one of these, a key
//! for `i18n`, and never the API's own words, a status number or the system's:
//!
//! ```text
//! Claude is busy. Try again in a moment.
//! Claude 現在忙線，請稍後再試。
//! The Claude account's credit or limit is used up. Look in Claude Console.
//! Claude 帳戶的額度用完了，請到 Claude Console 查看。
//! Claude doesn't take this API key. Save another one.
//! 這把 API 金鑰不能用，請換一把再儲存。
//! There is no connection to Claude. Check the network and try again.
//! 連不上 Claude，請檢查網路後再試。
//! Claude couldn't do this. Try again later.
//! Claude 沒辦法處理這一次，請稍後再試。
//! ```
//!
//! - Busy: 429 and 5xx, and an "error" in the stream. The account: 402, whatever
//!   has the code "enforced_spend_limit_reached", and a 400 that speaks of "credit
//!   balance" or "usage limits". The key: 401 and 403. The connection: every error
//!   of the network, and an answer that breaks off. The last one is for the rest.
//! - Whether it may be tried again (`Later`) or not (`Never`) is as before.
//! - The status may go to the log for whoever looks for a mistake, without the
//!   API's words: they may repeat what was sent.
//! - Whoever shows it translates it: also `Ai::Failed` and `Ai::Stopped`.
//!
//! What goes to the service instead (see `service`) goes this way too, with the
//! account's credentials in place of the key: [`Client::fetch`], and
//! [`Client::ask`] for Claude's events, which are read by the same code. Why that
//! failed is one of `service`'s own.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::*;
use serde_json::Value;

use super::account::Secret;
use super::budget::Usage;
use super::service;
use crate::notice::{self, Stop};

/// This build asks Claude itself. One for the service has none of what only that
/// needs: see `service`.
pub const DIRECT: bool = option_env!("OPENWHY_API").is_none();

/// What a `Trouble` says.
const BUSY: &str = "Claude is busy. Try again in a moment.";
const ACCOUNT: &str = "The Claude account's credit or limit is used up. Look in Claude Console.";
const THE_KEY: &str = "Claude doesn't take this API key. Save another one.";
const NO_CONNECTION: &str = "There is no connection to Claude. Check the network and try again.";
const OTHER: &str = "Claude couldn't do this. Try again later.";

/// Why a call failed, and what that means for the next one.
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// Try again after this long.
    Later(Duration, String),
    /// It won't work until the person changes something.
    Never(String),
}

pub enum Out {
    Text(String),
    /// All of it arrived; the reason it stopped.
    Done(String),
    Failed(Trouble),
}

enum Raw {
    Bytes(u16, Vec<u8>),
    /// Status, seconds to wait, and the network's error (code, words).
    End(u16, Option<u64>, Option<(isize, String)>),
    /// It never went: see `Call::failed`.
    Never(Trouble),
}

type Calls = Arc<Mutex<HashMap<usize, Sender<Raw>>>>;

struct Ivars {
    calls: Calls,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "OpenWhyClaudeCalls"]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl NSURLSessionDelegate for Delegate {}

    unsafe impl NSURLSessionTaskDelegate for Delegate {
        /// The key goes to no other address, nor do the credentials.
        #[unsafe(method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:))]
        unsafe fn redirect(&self, _s: &NSURLSession, _t: &NSURLSessionTask, _r: &NSHTTPURLResponse, _n: &NSURLRequest, answer: &block2::DynBlock<dyn Fn(*mut NSURLRequest)>) {
            answer.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        unsafe fn complete(&self, _s: &NSURLSession, task: &NSURLSessionTask, error: Option<&NSError>) {
            let (status, wait) = response(task);
            let error = error.map(|e| (e.code(), e.localizedDescription().to_string()));
            if let Some(to) = self.ivars().calls.lock().unwrap().remove(&task.taskIdentifier()) {
                let _ = to.send(Raw::End(status, wait, error));
            }
        }
    }

    unsafe impl NSURLSessionDataDelegate for Delegate {
        #[unsafe(method(URLSession:dataTask:didReceiveData:))]
        unsafe fn data(&self, _s: &NSURLSession, task: &NSURLSessionDataTask, data: &NSData) {
            if let Some(to) = self.ivars().calls.lock().unwrap().get(&task.taskIdentifier()) {
                let _ = to.send(Raw::Bytes(response(task).0, data.to_vec()));
            }
        }
    }
);

fn response(task: &NSURLSessionTask) -> (u16, Option<u64>) {
    let Some(r) = task.response().and_then(|r| r.downcast::<NSHTTPURLResponse>().ok()) else { return (0, None) };
    let wait = r.valueForHTTPHeaderField(&NSString::from_str("retry-after")).and_then(|v| v.to_string().parse().ok());
    (r.statusCode() as u16, wait)
}

/// Keeps the connection open between calls.
pub struct Client {
    session: Retained<NSURLSession>,
    calls: Calls,
    url: Retained<NSURL>,
    key: String,
}

impl Client {
    /// `patience`: how long a whole answer may take.
    pub fn new(url: &str, key: String, patience: Duration) -> Result<Client> {
        let url = NSURL::URLWithString(&NSString::from_str(url)).context("not an address")?;
        let calls = Calls::default();
        let conf = NSURLSessionConfiguration::ephemeralSessionConfiguration();
        // Without anything at all for half of it, nothing more will come.
        conf.setTimeoutIntervalForRequest((patience.as_secs_f64() / 2.0).min(60.0));
        conf.setTimeoutIntervalForResource(patience.as_secs_f64());
        conf.setURLCache(None);
        conf.setHTTPCookieStorage(None);
        let d = Delegate::alloc().set_ivars(Ivars { calls: calls.clone() });
        // SAFETY: plain calls; the session keeps the delegate until it is
        // invalidated, and calls it on a queue of its own.
        let session = unsafe {
            let d: Retained<Delegate> = msg_send![super(d), init];
            NSURLSession::sessionWithConfiguration_delegate_delegateQueue(&conf, Some(ProtocolObject::from_ref(&*d)), None)
        };
        Ok(Client { session, calls, url, key })
    }

    pub fn send(&self, body: &Value) -> Call {
        let r = NSMutableURLRequest::requestWithURL(&self.url);
        r.setHTTPMethod(&NSString::from_str("POST"));
        r.setHTTPBody(Some(&NSData::with_bytes(body.to_string().as_bytes())));
        if DIRECT {
            for (k, v) in [("content-type", "application/json"), ("anthropic-version", "2026-10-21"), ("x-api-key", self.key.as_str())] {
                r.setValue_forHTTPHeaderField(Some(&NSString::from_str(v)), &NSString::from_str(k));
            }
        }
        let (task, rx) = match self.begin(&r) {
            Ok(begun) => begun,
            Err(why) => return Call::failed(Some(Trouble::Never(why.text().into()))),
        };
        Call { task: Some(task), rx, buf: vec![], streamed: body["stream"] == true, usage: None, reached: false, stop: None, far: None, over: false }
    }

    /// Everything that goes to Claude or the service begins here, if it may: see `notice`.
    fn begin(&self, r: &NSURLRequest) -> Result<(Retained<NSURLSessionDataTask>, Receiver<Raw>), Stop> {
        let words = |s: Option<Retained<NSString>>| s.map(|s| s.to_string()).unwrap_or_default();
        let (base, url) = (words(self.url.absoluteString()), words(r.URL().and_then(|u| u.absoluteString())));
        let path = url.strip_prefix(&base).filter(|p| p.starts_with('/')).unwrap_or(&url);
        notice::may_go(&words(r.HTTPMethod()), path)?;
        let task = self.session.dataTaskWithRequest(r);
        let (tx, rx) = channel();
        self.calls.lock().unwrap().insert(task.taskIdentifier(), tx);
        task.resume();
        Ok((task, rx))
    }

    /// For the service. `idle`: how long nothing at all may come.
    fn request(&self, method: &str, path: &str, access: Option<&Secret>, body: Option<&Value>, idle: Duration) -> Retained<NSMutableURLRequest> {
        let base = self.url.absoluteString().map(|u| u.to_string()).unwrap_or_default();
        let url = NSURL::URLWithString(&NSString::from_str(&(base + path))).expect("an address");
        let r = NSMutableURLRequest::requestWithURL(&url);
        r.setHTTPMethod(&NSString::from_str(method));
        r.setTimeoutInterval(idle.as_secs_f64());
        if let Some(b) = body {
            r.setHTTPBody(Some(&NSData::with_bytes(b.to_string().as_bytes())));
            r.setValue_forHTTPHeaderField(Some(&NSString::from_str("application/json")), &NSString::from_str("content-type"));
        }
        if let Some(a) = access {
            bear(&r, a);
        }
        r
    }

    /// Asks the service, whose answer comes in one piece. Setting `stop` hangs up.
    pub fn fetch(&self, method: &str, path: &str, access: Option<&Secret>, body: Option<&Value>, patience: Duration, stop: &dyn Fn() -> bool) -> Result<Reply, Lost> {
        objc2::rc::autoreleasepool(|_| {
            let (task, rx) = self.begin(&self.request(method, path, access, body, patience)).map_err(Lost::Notice)?;
            let (end, mut all) = (Instant::now() + patience, vec![]);
            let r = loop {
                match rx.recv_timeout(Duration::from_millis(10)) {
                    Ok(Raw::Bytes(_, b)) => all.extend(b),
                    Ok(Raw::End(status, wait, None)) => return Ok(Reply { status, wait, body: all }),
                    Ok(Raw::End(status, _, Some((code, words)))) => {
                        eprintln!("rec: interview: no connection to the service: {words} ({code})");
                        // Without a byte of it gone, nobody has seen it.
                        let went = status != 0 || !UNSENT.contains(&code) && task.countOfBytesSent() > 0;
                        break if went { Lost::Maybe } else { Lost::Unsent };
                    }
                    _ if stop() => break Lost::Stopped,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) if Instant::now() < end => {}
                    _ => break if task.countOfBytesSent() > 0 { Lost::Maybe } else { Lost::Unsent },
                }
            };
            task.cancel();
            Err(r)
        })
    }

    /// Asks Claude through the service. `renew` is for a 401: then it goes once
    /// more with what that brings, and `refused` hears of it if that is no good either.
    pub fn ask(self: &Arc<Client>, path: &str, access: &Secret, body: &Value, patience: Duration, renew: Renew, refused: Refused) -> Call {
        // As with Claude directly: see `new`.
        let request = self.request("POST", path, Some(access), Some(body), Duration::from_secs_f64((patience.as_secs_f64() / 2.0).min(60.0)));
        let (task, rx) = match self.begin(&request) {
            Ok(begun) => begun,
            Err(why) => return Call::failed(Some(service::Trouble::Notice(why).in_a_call())),
        };
        let far = Far { client: self.clone(), request, renew: Some(renew), coming: None, refused: Some(refused), newer: None, until: Instant::now() + patience };
        Call { task: Some(task), rx, buf: vec![], streamed: true, usage: None, reached: false, stop: None, far: Some(far), over: false }
    }
}

fn bear(r: &NSMutableURLRequest, access: &Secret) {
    r.setValue_forHTTPHeaderField(Some(&NSString::from_str(&format!("Bearer {}", access.open()))), &NSString::from_str("authorization"));
}

/// Not connected, no such host, can't connect: never sent.
const UNSENT: [isize; 3] = [-1009, -1003, -1004];

/// What the service said.
pub struct Reply {
    pub status: u16,
    /// Seconds.
    pub wait: Option<u64>,
    pub body: Vec<u8>,
}

/// Why it said nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lost {
    /// It never got there.
    Unsent,
    /// It may have.
    Maybe,
    Stopped,
    /// It may not go: see `notice`.
    Notice(Stop),
}

/// Begins to get newer credentials, on a thread of its own.
pub type Renew = Box<dyn FnOnce() -> Receiver<Result<Secret, service::Trouble>>>;

/// These newer ones got a 401, too. Doesn't take long.
pub type Refused = Box<dyn FnOnce(Secret)>;

/// What a call through the service has besides.
struct Far {
    client: Arc<Client>,
    request: Retained<NSMutableURLRequest>,
    /// Gone once it was used.
    renew: Option<Renew>,
    coming: Option<Receiver<Result<Secret, service::Trouble>>>,
    refused: Option<Refused>,
    /// It went once more, with these.
    newer: Option<Secret>,
    until: Instant,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.session.invalidateAndCancel();
    }
}

/// A call under way. Dropping it cancels it.
pub struct Call {
    /// None if it never went.
    task: Option<Retained<NSURLSessionDataTask>>,
    rx: Receiver<Raw>,
    buf: Vec<u8>,
    /// It comes bit by bit, and not all at once in the end.
    streamed: bool,
    /// As far as the API has said.
    pub usage: Option<Usage>,
    /// It may have reached the API, so it may cost something.
    pub reached: bool,
    stop: Option<String>,
    /// Through the service.
    far: Option<Far>,
    /// The service says that the session is over, or knows none.
    pub over: bool,
}

impl Drop for Call {
    fn drop(&mut self) {
        if let Some(t) = &self.task {
            t.cancel();
        }
    }
}

impl Call {
    /// One that never went, and why: that is the first and the last it says. It
    /// says nothing if nobody waits for it any more.
    pub fn failed(why: Option<Trouble>) -> Call {
        let (tx, rx) = channel();
        if let Some(why) = why {
            let _ = tx.send(Raw::Never(why));
        }
        Call { task: None, rx, buf: vec![], streamed: true, usage: None, reached: false, stop: None, far: None, over: false }
    }

    /// What arrived since the last time.
    pub fn poll(&mut self) -> Vec<Out> {
        let mut out = vec![];
        if let Some(t) = self.go_again() {
            return vec![Out::Failed(t.in_a_call())];
        }
        while let Ok(raw) = self.rx.try_recv() {
            match raw {
                Raw::Never(why) => out.push(Out::Failed(why)),
                Raw::End(401, ..) if self.far.as_ref().is_some_and(|f| f.renew.is_some()) => {
                    let f = self.far.as_mut().unwrap();
                    f.coming = f.renew.take().map(|r| r());
                    self.buf.clear();
                }
                Raw::End(status, wait, error) if self.far.is_some() => {
                    self.over = matches!(status, 404 | 409);
                    if status == 401
                        && let Some(f) = &mut self.far
                        && let (Some(refused), Some(newer)) = (f.refused.take(), f.newer.take())
                    {
                        refused(newer);
                    }
                    let t = match error {
                        Some((code, words)) => {
                            eprintln!("rec: interview: no connection to the service: {words} ({code})");
                            service::Trouble::NoConnection
                        }
                        // It broke off.
                        None if status == 200 => service::Trouble::NoConnection,
                        None => service::Trouble::said(&Reply { status, wait, body: std::mem::take(&mut self.buf) }),
                    };
                    out.push(Out::Failed(t.in_a_call()));
                }
                Raw::Bytes(200, b) => {
                    self.reached = true;
                    self.buf.extend(b);
                    while self.streamed
                        && let Some(n) = self.buf.iter().position(|b| *b == b'\n')
                    {
                        let line: Vec<u8> = self.buf.drain(..=n).collect();
                        if let Some(o) = self.line(&String::from_utf8_lossy(&line)) {
                            let last = matches!(o, Out::Done(_) | Out::Failed(_));
                            out.push(o);
                            if last {
                                return out;
                            }
                        }
                    }
                }
                // The body of an error.
                Raw::Bytes(_, b) => self.buf.extend(b),
                Raw::End(200, _, None) if !self.streamed => out.push(self.whole()),
                Raw::End(200, _, None) => out.push(Out::Failed(later(NO_CONNECTION))),
                Raw::End(status, wait, None) => out.push(Out::Failed(refused(status, wait, &self.buf))),
                Raw::End(status, _, Some((code, words))) => {
                    eprintln!("rec: interview: no connection to Claude: {words} ({code})");
                    self.reached = status != 0 || !UNSENT.contains(&code);
                    out.push(Out::Failed(later(NO_CONNECTION)));
                }
            }
        }
        out
    }

    /// Through the service: once more if newer credentials are here. Returns why
    /// it won't, or that it took too long.
    fn go_again(&mut self) -> Option<service::Trouble> {
        let f = self.far.as_mut()?;
        if Instant::now() >= f.until {
            if let Some(t) = &self.task {
                t.cancel();
            }
            return Some(service::Trouble::NoConnection);
        }
        match f.coming.as_ref()?.try_recv().ok()? {
            Ok(access) => {
                f.coming = None;
                bear(&f.request, &access);
                f.newer = Some(access);
                match f.client.begin(&f.request) {
                    Ok((task, rx)) => (self.task, self.rx) = (Some(task), rx),
                    Err(why) => return Some(service::Trouble::Notice(why)),
                }
                None
            }
            Err(t) => Some(t),
        }
    }

    /// An answer that wasn't streamed. Its text is of no use to anybody yet.
    fn whole(&mut self) -> Out {
        let v: Value = serde_json::from_slice(&self.buf).unwrap_or_default();
        if v["type"] != "message" {
            return Out::Failed(later(NO_CONNECTION));
        }
        self.count(&v["usage"]);
        Out::Done(v["stop_reason"].as_str().unwrap_or_default().into())
    }

    /// A line of the event stream; "event:" lines say nothing more.
    fn line(&mut self, line: &str) -> Option<Out> {
        let v: Value = serde_json::from_str(line.strip_prefix("data:")?.trim()).ok()?;
        match v["type"].as_str()? {
            "message_start" => self.count(&v["message"]["usage"]),
            "content_block_delta" if v["delta"]["type"] == "text_delta" => return Some(Out::Text(v["delta"]["text"].as_str()?.into())),
            "message_delta" => {
                self.count(&v["usage"]);
                self.stop = v["delta"]["stop_reason"].as_str().map(Into::into);
            }
            "message_stop" => return Some(Out::Done(self.stop.take().unwrap_or_default())),
            "error" if self.far.is_some() => return Some(Out::Failed(service::Trouble::AiFailed.in_a_call())),
            "error" => return Some(Out::Failed(later(BUSY))),
            _ => {}
        }
        None
    }

    /// The counts are totals so far; a field that is missing hasn't changed.
    fn count(&mut self, v: &Value) {
        let u = self.usage.get_or_insert_default();
        for (k, to) in [
            ("input_tokens", &mut u.input),
            ("cache_creation_input_tokens", &mut u.cache_write),
            ("cache_read_input_tokens", &mut u.cache_read),
            ("output_tokens", &mut u.output),
        ] {
            if let Some(n) = v[k].as_u64() {
                *to = n;
            }
        }
    }
}

fn later(why: &str) -> Trouble {
    Trouble::Later(Duration::from_secs(1), why.into())
}

fn refused(status: u16, wait: Option<u64>, body: &[u8]) -> Trouble {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    let e = &v["error"];
    // Not its words: they may repeat what was sent.
    eprintln!("rec: interview: Claude refused ({status})");
    let spent = e["details"]["error_code"] == "enforced_spend_limit_reached";
    let words = e["message"].as_str().unwrap_or("").to_lowercase();
    let why = match status {
        _ if spent || status == 402 => ACCOUNT,
        400 if words.contains("credit balance") || words.contains("usage limits") => ACCOUNT,
        401 | 403 => THE_KEY,
        429 | 500.. => BUSY,
        _ => OTHER,
    }
    .to_string();
    match status {
        429 | 500.. if !spent => Trouble::Later(Duration::from_secs(wait.unwrap_or(2).clamp(1, 300)), why),
        _ => Trouble::Never(why),
    }
}

// The Security framework's keychain items, as far as they are needed here.
#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecClass: &'static NSString;
    static kSecClassGenericPassword: &'static NSString;
    static kSecAttrService: &'static NSString;
    static kSecAttrAccount: &'static NSString;
    static kSecValueData: &'static NSString;
    static kSecReturnData: &'static NSString;
    fn SecItemAdd(attributes: &NSDictionary<NSString, AnyObject>, result: *mut *mut c_void) -> i32;
    fn SecItemCopyMatching(query: &NSDictionary<NSString, AnyObject>, result: *mut *mut c_void) -> i32;
    fn SecItemUpdate(query: &NSDictionary<NSString, AnyObject>, to: &NSDictionary<NSString, AnyObject>) -> i32;
    fn SecItemDelete(query: &NSDictionary<NSString, AnyObject>) -> i32;
}

/// An entry of the login keychain.
#[derive(Clone, Copy)]
pub struct Key(pub &'static str);

pub const KEY: Key = Key("OpenWhy Claude API key");

const NOT_FOUND: i32 = -25300;

/// Of the test that writes an entry of its own.
#[cfg(test)]
const SELF_TEST: Key = Key("OpenWhy self-test");

impl Key {
    /// Every way to the keychain begins here. In a test, the person's own key
    /// would open a window that waits for them: then the tests end at once,
    /// also on another thread, where a panic would go unseen.
    fn query(self) -> Retained<NSMutableDictionary<NSString, AnyObject>> {
        #[cfg(test)]
        if self.0 != SELF_TEST.0 {
            eprintln!("a test asked the keychain for \"{}\"", self.0);
            std::process::exit(101);
        }
        let d = NSMutableDictionary::new();
        // SAFETY: constants of the framework.
        unsafe {
            set(&d, kSecClass, kSecClassGenericPassword);
            set(&d, kSecAttrService, &NSString::from_str(self.0));
            set(&d, kSecAttrAccount, &NSString::from_str("claude"));
        }
        d
    }

    /// Without reading it, so macOS doesn't ask.
    pub fn exists(self) -> bool {
        // SAFETY: a query for no data; nothing is returned to release.
        unsafe { SecItemCopyMatching(&self.query(), std::ptr::null_mut()) == 0 }
    }

    /// macOS may ask the person, for as long as they take; so not for a script.
    pub fn read(self) -> Result<Option<String>> {
        if crate::app::scripted() {
            bail!("a script's window doesn't read the keychain");
        }
        let q = self.query();
        let mut data = std::ptr::null_mut();
        // SAFETY: the result is a CFData that is ours to release, which is an
        // NSData too.
        let data = unsafe {
            set(&q, kSecReturnData, &NSNumber::new_bool(true));
            match SecItemCopyMatching(&q, &mut data) {
                NOT_FOUND => return Ok(None),
                0 => Retained::from_raw(data.cast::<NSData>()).context("no data")?,
                e => bail!("the keychain refused ({e})"),
            }
        };
        Ok(Some(String::from_utf8(data.to_vec()).ok().context("the key isn't text")?))
    }

    pub fn save(self, key: &str) -> Result<()> {
        let value = NSMutableDictionary::new();
        let q = self.query();
        // SAFETY: plain calls; no results are asked for.
        let e = unsafe {
            set(&value, kSecValueData, &NSData::with_bytes(key.as_bytes()));
            match SecItemUpdate(&q, &value) {
                NOT_FOUND => {
                    set(&q, kSecValueData, &NSData::with_bytes(key.as_bytes()));
                    SecItemAdd(&q, std::ptr::null_mut())
                }
                e => e,
            }
        };
        if e != 0 {
            bail!("the keychain refused ({e})");
        }
        Ok(())
    }

    pub fn remove(self) -> Result<()> {
        // SAFETY: a plain call.
        match unsafe { SecItemDelete(&self.query()) } {
            0 | NOT_FOUND => Ok(()),
            e => bail!("the keychain refused ({e})"),
        }
    }
}

fn set(d: &NSMutableDictionary<NSString, AnyObject>, key: &NSString, value: &AnyObject) {
    // SAFETY: the key is a string, which can be copied.
    unsafe { d.setObject_forKey(value, ProtocolObject::from_ref(key)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_stops_it_for_good_and_what_doesnt() {
        let body = |t: &str| format!(r#"{{"type":"error","error":{t}}}"#).into_bytes();
        for (status, b, good) in [
            (429, body(r#"{"message":"slow down"}"#), false),
            (529, body(r#"{"message":"Overloaded"}"#), false),
            (500, vec![], false),
            (429, body(r#"{"message":"You have reached","details":{"error_code":"enforced_spend_limit_reached"}}"#), true),
            (400, body(r#"{"message":"You have reached your specified API usage limits"}"#), true),
            (401, body(r#"{"message":"invalid x-api-key"}"#), true),
            (302, vec![], true),
        ] {
            assert_eq!(matches!(refused(status, None, &b), Trouble::Never(_)), good, "{status}");
        }
        assert!(matches!(refused(429, Some(7), b"{}"), Trouble::Later(d, _) if d == Duration::from_secs(7)));
    }

    /// The words of the contract at the top: the key, and the Chinese below it.
    fn words() -> Vec<(&'static str, &'static str)> {
        let head = include_str!("claude.rs").split("use std::").next().unwrap();
        let block = head.split("//! ```text\n").nth(1).unwrap().split("//! ```").next().unwrap();
        let lines: Vec<&str> = block.lines().map(|l| l.trim_start_matches("//!").trim()).collect();
        assert_eq!(lines.len(), 10);
        lines.chunks(2).map(|c| (c[0], c[1])).collect()
    }

    #[test]
    fn why_it_failed_is_said_in_plain_words() {
        let all = words();
        for (en, zh) in &all {
            assert_eq!(crate::i18n::translate(true, en), *zh);
        }
        let [busy, account, key, _, other] = [0, 1, 2, 3, 4].map(|i| all[i].0);
        let body = |t: &str| format!(r#"{{"type":"error","error":{t}}}"#).into_bytes();
        for (status, b, says) in [
            (429, body(r#"{"message":"slow down"}"#), busy),
            (529, body(r#"{"message":"Overloaded"}"#), busy),
            (529, vec![], busy),
            (500, b"<html>".to_vec(), busy),
            (503, vec![], busy),
            (429, body(r#"{"message":"You have reached","details":{"error_code":"enforced_spend_limit_reached"}}"#), account),
            (400, body(r#"{"message":"You have reached your specified API usage limits"}"#), account),
            (400, body(r#"{"message":"Your credit balance is too low to access the API"}"#), account),
            (402, vec![], account),
            (401, body(r#"{"message":"invalid x-api-key"}"#), key),
            (403, body(r#"{"message":"not allowed"}"#), key),
            (400, body(r#"{"message":"messages: text is empty"}"#), other),
            (413, vec![], other),
            (302, vec![], other),
        ] {
            let (Trouble::Later(_, why) | Trouble::Never(why)) = refused(status, None, &b);
            assert_eq!(why, says, "{status}");
        }
    }

    /// Only for the test below, in a process of its own.
    #[test]
    #[ignore = "ends the process"]
    fn asks_for_the_real_key() {
        match std::env::var("OPENWHY_ASK_THE_KEYCHAIN").as_deref() {
            Ok("exists") => drop(KEY.exists()),
            Ok("read") => drop(std::thread::spawn(|| KEY.read()).join()),
            Ok("save") => drop(KEY.save("x")),
            Ok("remove") => drop(KEY.remove()),
            _ => {}
        }
    }

    #[test]
    fn no_test_gets_to_the_keychain() {
        for how in ["exists", "read", "save", "remove"] {
            let out = std::process::Command::new(std::env::current_exe().unwrap()).args(["--ignored", "--exact", "--nocapture", "interview::claude::tests::asks_for_the_real_key"]).env("OPENWHY_ASK_THE_KEYCHAIN", how).output().unwrap();
            assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("asked the keychain"), "{how}");
        }
        // Nobody else calls it by its own functions.
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut dirs = vec![src];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|e| e == "rs") && !p.ends_with("interview/claude.rs") {
                    let text = std::fs::read_to_string(&p).unwrap();
                    assert!(!["SecItem", "SecKeychain", "security_framework", "find-generic-password"].iter().any(|w| text.contains(w)), "{p:?}");
                }
            }
        }
    }

    /// In an entry of its own.
    #[test]
    #[ignore = "writes to the login keychain"]
    fn the_key_is_kept_in_the_keychain() {
        let k = SELF_TEST;
        k.remove().unwrap();
        assert!(!k.exists());
        assert_eq!(k.read().unwrap(), None);
        for v in ["one", "two"] {
            k.save(v).unwrap();
            assert!(k.exists());
            assert_eq!(k.read().unwrap().as_deref(), Some(v));
        }
        k.remove().unwrap();
        assert!(!k.exists());
    }
}
