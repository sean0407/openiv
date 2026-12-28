//! Claude's Messages API, streamed, over macOS's own networking; and the API
//! key, which is only ever in the login keychain.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::*;
use serde_json::Value;

use super::budget::Usage;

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
}

type Calls = Arc<Mutex<HashMap<usize, Sender<Raw>>>>;

struct Ivars {
    calls: Calls,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "OpenIVClaudeCalls"]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl NSURLSessionDelegate for Delegate {}

    unsafe impl NSURLSessionTaskDelegate for Delegate {
        /// The key goes to no other address.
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
        for (k, v) in [("content-type", "application/json"), ("anthropic-version", "2026-10-21"), ("x-api-key", self.key.as_str())] {
            r.setValue_forHTTPHeaderField(Some(&NSString::from_str(v)), &NSString::from_str(k));
        }
        let task = self.session.dataTaskWithRequest(&r);
        let (tx, rx) = channel();
        self.calls.lock().unwrap().insert(task.taskIdentifier(), tx);
        task.resume();
        Call { task, rx, buf: vec![], streamed: body["stream"] == true, usage: None, reached: false, stop: None }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.session.invalidateAndCancel();
    }
}

/// A call under way. Dropping it cancels it.
pub struct Call {
    task: Retained<NSURLSessionDataTask>,
    rx: Receiver<Raw>,
    buf: Vec<u8>,
    /// It comes bit by bit, and not all at once in the end.
    streamed: bool,
    /// As far as the API has said.
    pub usage: Option<Usage>,
    /// It may have reached the API, so it may cost something.
    pub reached: bool,
    stop: Option<String>,
}

impl Drop for Call {
    fn drop(&mut self) {
        self.task.cancel();
    }
}

impl Call {
    /// What arrived since the last time.
    pub fn poll(&mut self) -> Vec<Out> {
        let mut out = vec![];
        while let Ok(raw) = self.rx.try_recv() {
            match raw {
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
                Raw::End(200, _, None) => out.push(Out::Failed(later("the answer broke off"))),
                Raw::End(status, wait, None) => out.push(Out::Failed(refused(status, wait, &self.buf))),
                Raw::End(status, _, Some((code, words))) => {
                    // Not connected, no such host, can't connect: never sent.
                    self.reached = status != 0 || !matches!(code, -1009 | -1003 | -1004);
                    out.push(Out::Failed(later(&words)));
                }
            }
        }
        out
    }

    /// An answer that wasn't streamed. Its text is of no use to anybody yet.
    fn whole(&mut self) -> Out {
        let v: Value = serde_json::from_slice(&self.buf).unwrap_or_default();
        if v["type"] != "message" {
            return Out::Failed(later("the answer broke off"));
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
            "error" => return Some(Out::Failed(later(v["error"]["message"].as_str().unwrap_or("error")))),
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
    let why = format!("{} ({status})", e["message"].as_str().unwrap_or("Claude refused"));
    let spent = e["details"]["error_code"] == "enforced_spend_limit_reached";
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

pub const KEY: Key = Key("OpenIV Claude API key");

const NOT_FOUND: i32 = -25300;

/// Of the test that writes an entry of its own.
#[cfg(test)]
const SELF_TEST: Key = Key("OpenIV self-test");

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

    /// macOS may ask the person, for as long as they take.
    pub fn read(self) -> Result<Option<String>> {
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
        assert_eq!(refused(429, Some(7), b"{}"), Trouble::Later(Duration::from_secs(7), "Claude refused (429)".into()));
    }

    /// Only for the test below, in a process of its own.
    #[test]
    #[ignore = "ends the process"]
    fn asks_for_the_real_key() {
        match std::env::var("OPENIV_ASK_THE_KEYCHAIN").as_deref() {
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
            let out = std::process::Command::new(std::env::current_exe().unwrap()).args(["--ignored", "--exact", "--nocapture", "interview::claude::tests::asks_for_the_real_key"]).env("OPENIV_ASK_THE_KEYCHAIN", how).output().unwrap();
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
