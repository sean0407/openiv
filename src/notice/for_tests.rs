//! Whether a test's person has agreed. Nothing of this is in the App.
//!
//! Every stand-in for Claude or the service calls [`agreed`] when it starts, so
//! what a test sends to it goes, as it always did. A test of what happens
//! without that begins with [`alone`]; the stand-ins it starts then change nothing.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use super::{Notice, Texts, texts};

#[derive(Default)]
struct Tests {
    agreed: usize,
    alone: bool,
}

static TESTS: Mutex<Tests> = Mutex::new(Tests { agreed: 0, alone: false });
static CHANGED: Condvar = Condvar::new();

thread_local! {
    static HERE: RefCell<Option<Agreed>> = const { RefCell::new(None) };
    static ALONE: Cell<bool> = const { Cell::new(false) };
}

fn wait(until: impl Fn(&Tests) -> bool, then: impl FnOnce(&mut Tests)) {
    let tests = TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let (mut tests, late) = CHANGED.wait_timeout_while(tests, Duration::from_secs(300), |t| !until(t)).unwrap_or_else(|e| e.into_inner());
    assert!(!late.timed_out(), "another test never ended");
    then(&mut tests);
}

fn change(by: impl FnOnce(&mut Tests)) {
    by(&mut TESTS.lock().unwrap_or_else(|e| e.into_inner()));
    CHANGED.notify_all();
}

struct Agreed;

impl Drop for Agreed {
    fn drop(&mut self) {
        change(|t| t.agreed -= 1);
    }
}

/// From now on and until this test is over, its person has agreed, and may sign in as often
/// as they like. No file is written.
pub fn agreed() {
    if ALONE.get() || HERE.with_borrow(Option::is_some) {
        return;
    }
    wait(|t| !t.alone, |t| t.agreed += 1);
    HERE.set(Some(Agreed));
}

pub(super) fn is_agreed() -> bool {
    TESTS.lock().unwrap_or_else(|e| e.into_inner()).agreed > 0
}

/// No other test is at it, and nobody has agreed to anything: the App's own
/// [`Notice`], in the tests' folder, with the made-up texts.
pub struct Alone;

pub fn alone() -> Alone {
    assert!(HERE.with_borrow(Option::is_none), "begin with this one, before any stand-in");
    wait(|t| !t.alone && t.agreed == 0, |t| t.alone = true);
    ALONE.set(true);
    let a = Alone;
    a.empty();
    a.opens_with(texts::MADE_UP);
    a
}

impl Alone {
    /// The App opens again, and has these texts.
    pub fn opens_with(&self, texts: Texts) {
        *super::REAL.lock().unwrap_or_else(|e| e.into_inner()) = Some(Notice::new(&super::file(), texts).into());
    }

    /// By the ordinary way, and nobody is signed in.
    pub fn agree(&self) {
        super::real().agree([true, true], false).expect("agreeing");
    }

    /// Whoever is signed in does.
    pub fn agree_signed_in(&self) {
        super::real().agree([true, true], true).expect("agreeing");
    }

    fn empty(&self) {
        let file = super::file();
        assert!(Path::new(&file).starts_with(std::env::temp_dir()), "{file:?} is the person's own");
        let _ = std::fs::remove_file(file);
    }
}

impl Drop for Alone {
    fn drop(&mut self) {
        self.empty();
        *super::REAL.lock().unwrap_or_else(|e| e.into_inner()) = None;
        ALONE.set(false);
        change(|t| t.alone = false);
    }
}
