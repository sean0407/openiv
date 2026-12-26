//! A single question to Claude that may take a while, outside an interview.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use super::budget::{self, Model, Usage};
use super::claude::{Client, Out, Trouble};
use super::coach::Setup;

/// The most `body` can cost: no text has more tokens than bytes.
pub fn worst(model: Model, body: &Value) -> f64 {
    let output = body["max_tokens"].as_u64().unwrap_or(0);
    model.cost(Usage { cache_write: body.to_string().len() as u64, output, ..Default::default() })
}

/// Sends `body` and hands over the answer as it comes. Returns whether it is
/// whole (not cut off at the length limit). Setting `stop` cancels it.
pub fn ask(setup: Setup, model: Model, body: &Value, stop: &AtomicBool, mut text: impl FnMut(&str)) -> Result<bool> {
    let key = (setup.key)()?.filter(|k| !k.trim().is_empty()).context("there is no API key")?;
    if stop.load(Ordering::SeqCst) {
        bail!("cancelled");
    }
    let worst = worst(model, body);
    let reserved = budget::reserve(&setup.book, worst)?.context("the month's limit is in the way")?;
    let client = Client::new(&setup.url, key.trim().into(), Duration::from_secs(300))?;
    let mut call = client.send(body);
    let end = 'end: loop {
        if stop.load(Ordering::SeqCst) {
            break Err("cancelled".to_string());
        }
        for o in call.poll() {
            match o {
                Out::Text(t) => text(&t),
                Out::Done(reason) => break 'end Ok(reason),
                Out::Failed(Trouble::Later(_, why) | Trouble::Never(why)) => break 'end Err(why),
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let cost = match (&end, call.usage) {
        (Ok(_), Some(u)) => model.cost(u),
        _ if call.reached || end.as_ref().is_err_and(|e| e == "cancelled") => worst,
        _ => 0.0,
    };
    budget::settle(&setup.book, reserved, cost)?;
    match end {
        Ok(reason) => Ok(reason == "end_turn"),
        Err(why) => bail!("{why}"),
    }
}
