//! A single question to Claude that may take a while, outside an interview.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use super::budget::{self, Model, Usage};
use super::claude::{Client, Out, Trouble};
use super::coach::Setup;
use super::import::State;
use super::service::{self, Backend, Kind};
use super::Wake;

/// The most `body` can cost: no text has more tokens than bytes.
pub fn worst(model: Model, body: &Value) -> f64 {
    let output = body["max_tokens"].as_u64().unwrap_or(0);
    model.cost(Usage { cache_write: body.to_string().len() as u64, output, ..Default::default() })
}

/// How a call ended.
pub(super) enum End {
    /// All of it arrived; the reason it stopped.
    Done(String),
    Failed(Trouble),
    /// `stop` said so.
    Stopped,
}

/// One call, written into the book before it is sent and set right after.
/// Returns how it ended and what it cost; None if the limit is in the way.
pub(super) fn call(client: &Client, book: &Path, model: Model, body: &Value, stop: impl Fn() -> bool, mut text: impl FnMut(&str)) -> Result<Option<(End, f64)>> {
    if stop() {
        return Ok(Some((End::Stopped, 0.0)));
    }
    let worst = worst(model, body);
    let Some(reserved) = budget::reserve(book, worst)? else { return Ok(None) };
    let mut call = client.send(body);
    let end = 'end: loop {
        if stop() {
            break End::Stopped;
        }
        for o in call.poll() {
            match o {
                Out::Text(t) => text(&t),
                Out::Done(reason) => break 'end End::Done(reason),
                Out::Failed(t) => break 'end End::Failed(t),
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let cost = match (&end, call.usage) {
        (End::Done(_), Some(u)) => model.cost(u),
        (End::Failed(_), _) if !call.reached => 0.0,
        // Nobody knows: the most.
        _ => worst,
    };
    budget::settle(book, reserved, cost)?;
    Ok(Some((end, cost)))
}

/// Whom to ask, for as many calls as it takes.
pub(super) enum Line {
    Claude(Client, PathBuf),
    /// The service, where nobody counts the money here.
    Service(Backend, Kind),
}

impl Line {
    /// None without a key.
    pub fn open(setup: Setup) -> Result<Option<Line>> {
        if let Some((backend, kind)) = setup.service {
            return Ok(Some(Line::Service(backend, kind)));
        }
        let Some(key) = (setup.key)()?.filter(|k| !k.trim().is_empty()) else { return Ok(None) };
        Ok(Some(Line::Claude(Client::new(&setup.url, key.trim().into(), Duration::from_secs(300))?, setup.book)))
    }

    /// See `call`.
    pub fn call(&self, model: Model, body: &Value, stop: impl Fn() -> bool, text: impl FnMut(&str)) -> Result<Option<(End, f64)>> {
        match self {
            Line::Claude(client, book) => call(client, book, model, body, stop, text),
            Line::Service(backend, kind) => Ok(Some((through(backend, *kind, body, &stop, text), 0.0))),
        }
    }
}

/// The same through the service. If the session turns out to be over, another one
/// takes its place, once.
fn through(backend: &Backend, kind: Kind, body: &Value, stop: &dyn Fn() -> bool, mut text: impl FnMut(&str)) -> End {
    let failed = |t: service::Trouble| if t == service::Trouble::Cancelled { End::Stopped } else { End::Failed(service::outside(t.in_a_call())) };
    if let Err(t) = backend.practice_first(stop) {
        return failed(t);
    }
    let mut again = true;
    loop {
        let seat = match backend.seat_until(kind, stop) {
            Ok(s) => s,
            Err(t) => return failed(t),
        };
        let mut call = match seat.send(body) {
            Ok(c) => c,
            Err(t) => return failed(t),
        };
        let end = 'end: loop {
            if stop() {
                break End::Stopped;
            }
            for o in call.poll() {
                match o {
                    Out::Text(t) => text(&t),
                    Out::Done(reason) => break 'end End::Done(reason),
                    Out::Failed(t) => break 'end End::Failed(service::outside(t)),
                }
            }
            std::thread::sleep(Duration::from_millis(30));
        };
        if call.over {
            seat.lost();
            if std::mem::take(&mut again) {
                continue;
            }
        }
        return end;
    }
}

/// Sends `body` and hands over the answer as it comes. Returns whether it is
/// whole (not cut off at the length limit). Setting `stop` cancels it.
pub fn ask(setup: Setup, model: Model, body: &Value, stop: &AtomicBool, text: impl FnMut(&str)) -> Result<bool> {
    let line = Line::open(setup)?.context("there is no API key")?;
    let (end, _) = line.call(model, body, || stop.load(Ordering::SeqCst), text)?.context("the month's limit is in the way")?;
    match end {
        End::Done(reason) => Ok(reason == "end_turn"),
        End::Failed(Trouble::Later(_, why) | Trouble::Never(why)) => bail!("{why}"),
        End::Stopped => bail!("cancelled"),
    }
}

/// A question under way whose answer is taken in a line at a time. Dropping
/// it cancels the call.
pub struct Running<T> {
    now: Arc<Mutex<(T, State)>>,
    stop: Arc<AtomicBool>,
}

impl<T: Clone + Default + Send + 'static> Running<T> {
    /// `line` puts a line of the answer into what there is so far.
    pub fn start(setup: Setup, model: Model, body: Value, wake: Wake, line: impl FnMut(&mut T, &str) + Send + 'static) -> Running<T> {
        Running::with(T::default(), setup, model, body, wake, line)
    }

    /// The same, with what is known before Claude says anything.
    pub fn with(first: T, setup: Setup, model: Model, body: Value, wake: Wake, mut line: impl FnMut(&mut T, &str) + Send + 'static) -> Running<T> {
        let r = Running { now: Arc::new(Mutex::new((first, State::default()))), stop: Arc::default() };
        let (now, stop) = (r.now.clone(), r.stop.clone());
        std::thread::spawn(move || {
            let mut rest = String::new();
            let end = objc2::rc::autoreleasepool(|_| {
                ask(setup, model, &body, &stop, |t| {
                    rest += t;
                    while let Some(n) = rest.find('\n') {
                        let l: String = rest.drain(..=n).collect();
                        line(&mut now.lock().unwrap().0, l.trim());
                    }
                    wake();
                })
            });
            let mut n = now.lock().unwrap();
            // One that was cut off isn't what it was going to say.
            if matches!(end, Ok(true)) {
                line(&mut n.0, rest.trim());
            }
            n.1 = match end {
                Ok(whole) => State::Done(whole),
                Err(e) => State::Failed(format!("{e:#}")),
            };
            drop(n);
            wake();
        });
        r
    }

    pub fn now(&self) -> (T, State) {
        self.now.lock().unwrap().clone()
    }
}

impl<T> Drop for Running<T> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}
