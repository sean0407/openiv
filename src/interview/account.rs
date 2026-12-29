//! The account at the service, in a build that has one (see `service`): signing
//! in with the browser, the credentials, who it is, signing out. The other side is
//! the service's contract ("HTTP" and "登入規則").
//!
//! **Signing in** ([`Account::sign_in`])
//! - It listens on 127.0.0.1 only, at a port of the Mac's choice, and has `open`
//!   show `<service>/v1/auth/start?challenge=…&port=…&state=…` in the browser.
//!   `challenge` is the S256 of a verifier (RFC 7636: 43 to 128 letters, digits,
//!   `-._~`), and `state` has 16 to 128 letters, digits, `-` and `_`. Both are
//!   new each time and come from the system's random numbers. The verifier is in
//!   no address.
//! - `GET /?code=…&state=…` with that very state brings the code. With another
//!   state the code is thrown away and never sent, and it ends with
//!   [`Trouble::Refused`]. Anything else that is asked for, such as
//!   `/favicon.ico`, gets a 404 and changes nothing.
//! - The browser gets a short page that says to go back to the App. Neither the
//!   code nor the state is on it.
//! - The code goes to `POST /v1/auth/token` with the verifier. After a 503 the
//!   same code goes again, three times at most in all; after a 400 it doesn't
//!   ([`Trouble::Refused`]).
//! - After `patience` without the browser it is [`Trouble::Late`], within a
//!   second of `stop` [`Trouble::Cancelled`]. However it ends, nothing listens
//!   any more, and it can be tried again.
//! - If the credentials can't be kept it is [`Trouble::Keychain`], and nobody is
//!   signed in.
//!
//! **The credentials**
//! - Both, and when the first runs out, are only in the [`Store`]: the login
//!   keychain, through `claude::Key`; no test gets there. They are in no file, no
//!   log, no error, no `{:?}` and no program's arguments: so no curl, and the
//!   browser isn't opened by a command that is given the address.
//! - [`Account::access`] renews the first one when it has a minute or less left,
//!   by `now` (milliseconds since 1970). Only one renewal at a time: who comes
//!   meanwhile waits for it and gets the same one. The new ones are in the
//!   store before anybody uses them. That goes for all of the Mac's programs with the
//!   same store: a file beside the settings is locked meanwhile ([`Store::lock`]),
//!   nobody waits for it for ever, and what is in the store by then is what is
//!   renewed, or used as it is. The file changes with the credentials, so a program that
//!   still has older ones, or another account's, reads the store again before it asks
//!   for anything. There is nothing in it but a random word. During an interview [`Account::keep_fresh`]
//!   has it done before there is a question that would wait for it.
//! - One that has run out as soon as it comes is one by a wrong clock: it is used
//!   until the service says 401.
//! - A 401 for one that should still do (this Mac's clock may be wrong) has it
//!   renewed once, and what was asked is asked once more. A second 401 is
//!   [`Trouble::SignedOut`].
//! - A 401 for the renewal itself, or no answer to it that may have been lost on
//!   the way, is [`Trouble::SignedOut`]: the store is emptied, unless it has others
//!   by now, and the person signs in again. At most one more try goes before that. A 503, or no
//!   connection in the first place, changes nothing: later it works again.
//!
//! **Signing out** empties the store in any case, and first, also when the service
//! can't be told, or if the store can't be read, so that there is nothing to tell it
//! with; then that is what it returns. The App does it by
//! `Backend::sign_out`, which also ends what is open.

use std::fs::{File, TryLockError as Taken};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use anyhow::Result;
use serde_json::{Value, json};

use super::claude::{Client, Lost, Reply};
use super::service::{Service, Trouble};
use crate::notice;

/// The service answers within 8 seconds, or not at all.
pub(super) const PATIENCE: Duration = Duration::from_secs(10);
/// The first credentials are renewed when they have this much left, in
/// milliseconds.
const LEFT: u64 = 60_000;
/// How long another program may take to renew them: a little more than that can
/// last. And how long somebody who signs out waits for it.
const TURN: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 25 });
const SHORT: Duration = Duration::from_secs(3);

/// Something that is never to be seen, not even by `{:?}`.
#[derive(Clone, PartialEq)]
pub struct Secret(String);

impl Secret {
    pub fn new(text: String) -> Secret {
        Secret(text)
    }

    /// For the header of a request, and nothing else.
    pub fn open(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("…")
    }
}

/// Where the credentials are kept, as one text.
pub trait Store: Send + Sync {
    /// Without reading it, so macOS doesn't ask.
    fn exists(&self) -> bool;
    fn read(&self) -> Result<Option<String>>;
    fn save(&self, text: &str) -> Result<()>;
    fn remove(&self) -> Result<()>;
    /// The file that is locked while they change, and changes with them. None if no
    /// other program has this store.
    fn lock(&self) -> Option<PathBuf> {
        None
    }
}

/// Nobody else changes what is in the store, for as long as there is this.
struct Turn(Option<File>);

impl Turn {
    /// The others read the store again.
    fn changed(&self) {
        // In one piece and always as long, so nobody sees half of it.
        if let Some(f) = &self.0
            && let Err(e) = f.write_all_at(random().as_bytes(), 0)
        {
            eprintln!("rec: interview: account.lock can't be written: {e}");
        }
    }
}

/// Milliseconds since 1970.
pub type Now = Arc<dyn Fn() -> u64 + Send + Sync>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Me {
    pub id: String,
    pub email: String,
    pub interviews_left: u32,
}

/// Both credentials.
#[derive(Clone)]
pub(super) struct Kept {
    access: Secret,
    /// When that runs out.
    until: u64,
    refresh: Secret,
    /// This Mac's clock can't tell when.
    clockless: bool,
}

impl Kept {
    /// From the service's answer, or from the store, which has the same.
    fn read(text: &[u8]) -> Option<Kept> {
        let v: Value = serde_json::from_slice(text).ok()?;
        // They go into a header.
        let word = |k: &str| v[k].as_str().filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic())).map(|s| Secret::new(s.into()));
        Some(Kept { access: word("access")?, until: v["access_expires_at"].as_u64()?, refresh: word("refresh")?, clockless: false })
    }

    fn text(&self) -> String {
        json!({"access": self.access.0, "access_expires_at": self.until, "refresh": self.refresh.0}).to_string()
    }
}

/// What is in the store, once it was read.
#[derive(Default)]
struct Held {
    kept: Option<Kept>,
    /// What the file said then: see [`Store::lock`].
    mark: Option<Vec<u8>>,
    /// How the last renewal failed.
    failed: Option<Trouble>,
}

struct In {
    service: Service,
    store: Arc<dyn Store>,
    now: Now,
    client: Arc<Client>,
    /// Held while it is renewed.
    state: Mutex<Held>,
    /// Renewals that are over.
    renewals: AtomicU64,
    /// The service itself said that the last ones are out.
    out: AtomicBool,
    /// Goes up whenever somebody signs in or leaves, before anybody gets other credentials.
    whose: AtomicU64,
}

/// The one of this Mac. A clone is the same one.
#[derive(Clone)]
pub struct Account(Arc<In>);

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Account")
    }
}

impl Account {
    pub fn new(service: Service, store: Arc<dyn Store>, now: Now) -> Account {
        // Its patience is for the longest call there is: each has its own.
        let client = Client::new(service.url(), String::new(), Duration::from_secs(300)).expect("an address");
        Account(Arc::new(In { service, store, now, client: Arc::new(client), state: Mutex::default(), renewals: AtomicU64::new(0), out: AtomicBool::new(false), whose: AtomicU64::new(0) }))
    }

    pub(super) fn client(&self) -> &Arc<Client> {
        &self.0.client
    }

    pub(super) fn now(&self) -> u64 {
        (self.0.now)()
    }

    pub fn service(&self) -> &Service {
        &self.0.service
    }

    /// Looks into the store, without reading it.
    pub fn signed_in(&self) -> bool {
        self.0.store.exists()
    }

    /// `open` shows an address in the browser. Takes as long as the person does.
    pub fn sign_in(&self, open: &dyn Fn(&str) -> Result<()>, patience: Duration, stop: &AtomicBool) -> Result<(), Trouble> {
        notice::may_sign_in().map_err(Trouble::Notice)?;
        let end = Instant::now() + patience;
        let listener = TcpListener::bind("127.0.0.1:0").and_then(|l| l.set_nonblocking(true).map(|_| l)).map_err(|_| Trouble::Refused)?;
        let port = listener.local_addr().map_err(|_| Trouble::Refused)?.port();
        let (verifier, state) = (random(), random());
        open(&format!("{}/v1/auth/start?challenge={}&port={port}&state={state}", self.0.service.url(), challenge(&verifier))).map_err(|_| Trouble::Refused)?;
        let code = come_back(&listener, &state, end, stop)?;
        drop(listener);
        let body = json!({"code": code, "verifier": verifier});
        for left in (0..3).rev() {
            let r = self.fetch("POST", "/v1/auth/token", None, Some(&body), &|| stop.load(SeqCst))?;
            match r.status {
                200 => {
                    // Before anything of it is kept: see `notice`.
                    notice::use_up().map_err(|_| Trouble::Unmarked)?;
                    let kept = Kept::read(&r.body).ok_or(Trouble::Other)?;
                    let mut state = self.state();
                    // The code is used up: it goes in, whoever else is at it.
                    let turn = self.turn(TURN).unwrap_or(Turn(None));
                    self.0.whose.fetch_add(1, SeqCst);
                    return self.keep(&mut state, kept, &turn).map(|_| ());
                }
                400 => return Err(Trouble::Refused),
                503 if left > 0 => nap(Duration::from_millis(500), &|| stop.load(SeqCst))?,
                _ => return Err(Trouble::said(&r)),
            }
        }
        Err(Trouble::Unavailable)
    }

    /// What goes behind "Bearer", good for another minute at least.
    pub fn access(&self) -> Result<Secret, Trouble> {
        self.renewed(None)
    }

    pub fn me(&self) -> Result<Me, Trouble> {
        let r = self.ask("GET", "/v1/me", None, &|| false)?.done()?;
        let v: Value = serde_json::from_slice(&r.body).unwrap_or_default();
        let word = |k: &str| v[k].as_str().map(String::from).ok_or(Trouble::Other);
        Ok(Me { id: word("id")?, email: word("email")?, interviews_left: v["interviews_left"].as_i64().ok_or(Trouble::Other)?.clamp(0, u32::MAX as i64) as u32 })
    }

    #[cfg(test)]
    pub fn sign_out(&self) -> Result<(), Trouble> {
        self.log_out(self.leave())
    }

    /// Nobody is signed in here any more. Returns what there was, for [`Account::log_out`].
    pub(super) fn leave(&self) -> Result<Option<Kept>, Trouble> {
        let mut state = self.state();
        self.0.whose.fetch_add(1, SeqCst);
        let turn = self.turn(SHORT).unwrap_or(Turn(None));
        let kept = self.look(&mut state);
        self.empty(&mut state, &turn);
        kept
    }

    /// Tells the service.
    pub(super) fn log_out(&self, kept: Result<Option<Kept>, Trouble>) -> Result<(), Trouble> {
        // One that is out over there is out.
        let Some(mut kept) = kept? else { return Ok(()) };
        for last in [false, true] {
            if last || self.good(&kept) {
                let r = self.fetch("POST", "/v1/auth/logout", Some(&kept.access), None, &|| false)?;
                if r.status != 401 {
                    return r.done().map(|_| ());
                }
            }
            if !last {
                kept = match self.fresh(&kept.refresh) {
                    Err(Trouble::SignedOut) => return Ok(()),
                    r => r?,
                };
            }
        }
        Ok(())
    }

    /// Nothing is left of it here.
    pub(super) fn forget(&self) {
        let mut state = self.state();
        self.0.whose.fetch_add(1, SeqCst);
        let turn = self.turn(TURN).unwrap_or(Turn(None));
        self.give_up(&mut state, &turn);
    }

    /// Asks with the credentials, and once more after a 401 with new ones. What
    /// else the service says is in the reply.
    pub(super) fn ask(&self, method: &str, path: &str, body: Option<&Value>, stop: &dyn Fn() -> bool) -> Result<Reply, Trouble> {
        self.ask_for(method, path, body, stop).map_err(|(t, _)| t)
    }

    /// The same, and with the trouble whether it may have been done all the same.
    pub(super) fn ask_for(&self, method: &str, path: &str, body: Option<&Value>, stop: &dyn Fn() -> bool) -> Result<Reply, (Trouble, bool)> {
        self.ask_with(&|not| self.renewed(not), method, path, body, stop)
    }

    /// Which sign-in this is, for [`Account::ask_of`].
    pub(super) fn whose(&self) -> u64 {
        self.0.whose.load(SeqCst)
    }

    /// The same as [`Account::ask`], but only for that sign-in: never with the credentials of
    /// whoever comes next.
    pub(super) fn ask_of(&self, whose: u64, method: &str, path: &str, body: Option<&Value>, stop: &dyn Fn() -> bool) -> Result<Reply, Trouble> {
        self.ask_with(&|not| self.renewed_of(whose, not, stop), method, path, body, stop).map_err(|(t, _)| t)
    }

    /// Asks once, for that sign-in, and leaves it at whatever comes of it.
    pub(super) fn ask_once(&self, whose: u64, method: &str, path: &str, body: &Value) -> Result<Reply, Trouble> {
        let stop = || self.whose() != whose;
        let access = self.renewed_of(whose, None, &stop)?;
        self.fetch(method, path, Some(&access), Some(body), &stop)
    }

    fn renewed_of(&self, whose: u64, not: Option<&Secret>, stop: &dyn Fn() -> bool) -> Result<Secret, Trouble> {
        let access = self.renewed(not)?;
        // After it: these are theirs only if nobody has left by now.
        if self.whose() != whose {
            return Err(Trouble::SignedOut);
        }
        // Renewing may have taken a while, and isn't given up half-way.
        if stop() { Err(Trouble::Cancelled) } else { Ok(access) }
    }

    /// `get` has the credentials, others than the ones it is given.
    fn ask_with(&self, get: &dyn Fn(Option<&Secret>) -> Result<Secret, Trouble>, method: &str, path: &str, body: Option<&Value>, stop: &dyn Fn() -> bool) -> Result<Reply, (Trouble, bool)> {
        let mut access = get(None).map_err(|t| (t, false))?;
        for last in [false, true] {
            let r = self.0.client.fetch(method, path, Some(&access), body, PATIENCE, stop).map_err(|l| (why(l), matches!(l, Lost::Maybe | Lost::Stopped)))?;
            if r.status != 401 {
                return Ok(r);
            }
            if !last {
                access = get(Some(&access)).map_err(|t| (t, false))?;
            }
        }
        self.refused(&access);
        Err((Trouble::SignedOut, false))
    }

    /// Also this new one got a 401: they are out.
    pub(super) fn refused(&self, access: &Secret) {
        let mut state = self.state();
        // Unless somebody signed in meanwhile.
        if state.kept.as_ref().is_some_and(|k| k.access == *access)
            && let Ok(turn) = self.turn(TURN)
        {
            self.give_up(&mut state, &turn);
        }
    }

    /// The service itself said so, by a 401 for the renewal: it wasn't an answer
    /// that got lost.
    pub(super) fn is_out(&self) -> bool {
        self.0.out.load(SeqCst)
    }

    /// `not`: the service doesn't take this one.
    pub(super) fn renewed(&self, not: Option<&Secret>) -> Result<Secret, Trouble> {
        let before = self.0.renewals.load(SeqCst);
        let mut state = self.state();
        let Some(kept) = self.look(&mut state)? else { return Err(Trouble::SignedOut) };
        if not != Some(&kept.access) && self.good(&kept) {
            return Ok(kept.access);
        }
        // It was tried while this one waited.
        if self.0.renewals.load(SeqCst) != before
            && let Some(t) = &state.failed
        {
            return Err(t.clone());
        }
        // Another program may have done it, or somebody else may have signed in there.
        let turn = self.turn(TURN)?;
        self.look_again(&mut state)?;
        let Some(kept) = state.kept.clone() else { return Err(Trouble::SignedOut) };
        if not != Some(&kept.access) && self.good(&kept) {
            return Ok(kept.access);
        }
        let r = match self.fresh(&kept.refresh) {
            Ok(new) => self.keep(&mut state, new, &turn),
            Err(t) => {
                if t == Trouble::SignedOut {
                    self.give_up(&mut state, &turn);
                }
                Err(t)
            }
        };
        // What wasn't let go says nothing to somebody who is signing out: see `notice`.
        state.failed = r.as_ref().err().filter(|t| !matches!(t, Trouble::Notice(_))).cloned();
        self.0.renewals.fetch_add(1, SeqCst);
        r
    }

    /// If it runs out within a minute, or isn't the one in the store any more, sees
    /// to it now, on a thread of its own. Not for every frame.
    pub fn keep_fresh(&self) {
        let runs_out = self.0.state.try_lock().is_ok_and(|s| s.kept.as_ref().is_some_and(|k| !self.good(k) || self.is_old(&s)));
        if runs_out {
            let me = self.clone();
            std::thread::spawn(move || {
                let _ = me.access();
            });
        }
    }

    /// The one there is, if it is good as it is; only waits for a renewal that is
    /// under way. For when the App quits: one that was cut off would sign them out.
    pub(super) fn at_hand(&self, stop: &dyn Fn() -> bool) -> Option<Secret> {
        loop {
            match self.0.state.try_lock() {
                Ok(s) => return self.of(&s.kept).filter(|_| !self.is_old(&s)),
                Err(TryLockError::WouldBlock) if !stop() => std::thread::sleep(Duration::from_millis(10)),
                Err(_) => return None,
            }
        }
    }

    fn state(&self) -> MutexGuard<'_, Held> {
        self.0.state.lock().unwrap()
    }

    /// Its first one, if it is good as it is.
    pub(super) fn of(&self, kept: &Option<Kept>) -> Option<Secret> {
        kept.as_ref().filter(|k| self.good(k)).map(|k| k.access.clone())
    }

    fn good(&self, k: &Kept) -> bool {
        k.clockless || k.until > self.now() + LEFT
    }

    /// Waits for the other programs that are at it, so long at most.
    fn turn(&self, long: Duration) -> Result<Turn, Trouble> {
        let Some(path) = self.0.store.lock() else { return Ok(Turn(None)) };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let end = Instant::now() + long;
        let mut open = File::options();
        let file = open.read(true).write(true).create(true).truncate(false).mode(0o600).open(&path);
        // Without such a file it is as if there were no other program.
        let alone = |e: std::io::Error| {
            eprintln!("rec: interview: account.lock can't be locked: {e}");
            Ok(Turn(None))
        };
        let file = match file {
            Ok(f) => f,
            Err(e) => return alone(e),
        };
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Turn(Some(file))),
                Err(Taken::Error(e)) => return alone(e),
                Err(Taken::WouldBlock) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
                Err(Taken::WouldBlock) => return Err(Trouble::Unavailable),
            }
        }
    }

    /// See [`Store::lock`].
    fn mark(&self) -> Option<Vec<u8>> {
        std::fs::read(self.0.store.lock()?).ok()
    }

    /// Another program has changed what is in the store.
    fn is_old(&self, state: &Held) -> bool {
        self.mark() != state.mark
    }

    /// What is in the store, read once, and again when it has changed.
    fn look(&self, state: &mut Held) -> Result<Option<Kept>, Trouble> {
        if state.kept.is_none() || self.is_old(state) {
            self.look_again(state)?;
        }
        Ok(state.kept.clone())
    }

    fn look_again(&self, state: &mut Held) -> Result<(), Trouble> {
        // This first: what changes after it is seen the next time.
        let mark = self.mark();
        let there = self.0.store.read().map_err(|_| Trouble::Locked)?.and_then(|t| Kept::read(t.as_bytes()));
        let same = there.as_ref().zip(state.kept.as_ref()).is_some_and(|(a, b)| (&a.access, &a.refresh) == (&b.access, &b.refresh));
        if !same {
            state.kept = there;
        }
        state.mark = mark;
        Ok(())
    }

    /// Into the store first.
    fn keep(&self, state: &mut Held, mut new: Kept, turn: &Turn) -> Result<Secret, Trouble> {
        if self.0.store.save(&new.text()).is_err() {
            self.empty(state, turn);
            return Err(Trouble::Keychain);
        }
        turn.changed();
        new.clockless = !self.good(&new);
        let access = new.access.clone();
        *state = Held { kept: Some(new), mark: self.mark(), failed: None };
        self.0.out.store(false, SeqCst);
        Ok(access)
    }

    /// Those that are held here are of no use any more. If the store has others by
    /// now, they stay, and are the ones from now on.
    fn give_up(&self, state: &mut Held, turn: &Turn) {
        let Some(mine) = state.kept.take() else { return };
        match self.0.store.read().map(|t| t.and_then(|t| Kept::read(t.as_bytes()))) {
            Ok(Some(there)) if there.refresh == mine.refresh => self.empty(state, turn),
            _ => {}
        }
    }

    fn empty(&self, state: &mut Held, turn: &Turn) {
        state.kept = None;
        if self.0.store.remove().is_err() {
            eprintln!("rec: interview: the sign-in can't be taken out of the keychain");
            // Then at least it is of no use.
            let _ = self.0.store.save("");
        }
        turn.changed();
    }

    /// New ones for this one, which is void after that. If the answer gets lost,
    /// it goes once more: the service may never have seen it.
    fn fresh(&self, refresh: &Secret) -> Result<Kept, Trouble> {
        let body = json!({"refresh": refresh.0});
        self.0.out.store(false, SeqCst);
        for last in [false, true] {
            // Never given up half-way: that would sign them out.
            return match self.0.client.fetch("POST", "/v1/auth/refresh", None, Some(&body), PATIENCE, &|| false) {
                Ok(r) if r.status == 200 => Kept::read(&r.body).ok_or(Trouble::SignedOut),
                Ok(r) => {
                    self.0.out.store(r.status == 401, SeqCst);
                    Err(Trouble::said(&r))
                }
                Err(Lost::Maybe) if !last => continue,
                Err(Lost::Maybe) => Err(Trouble::SignedOut),
                Err(l) => Err(why(l)),
            };
        }
        Err(Trouble::SignedOut)
    }

    fn fetch(&self, method: &str, path: &str, access: Option<&Secret>, body: Option<&Value>, stop: &dyn Fn() -> bool) -> Result<Reply, Trouble> {
        self.0.client.fetch(method, path, access, body, PATIENCE, stop).map_err(why)
    }
}

fn why(l: Lost) -> Trouble {
    match l {
        Lost::Stopped => Trouble::Cancelled,
        Lost::Notice(why) => Trouble::Notice(why),
        Lost::Unsent | Lost::Maybe => Trouble::NoConnection,
    }
}

/// Waits, unless `stop` says so.
pub(super) fn nap(long: Duration, stop: &dyn Fn() -> bool) -> Result<(), Trouble> {
    let end = Instant::now() + long;
    while Instant::now() < end {
        if stop() {
            return Err(Trouble::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// Somebody who connected, and what they said so far.
struct Guest {
    line: TcpStream,
    said: Vec<u8>,
}

/// Connections at a time, and bytes of a request: a browser needs a few.
const GUESTS: usize = 32;
const LONG: usize = 16_384;

/// Until the browser brings the code.
fn come_back(listener: &TcpListener, state: &str, end: Instant, stop: &AtomicBool) -> Result<String, Trouble> {
    let mut guests: Vec<Guest> = vec![];
    loop {
        if stop.load(SeqCst) {
            return Err(Trouble::Cancelled);
        }
        if Instant::now() >= end {
            return Err(Trouble::Late);
        }
        while let Ok((line, _)) = listener.accept() {
            // Those that say nothing make room.
            if guests.len() >= GUESTS {
                guests.remove(0);
            }
            if line.set_nonblocking(true).is_ok() {
                guests.push(Guest { line, said: vec![] });
            }
        }
        let mut i = 0;
        while i < guests.len() {
            let g = &mut guests[i];
            let mut b = [0; 4096];
            let stays = match g.line.read(&mut b) {
                Ok(0) => false,
                Ok(n) => {
                    g.said.extend(&b[..n]);
                    g.said.len() <= LONG
                }
                Err(e) => e.kind() == std::io::ErrorKind::WouldBlock,
            };
            if !g.said.windows(4).any(|w| w == b"\r\n\r\n") {
                if stays { i += 1 } else { drop(guests.remove(i)) }
                continue;
            }
            let mut g = guests.remove(i);
            let said = String::from_utf8_lossy(&g.said).into_owned();
            let query = said.strip_prefix("GET /?").and_then(|s| s.split_whitespace().next()).unwrap_or_default();
            let of = |name: &str| query.split('&').find_map(|p| p.strip_prefix(name)?.strip_prefix('=')).and_then(decoded).filter(|v| !v.is_empty());
            let (Some(code), Some(theirs)) = (of("code"), of("state")) else {
                answer(&mut g.line, "404 Not Found", "");
                continue;
            };
            let right = theirs == state;
            answer(&mut g.line, "200 OK", PAGE);
            return if right { Ok(code) } else { Err(Trouble::Refused) };
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Neither in the page nor, after it, in the address is anything of the code.
const PAGE: &str = "<!doctype html><html lang=\"zh-Hant\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>OpenWhy</title>\
<body style=\"font: 17px/1.6 -apple-system, sans-serif; margin: 20vh auto; max-width: 24em; padding: 0 1em; text-align: center; color-scheme: light dark\">\
<p>請回到 OpenWhy，這個分頁可以關閉了。</p><p lang=\"en\">Go back to OpenWhy. You can close this tab.</p><script>history.replaceState(null, \"\", \"/\")</script></body></html>";

fn answer(to: &mut TcpStream, status: &str, page: &str) {
    let head = format!("HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\ncache-control: no-store\r\nreferrer-policy: no-referrer\r\nconnection: close\r\n\r\n", page.len());
    let _ = to.write_all((head + page).as_bytes());
    let _ = to.shutdown(Shutdown::Write);
}

/// A part of an address as it was meant.
fn decoded(s: &str) -> Option<String> {
    let (mut out, mut at) = (vec![], s.bytes());
    while let Some(b) = at.next() {
        out.push(if b == b'%' {
            let mut half = || (at.next()? as char).to_digit(16);
            (half()? * 16 + half()?) as u8
        } else {
            b
        });
    }
    String::from_utf8(out).ok()
}

const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// 64 letters, 6 random bits each, from the system.
fn random() -> String {
    let mut b = [0u8; 64];
    // SAFETY: it writes as many bytes as it is told.
    unsafe { libc::arc4random_buf(b.as_mut_ptr().cast(), b.len()) };
    b.iter().map(|b| ABC[(b & 63) as usize] as char).collect()
}

/// S256 of RFC 7636: the SHA-256 in 43 letters.
pub(crate) fn challenge(verifier: &str) -> String {
    unsafe extern "C" {
        fn CC_SHA256(data: *const u8, len: u32, out: *mut u8) -> *mut u8;
    }
    // One more, so that it is made of whole threes.
    let mut sum = [0u8; 33];
    // SAFETY: it reads as many bytes as it is told, and writes 32.
    unsafe { CC_SHA256(verifier.as_ptr(), verifier.len() as u32, sum.as_mut_ptr()) };
    let all = sum.chunks(3).flat_map(|c| {
        let n = u32::from_be_bytes([0, c[0], c[1], c[2]]);
        [18, 12, 6, 0].map(|by| ABC[(n >> by & 63) as usize] as char)
    });
    all.take(43).collect()
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, SocketAddr, TcpStream};
    use std::sync::atomic::Ordering;
    use std::sync::Mutex;
    use std::time::Instant;

    use super::super::fake::{Fake, Plan, param};
    use super::*;

    const SOON: Duration = Duration::from_secs(5);

    fn go() -> AtomicBool {
        AtomicBool::new(false)
    }

    fn port_of(url: &str) -> u16 {
        param(url, "port").expect("a port").parse().expect("a number")
    }

    fn listens(at: SocketAddr) -> bool {
        TcpStream::connect_timeout(&at, Duration::from_millis(500)).is_ok()
    }

    fn here(port: u16) -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, port))
    }

    #[test]
    fn signing_in_goes_by_the_contract() {
        let f = Fake::new();
        let a = f.account();
        assert!(!a.signed_in());
        let urls = Mutex::new(vec![]);
        let open = |url: &str| {
            urls.lock().unwrap().push(url.to_string());
            f.browse(url)
        };
        for _ in 0..2 {
            assert_eq!(a.sign_in(&open, SOON, &go()), Ok(()));
        }
        assert!(a.signed_in());
        let urls = urls.lock().unwrap().clone();
        let sent = f.asked("token");
        assert_eq!((urls.len(), sent.len()), (2, 2));
        let mut verifiers = vec![];
        for (url, sent) in urls.iter().zip(&sent) {
            // That the challenge is its S256 is what the stand-in goes by.
            let v = sent.body["verifier"].as_str().unwrap().to_string();
            assert!((43..=128).contains(&v.len()) && v.chars().all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c)), "{} letters", v.len());
            let state = param(url, "state").unwrap();
            assert!((16..=128).contains(&state.len()) && state.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)), "{state}");
            assert!(url.starts_with(&format!("{}/v1/auth/start?", f.url)) && !url.contains(&v), "{url}");
            assert!(!listens(here(port_of(url))), "nothing listens any more");
            verifiers.push(v);
        }
        assert_ne!(verifiers[0], verifiers[1]);
        assert_ne!(param(&urls[0], "state"), param(&urls[1], "state"));
        for (page, url) in f.pages().iter().zip(&urls) {
            assert!(page.starts_with("HTTP/1.1 200") && !page.contains("code-fake") && !page.contains(&param(url, "state").unwrap()), "{page}");
        }
        assert_eq!(a.me(), Ok(Me { id: "user-1".into(), email: "me@example.com".into(), interviews_left: 5 }));
        // As after the App was opened again.
        assert!(f.account().signed_in() && f.account().me().is_ok());
    }

    #[test]
    fn a_code_with_another_state_is_thrown_away() {
        let f = Fake::new();
        let a = f.account();
        let r = a.sign_in(&|url| f.come_back(port_of(url), "/?code=code-fake-9&state=another-state-of-32-letters-0000"), Duration::from_secs(2), &go());
        assert_eq!(r, Err(Trouble::Refused));
        std::thread::sleep(Duration::from_millis(300));
        assert!(f.asked("token").is_empty() && !a.signed_in() && f.kept().is_none());
        // What a browser asks for besides changes nothing.
        let r = a.sign_in(&|url| f.come_back(port_of(url), "/favicon.ico").and_then(|_| f.browse(url)), SOON, &go());
        assert_eq!((r, a.signed_in()), (Ok(()), true));
    }

    /// Of this Mac, but for 127.0.0.1.
    fn other_addresses() -> Vec<Ipv4Addr> {
        let mut all = vec![];
        // SAFETY: the list is walked to its end and then freed.
        unsafe {
            let mut first = std::ptr::null_mut::<libc::ifaddrs>();
            assert_eq!(libc::getifaddrs(&mut first), 0);
            let mut at = first;
            while !at.is_null() {
                let a = (*at).ifa_addr;
                if !a.is_null() && (*a).sa_family as i32 == libc::AF_INET {
                    let ip = Ipv4Addr::from(u32::from_be((*a.cast::<libc::sockaddr_in>()).sin_addr.s_addr));
                    if !ip.is_loopback() {
                        all.push(ip);
                    }
                }
                at = (*at).ifa_next;
            }
            libc::freeifaddrs(first);
        }
        all
    }

    #[test]
    fn it_only_listens_on_this_mac() {
        let f = Fake::new();
        let seen = Mutex::new(None);
        let r = f.account().sign_in(
            &|url| {
                let port = port_of(url);
                let open: Vec<_> = other_addresses().into_iter().filter(|ip| listens(SocketAddr::from((*ip, port)))).collect();
                *seen.lock().unwrap() = Some((open, listens(SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, port)))));
                f.browse(url)
            },
            SOON,
            &go(),
        );
        assert_eq!(r, Ok(()));
        assert_eq!(seen.into_inner().unwrap(), Some((vec![], false)), "nobody else on the network gets there");
    }

    #[test]
    fn a_browser_that_never_comes_back_is_given_up() {
        let f = Fake::new();
        let a = f.account();
        let port = Mutex::new(0);
        let note = |url: &str| {
            *port.lock().unwrap() = port_of(url);
            Ok(())
        };
        let t = Instant::now();
        assert_eq!(a.sign_in(&note, Duration::from_secs(1), &go()), Err(Trouble::Late));
        assert!((1.0..3.0).contains(&t.elapsed().as_secs_f64()), "{:?}", t.elapsed());
        assert!(!listens(here(*port.lock().unwrap())), "nothing listens any more");
        // One that connects and says nothing doesn't hold it up either.
        let quiet = Mutex::new(None);
        let t = Instant::now();
        let r = a.sign_in(
            &|url| {
                *quiet.lock().unwrap() = Some(TcpStream::connect(here(port_of(url)))?);
                Ok(())
            },
            Duration::from_secs(1),
            &go(),
        );
        assert!(r == Err(Trouble::Late) && t.elapsed() < Duration::from_secs(3), "{r:?} after {:?}", t.elapsed());
        assert_eq!(a.sign_in(&|url| f.browse(url), SOON, &go()), Ok(()), "and then it works");
    }

    #[test]
    fn signing_in_can_be_cancelled_and_tried_again() {
        let f = Fake::new();
        let a = f.account();
        let (stop, port) = (go(), Mutex::new(0));
        let t = Instant::now();
        let r = std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(400));
                stop.store(true, Ordering::SeqCst);
            });
            a.sign_in(
                &|url| {
                    *port.lock().unwrap() = port_of(url);
                    Ok(())
                },
                Duration::from_secs(60),
                &stop,
            )
        });
        assert_eq!(r, Err(Trouble::Cancelled));
        assert!(t.elapsed() < Duration::from_millis(1600), "{:?}", t.elapsed());
        assert!(!listens(here(*port.lock().unwrap())) && !a.signed_in());
        assert_eq!(a.sign_in(&|url| f.browse(url), SOON, &go()), Ok(()));
    }

    #[test]
    fn a_code_goes_again_only_while_the_service_is_busy() {
        let f = Fake::new();
        let a = f.account();
        f.plan("token", &[Plan::Say(503, "unavailable", None)]);
        assert_eq!(a.sign_in(&|url| f.browse(url), SOON, &go()), Ok(()));
        let sent = f.asked("token");
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].body, sent[1].body, "the same code");
        // It is void after that.
        let f = Fake::new();
        f.plan("token", &[Plan::Say(400, "bad_request", None)]);
        assert_eq!(f.account().sign_in(&|url| f.browse(url), SOON, &go()), Err(Trouble::Refused));
        assert_eq!(f.asked("token").len(), 1);
        // And it doesn't go on for ever.
        let f = Fake::new();
        f.always("token", Plan::Say(503, "unavailable", None));
        assert_eq!(f.account().sign_in(&|url| f.browse(url), Duration::from_secs(20), &go()), Err(Trouble::Unavailable));
        assert!((2..=3).contains(&f.asked("token").len()), "{}", f.asked("token").len());
        assert!(!f.account().signed_in());
    }

    #[test]
    fn credentials_are_nowhere_but_in_the_store() {
        let f = Fake::new();
        let a = f.account();
        a.sign_in(&|url| f.browse(url), SOON, &go()).unwrap();
        let access = a.access().unwrap();
        assert!(access.open().starts_with("access-fake") && f.kept().is_some_and(|t| t.contains("refresh-fake")));
        let b = f.backend();
        // While a call is under way, in which it is.
        f.plan("me", &[Plan::Late(Duration::from_millis(1500))]);
        let args = std::thread::scope(|s| {
            let me = s.spawn(|| a.me());
            std::thread::sleep(Duration::from_millis(500));
            let out = std::process::Command::new("/bin/ps").args(["-axww", "-o", "args="]).output().unwrap();
            me.join().unwrap().unwrap();
            String::from_utf8_lossy(&out.stdout).into_owned()
        });
        f.always("me", Plan::Say(401, "signed_out", None));
        f.always("refresh", Plan::Say(401, "signed_out", None));
        let trouble = a.me().unwrap_err();
        let said = format!("{access:?} {a:?} {b:?} {trouble:?} {}", trouble.text());
        for (what, text) in [("a program's arguments", &args), ("what it says of itself", &said), ("files", &f.files())] {
            assert!(!["access-fake", "refresh-fake", "code-fake"].iter().any(|w| text.contains(w)), "in {what}");
        }
        // Nothing that could: a program's arguments are for all to see.
        for (file, src) in [("account", include_str!("account.rs")), ("service", include_str!("service.rs"))] {
            let src = src.split("#[cfg(test)]\nmod tests").next().unwrap();
            assert!(!src.contains("Command::new"), "{file}.rs starts a program");
        }
    }

    #[test]
    fn only_one_renewal_at_a_time() {
        let f = Fake::new();
        let a = f.signed_in();
        f.later(Duration::from_secs(3600));
        f.plan("refresh", &[Plan::Late(Duration::from_millis(500))]);
        let got: Vec<_> = std::thread::scope(|s| {
            let all: Vec<_> = (0..8).map(|_| s.spawn(|| a.access())).collect();
            all.into_iter().map(|t| t.join().unwrap()).collect()
        });
        assert!(got[0].is_ok() && got.iter().all(|g| *g == got[0]), "{got:?}");
        assert_eq!(f.asked("refresh").len(), 1);
        assert!(a.me().is_ok() && a.signed_in());
    }

    #[test]
    fn it_is_renewed_before_it_runs_out_and_kept_first() {
        let f = Fake::new();
        let a = f.signed_in();
        a.me().unwrap();
        // It lasts for 15 minutes.
        f.later(Duration::from_secs(10 * 60));
        a.me().unwrap();
        assert_eq!(f.asked("refresh").len(), 0, "five minutes left are enough");
        f.later(Duration::from_secs(4 * 60 + 30));
        a.me().unwrap();
        assert_eq!(f.asked("refresh").len(), 1, "half a minute isn't");
        // The App is gone right after: the next one goes on from the store.
        f.later(Duration::from_secs(3600));
        let old = f.kept();
        a.access().unwrap();
        assert_ne!(f.kept(), old);
        f.later(Duration::from_secs(3600));
        assert!(f.account().me().is_ok(), "the old one would have signed it out");
    }

    #[test]
    fn a_renewal_that_got_lost_means_signing_in_again() {
        let f = Fake::new();
        let a = f.signed_in();
        f.later(Duration::from_secs(3600));
        f.plan("refresh", &[Plan::Lose]);
        assert_eq!(a.access(), Err(Trouble::SignedOut));
        assert!((1..=2).contains(&f.asked("refresh").len()));
        assert!(!a.signed_in() && f.kept().is_none(), "what is left of it is of no use");
        assert_eq!(a.me(), Err(Trouble::SignedOut));
        assert_eq!(a.sign_in(&|url| f.browse(url), SOON, &go()), Ok(()));
        assert!(a.me().is_ok());
    }

    #[test]
    fn a_service_that_is_away_signs_nobody_out() {
        let f = Fake::new();
        let a = f.signed_in();
        f.later(Duration::from_secs(3600));
        f.plan("refresh", &[Plan::Say(503, "unavailable", None)]);
        let first = a.access();
        assert!(matches!(first, Err(Trouble::Unavailable)) || first.is_ok(), "{first:?}");
        assert!(a.signed_in() && a.me().is_ok());
        // Nobody there at all.
        let store = f.store();
        let away = Account::new(Service::at("http://127.0.0.1:1").unwrap(), store, f.now());
        f.later(Duration::from_secs(3600));
        assert_eq!(away.access(), Err(Trouble::NoConnection));
        assert!(away.signed_in() && a.me().is_ok());
    }

    #[test]
    fn a_clock_that_is_wrong_signs_nobody_out() {
        let f = Fake::new();
        let a = f.signed_in();
        // Only the service knows that an hour went by.
        f.service_later(Duration::from_secs(3600));
        assert!(a.me().is_ok());
        assert_eq!((f.asked("me").len(), f.asked("refresh").len()), (2, 1));
        // It was signed out from elsewhere: no use in asking on and on.
        f.always("me", Plan::Say(401, "signed_out", None));
        assert_eq!(a.me(), Err(Trouble::SignedOut));
        assert!(f.asked("me").len() <= 4 && f.asked("refresh").len() <= 2);
    }

    #[test]
    fn signing_out_leaves_nothing_here() {
        let f = Fake::new();
        let a = f.signed_in();
        assert_eq!(a.sign_out(), Ok(()));
        assert!(!a.signed_in() && f.kept().is_none());
        assert_eq!(f.asked("logout").len(), 1);
        assert!(f.asked("logout")[0].bearer.as_deref().is_some_and(|b| b.starts_with("access-fake")));
        assert_eq!(a.me(), Err(Trouble::SignedOut));
        // The service can't be told.
        let a = f.signed_in();
        f.always("logout", Plan::Say(503, "unavailable", None));
        assert_eq!(a.sign_out(), Err(Trouble::Unavailable));
        assert!(!a.signed_in() && f.kept().is_none());
    }

    #[test]
    fn without_the_keychain_nobody_is_signed_in() {
        struct Broken;
        impl Store for Broken {
            fn exists(&self) -> bool {
                false
            }
            fn read(&self) -> Result<Option<String>> {
                Ok(None)
            }
            fn save(&self, _: &str) -> Result<()> {
                anyhow::bail!("the keychain refused (-1)")
            }
            fn remove(&self) -> Result<()> {
                Ok(())
            }
        }
        let f = Fake::new();
        let a = Account::new(Service::at(&f.url).unwrap(), Arc::new(Broken), f.now());
        assert_eq!(a.sign_in(&|url| f.browse(url), SOON, &go()), Err(Trouble::Keychain));
        assert!(!a.signed_in());
        assert_eq!(a.me(), Err(Trouble::SignedOut));
    }

    /// See `notice`: what began for one person never goes with the credentials of the next.
    #[test]
    fn what_was_begun_for_somebody_who_is_gone_isnt_sent_for_the_next() {
        for signs_out in [true, false] {
            let f = Fake::new();
            let a = f.signed_in();
            let whose = a.whose();
            if signs_out {
                a.sign_out().unwrap();
            } else {
                // The service says that they are out.
                f.plan("me", &[Plan::Say(401, "signed_out", None)]);
                f.plan("refresh", &[Plan::Say(401, "signed_out", None)]);
                assert_eq!(a.me(), Err(Trouble::SignedOut));
            }
            assert!(!a.signed_in());
            a.sign_in(&|url| f.browse(url), SOON, &go()).unwrap();
            let (kept, n, body) = (f.kept(), f.all().len(), json!({}));
            let went = |r: Result<Reply, Trouble>| (r.map(|r| r.status), f.all().len() - n);
            assert_eq!(went(a.ask_of(whose, "PUT", "/v1/interviews/x", Some(&body), &|| false)), (Err(Trouble::SignedOut), 0), "signs out: {signs_out}");
            assert_eq!(went(a.ask_once(whose, "POST", "/v1/agreements", &body)), (Err(Trouble::SignedOut), 0), "signs out: {signs_out}");
            assert_eq!(f.kept(), kept);
            // It is theirs that goes.
            assert_eq!(went(a.ask_of(a.whose(), "PUT", "/v1/interviews/x", Some(&body), &|| false)), (Ok(400), 1));
        }
    }

    /// The keychain as two programs have it: with the file beside the settings.
    struct Shared(Arc<dyn Store>, PathBuf);

    impl Store for Shared {
        fn exists(&self) -> bool {
            self.0.exists()
        }
        fn read(&self) -> Result<Option<String>> {
            self.0.read()
        }
        fn save(&self, text: &str) -> Result<()> {
            self.0.save(text)
        }
        fn remove(&self) -> Result<()> {
            self.0.remove()
        }
        fn lock(&self) -> Option<PathBuf> {
            Some(self.1.clone())
        }
    }

    /// Another program with the same store.
    fn program(f: &Fake) -> Account {
        Account::new(Service::at(&f.url).unwrap(), Arc::new(Shared(f.store(), f.dir.join("account.lock"))), f.now())
    }

    #[test]
    fn two_programs_renew_one_sign_in_between_them() {
        let f = Fake::new();
        let (a, b) = (program(&f), program(&f));
        a.sign_in(&|url| f.browse(url), SOON, &go()).unwrap();
        assert!(a.me().is_ok() && b.me().is_ok());
        // One after the other: the second still has the old ones.
        f.later(Duration::from_secs(3600));
        a.access().unwrap();
        assert_eq!(b.access(), a.access());
        assert_eq!(f.asked("refresh").len(), 1);
        // And at once.
        f.later(Duration::from_secs(3600));
        f.plan("refresh", &[Plan::Late(Duration::from_millis(500))]);
        let (x, y) = std::thread::scope(|s| {
            let x = s.spawn(|| a.access());
            let y = s.spawn(|| b.access());
            (x.join().unwrap(), y.join().unwrap())
        });
        assert!(x.is_ok() && x == y, "{x:?} {y:?}");
        assert_eq!(f.asked("refresh").len(), 2);
        assert!(a.me().is_ok() && b.me().is_ok() && a.signed_in());
        assert!(!["access-fake", "refresh-fake"].iter().any(|w| f.files().contains(w)), "only a random word is in the file");
    }

    #[test]
    fn nobody_goes_on_with_an_account_that_another_program_changed() {
        let f = Fake::new();
        let (a, b) = (program(&f), program(&f));
        a.sign_in(&|url| f.browse(url), SOON, &go()).unwrap();
        let first = b.access().unwrap();
        // Somebody else signs in there: the old ones would still do.
        a.sign_in(&|url| f.browse(url), SOON, &go()).unwrap();
        assert_eq!(b.at_hand(&|| true), None, "not even as it quits");
        let second = b.access().unwrap();
        assert!(second != first && second == a.access().unwrap());
        // Nobody is signed in any more, and the service couldn't be told.
        f.always("logout", Plan::Drop);
        assert!(a.sign_out().is_err());
        let before = f.asked("me").len();
        assert_eq!(b.me(), Err(Trouble::SignedOut));
        assert_eq!(f.asked("me").len(), before);
    }

    #[test]
    fn what_is_out_here_takes_nobody_elses_out_of_the_store() {
        let f = Fake::new();
        let a = f.signed_in();
        let old = a.access().unwrap();
        // Without the file nobody hears of it.
        let theirs = json!({"access": "access-fake-theirs", "access_expires_at": f.now()() + 900_000, "refresh": "refresh-fake-theirs"}).to_string();
        f.store().save(&theirs).unwrap();
        a.refused(&old);
        assert_eq!(f.kept(), Some(theirs.clone()));
        assert_eq!(a.access().unwrap().open(), "access-fake-theirs");
        a.refused(&a.access().unwrap());
        assert_eq!(f.kept(), None, "these are its own");
    }

    #[test]
    fn a_program_that_hangs_holds_up_nobody_for_ever() {
        let f = Fake::new();
        let a = program(&f);
        a.sign_in(&|url| f.browse(url), SOON, &go()).unwrap();
        let held = File::open(f.dir.join("account.lock")).unwrap();
        held.lock().unwrap();
        assert!(a.access().is_ok(), "what is good needs no lock");
        f.later(Duration::from_secs(3600));
        let t = Instant::now();
        assert_eq!(a.access(), Err(Trouble::Unavailable));
        assert!(t.elapsed() < TURN + Duration::from_secs(1) && f.asked("refresh").is_empty() && a.signed_in());
        drop(held);
        assert!(a.access().is_ok());
    }

    #[test]
    fn a_keychain_that_cant_be_read_is_said_as_it_is() {
        struct Shut(Arc<dyn Store>);
        impl Store for Shut {
            fn exists(&self) -> bool {
                self.0.exists()
            }
            fn read(&self) -> Result<Option<String>> {
                anyhow::bail!("the keychain refused (-128)")
            }
            fn save(&self, text: &str) -> Result<()> {
                self.0.save(text)
            }
            fn remove(&self) -> Result<()> {
                self.0.remove()
            }
        }
        let f = Fake::new();
        f.signed_in();
        let a = Account::new(Service::at(&f.url).unwrap(), Arc::new(Shut(f.store())), f.now());
        assert_eq!(a.me(), Err(Trouble::Locked));
        assert_ne!(Trouble::Locked.text(), Trouble::Keychain.text());
        assert!(a.signed_in());
        assert_eq!(a.sign_out(), Err(Trouble::Locked), "the service wasn't told");
        assert!(f.kept().is_none() && f.asked("logout").is_empty());
    }
}
