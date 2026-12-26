//! The person's own words, from the microphone. Without headphones it also
//! hears the loudspeakers; that part is left out, first by loudness and then,
//! if words come through all the same, by comparing them (see `Log`).

use std::collections::VecDeque;
use std::path::Path;

use anyhow::Result;

use super::listen::RATE;
use super::{Ear, Lang, Log};
use std::sync::Mutex;

/// 20 ms, which is judged as a whole.
const FRAME: usize = (RATE / 50.0) as usize;

/// 300 ms: Bluetooth loudspeakers.
const LATE: usize = 15;

/// Lets the person's voice through, and silence instead of the loudspeakers.
pub struct Gate {
    /// How loud the Mac plays, fading like a room's echo does; and lately, as
    /// loudspeakers may be late.
    played: f32,
    late: VecDeque<f32>,
    /// The microphone's loudness by what is played, lately.
    ratios: VecDeque<f32>,
    /// How loud what is played gets to the microphone, for 1.
    echo: f32,
    /// Frames that still pass after the voice.
    open: usize,
    rest: Vec<f32>,
}

fn rms(s: &[f32]) -> f32 {
    (s.iter().map(|v| v * v).sum::<f32>() / s.len().max(1) as f32).sqrt()
}

impl Gate {
    pub fn new() -> Gate {
        // Until it is known, only a voice louder than the call counts.
        Gate { played: 0.0, late: VecDeque::new(), ratios: VecDeque::new(), echo: 1.0, open: 0, rest: vec![] }
    }

    /// What the Mac plays.
    pub fn plays(&mut self, s: &[f32]) {
        for f in s.chunks(FRAME) {
            // An echo is gone after about half a second.
            self.late.push_back(rms(f));
            if self.late.len() > LATE {
                self.late.pop_front();
            }
            let loudest = self.late.iter().fold(0.0f32, |m, v| m.max(*v));
            self.played = loudest.max(self.played * 0.85f32.powf(f.len() as f32 / FRAME as f32));
        }
    }

    /// The microphone's sound, with the loudspeakers' part silent.
    pub fn mine(&mut self, s: &[f32]) -> Vec<f32> {
        self.rest.extend(s);
        let whole = self.rest.len() / FRAME * FRAME;
        let mut out: Vec<f32> = self.rest.drain(..whole).collect();
        for f in out.chunks_mut(FRAME) {
            let loud = rms(f);
            if self.played > 0.004 {
                let ratio = loud / self.played;
                self.ratios.push_back(ratio);
                if self.ratios.len() > 750 {
                    self.ratios.pop_front();
                }
                if self.ratios.len() >= 25 && self.ratios.len() % 5 == 0 {
                    let mut r: Vec<f32> = self.ratios.iter().copied().collect();
                    let at = r.len() * 6 / 10;
                    self.echo = *r.select_nth_unstable_by(at, f32::total_cmp).1;
                }
            }
            if loud > 0.002 && loud > 3.0 * self.echo * self.played {
                self.open = 12;
            } else if self.open > 0 {
                self.open -= 1;
            }
            if self.open == 0 {
                f.fill(0.0);
            }
        }
        out
    }
}

/// The microphone's transcriber. If it fails, the interview goes on without.
pub struct Own {
    ear: Option<Ear>,
    next: Option<Ear>,
    ids: usize,
    pub gate: Gate,
    /// Samples so far.
    total: usize,
    /// Couldn't be started for this one: not again.
    failed: Option<Lang>,
}

type Start<'a> = &'a dyn Fn(&Path, usize, Lang) -> Result<Ear>;

impl Own {
    pub fn new() -> Own {
        Own { ear: None, next: None, ids: 0, gate: Gate::new(), total: 0, failed: None }
    }

    /// Start, or change to `lang`; returns why it can't go on.
    pub fn step(&mut self, program: &Path, lang: Lang, start: Start, log: &Mutex<Log>) -> Result<()> {
        if self.next.is_none() && self.failed != Some(lang) && self.ear.as_ref().is_none_or(|e| e.lang != lang) {
            match start(program, self.ids, lang) {
                Ok(e) => (self.next, self.failed) = (Some(e), None),
                r => self.without_next(lang, r.map(|_| ()), log)?,
            }
            self.ids += 1;
        }
        if let Some(n) = &mut self.next {
            let ready = log.lock().unwrap().own_ready(n.id, self.total as f64 / RATE);
            if ready {
                if let Some(mut old) = std::mem::replace(&mut self.ear, self.next.take()) {
                    // Its last words still come.
                    std::thread::spawn(move || drop((old.finish(), old)));
                }
            } else {
                let (lang, r) = (n.lang, n.check());
                self.without_next(lang, r, log)?;
            }
        }
        match &mut self.ear {
            Some(e) => e.check(),
            None => Ok(()),
        }
    }

    /// The one that runs goes on, in its language.
    fn without_next(&mut self, lang: Lang, r: Result<()>, log: &Mutex<Log>) -> Result<()> {
        let Err(e) = r else { return Ok(()) };
        if self.ear.is_none() {
            return Err(e);
        }
        (self.next, self.failed) = (None, Some(lang));
        log.lock().unwrap().mine.problem = Some(format!("{e:#}"));
        Ok(())
    }

    pub fn hear(&mut self, s: &[f32]) -> Result<()> {
        let s = self.gate.mine(s);
        self.total += s.len();
        match &self.ear {
            Some(e) if !s.is_empty() => e.send(s.iter().flat_map(|v| v.to_le_bytes()).collect()),
            _ => Ok(()),
        }
    }

    pub fn finish(mut self) {
        if let Some(e) = &mut self.ear {
            let _ = e.finish();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Syllables of noise, about as talk goes up and down.
    fn talk(secs: f32, loud: f32, seed: u32) -> Vec<f32> {
        let mut x = seed;
        (0..(secs * RATE as f32) as usize)
            .map(|i| {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let t = i as f32 / RATE as f32;
                (x as i32 as f32 / i32::MAX as f32) * loud * (0.55 + 0.45 * (t * 25.0 + seed as f32).sin())
            })
            .collect()
    }

    /// Loudspeakers in a room: later, quieter, and with reflections.
    fn room(s: &[f32], gain: f32, late: usize) -> Vec<f32> {
        let mut out = vec![0.0; s.len()];
        for (ms, g) in [(35, 1.0), (52, 0.5), (90, 0.35), (160, 0.15)] {
            let d = (RATE as usize / 1000) * (ms + late);
            for i in d..s.len() {
                out[i] += s[i - d] * g * gain;
            }
        }
        out
    }

    /// The part of `mic` that passes, in seconds `from` to `to`.
    fn passes(system: &[f32], mic: &[f32], from: f32, to: f32) -> f32 {
        let mut g = Gate::new();
        let mut out = vec![];
        for (s, m) in system.chunks(960).zip(mic.chunks(960)) {
            g.plays(s);
            out.extend(g.mine(m));
        }
        let part = &out[(from * RATE as f32) as usize..(to * RATE as f32) as usize];
        part.chunks(FRAME).filter(|f| rms(f) > 0.0).count() as f32 / (part.len() / FRAME) as f32
    }

    #[test]
    fn loudspeakers_are_left_out_and_the_voice_is_not() {
        let quiet = |secs: f32| vec![0.0; (secs * RATE as f32) as usize];
        // They talk for 6 s, then the person, then both.
        let system = [talk(6.0, 0.2, 1), quiet(4.0), talk(4.0, 0.2, 2)].concat();
        for (gain, late) in [(0.02, 0), (0.15, 0), (0.6, 0), (0.15, 230), (0.6, 230)] {
            let mut mic = room(&system, gain, late);
            for (i, v) in talk(4.0, 0.15, 3).into_iter().enumerate() {
                mic[(6.0 * RATE) as usize + i] += v;
            }
            for (i, v) in talk(14.0, 0.001, 4).into_iter().enumerate() {
                mic[i] += v;
            }
            let echo = passes(&system, &mic, 0.0, 5.9);
            assert!(echo < 0.05, "loudspeakers at {gain}: {echo}");
            let own = passes(&system, &mic, 6.5, 10.0);
            assert!(own > 0.95, "the voice at {gain}: {own}");
            let later = passes(&system, &mic, 10.3, 14.0);
            assert!(later < 0.05, "loudspeakers again at {gain}: {later}");
        }
        // With headphones the voice also passes while they talk.
        let mut mic = talk(14.0, 0.001, 4);
        for (i, v) in talk(2.0, 0.15, 5).into_iter().enumerate() {
            mic[(11.0 * RATE) as usize + i] += v;
        }
        let both = passes(&system, &mic, 11.1, 12.9);
        assert!(both > 0.9, "{both}");
    }

    #[test]
    fn no_sound_is_lost_in_between() {
        let mut g = Gate::new();
        assert_eq!(g.mine(&[0.5; 100]).len(), 0);
        assert_eq!(g.mine(&[0.5; 900]), vec![0.5; FRAME]);
        assert_eq!(g.rest.len(), 1000 - FRAME);
    }
}
