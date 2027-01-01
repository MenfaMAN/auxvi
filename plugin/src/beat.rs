//! Where the beats of the music are, found in the sound on its way to the game's radio.
//!
//! Only the lowest notes are looked at, where a drum's kick and the bass are. A beat is a moment at which they become
//! louder much faster than they have of late. A few sums for each sample, and nothing at all while nobody asks (`ON`).

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const RATE: f32 = 48_000.0;
/// Notes above this are left out, in hertz.
const LOWEST: f32 = 120.0;
/// The loudness is taken this often: every 10 ms.
const STEP: usize = 480;
/// What is usual is taken from this many steps: 1.5 s.
const USUAL: usize = 150;
/// Two beats are at least this many steps apart: 250 ms, which is 240 beats a minute.
const APART: usize = 25;
/// A rise counts from this many times the usual one on, and from this much of the full loudness on.
const TIMES: f32 = 4.0;
const LEAST: f32 = 0.004;
/// And from this part of the strongest of late on: what is weaker is the bass between two kicks.
const OF_STRONGEST: f32 = 0.5;
/// What the strongest has left after each step: half after 3 s.
const FADES: f32 = 0.9977;

/// Somebody wants the beats.
pub static ON: AtomicBool = AtomicBool::new(false);
/// The last beat: its number in the upper half, how strong it was in the lower, as an f32's bits.
static LAST: AtomicU64 = AtomicU64::new(0);
static EAR: Mutex<Option<Ear>> = Mutex::new(None);

#[derive(Default)]
pub struct Ear {
    low: [f32; 2],
    sum: f32,
    count: usize,
    before: f32,
    rises: VecDeque<f32>,
    since: usize,
    strongest: f32,
}

impl Ear {
    /// Takes stereo samples in; gives for each beat in them where it was, in frames, and its strength, 0 to 1.
    pub fn hear(&mut self, samples: &[i16]) -> Vec<(usize, f32)> {
        let follow = 1.0 - (-std::f32::consts::TAU * LOWEST / RATE).exp();
        let mut beats = Vec::new();
        for (number, pair) in samples.chunks_exact(2).enumerate() {
            let both = (f32::from(pair[0]) + f32::from(pair[1])) / 65_536.0;
            // Two in a row: what is higher goes away twice as fast.
            self.low[0] += follow * (both - self.low[0]);
            self.low[1] += follow * (self.low[0] - self.low[1]);
            self.sum += self.low[1] * self.low[1];
            self.count += 1;
            if self.count == STEP {
                let loud = (self.sum / STEP as f32).sqrt();
                (self.sum, self.count) = (0.0, 0);
                if let Some(strength) = self.step(loud) {
                    beats.push((number, strength));
                }
            }
        }
        beats
    }

    fn step(&mut self, loud: f32) -> Option<f32> {
        let rise = (loud - self.before).max(0.0);
        // A kick grows over two or three steps: the loudness before it is held a little.
        self.before = if loud > self.before { self.before + 0.6 * (loud - self.before) } else { self.before + 0.25 * (loud - self.before) };
        let usual = self.rises.iter().sum::<f32>() / self.rises.len().max(1) as f32;
        self.rises.push_back(rise);
        if self.rises.len() > USUAL {
            self.rises.pop_front();
        }
        self.since = self.since.saturating_add(1);
        self.strongest = rise.max(self.strongest * FADES);
        // The first quarter of a second only learns what is usual.
        if self.rises.len() < APART || self.since < APART || rise < LEAST || rise < TIMES * usual || rise < OF_STRONGEST * self.strongest {
            return None;
        }
        self.since = 0;
        Some((rise / 0.12).sqrt().clamp(0.3, 1.0))
    }
}

/// The station's sound as the game is given it, for the listener's own radio. On the game's sound thread: never waits.
pub fn heard(samples: &[i16]) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(mut ear) = EAR.try_lock()
        && let Some((_, strength)) = ear.get_or_insert_default().hear(samples).last()
    {
        let number = (LAST.load(Ordering::Relaxed) >> 32) + 1;
        LAST.store(number << 32 | u64::from(strength.to_bits()), Ordering::Release);
    }
}

/// The last beat's number and strength.
pub fn last() -> (u32, f32) {
    let last = LAST.load(Ordering::Acquire);
    ((last >> 32) as u32, f32::from_bits(last as u32))
}

/// Beats are wanted from now on, or no longer.
pub fn want(on: bool) {
    if ON.swap(on, Ordering::Relaxed) != on
        && let Ok(mut ear) = EAR.lock()
    {
        *ear = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `seconds` of a kick every `every` seconds over a held bass note and a high one.
    fn music(seconds: f32, every: f32, kick: f32) -> Vec<i16> {
        let tone = |at: f32, hertz: f32| (std::f32::consts::TAU * hertz * at).sin();
        (0..(seconds * RATE) as usize)
            .flat_map(|frame| {
                let at = frame as f32 / RATE;
                let since = at % every;
                let sample = 0.08 * tone(at, 55.0) + 0.2 * tone(at, 900.0) + kick * tone(since, 60.0) * (-since * 14.0).exp();
                [(sample * 30_000.0) as i16; 2]
            })
            .collect()
    }

    fn beats(samples: &[i16]) -> Vec<f32> {
        let mut ear = Ear::default();
        // In pieces, as the game asks for them.
        samples.chunks(1024).enumerate().flat_map(|(piece, part)| ear.hear(part).into_iter().map(move |(frame, _)| (piece * 512 + frame) as f32 / RATE).collect::<Vec<_>>()).collect()
    }

    #[test]
    fn every_kick_is_a_beat_and_nothing_else_is() {
        for every in [0.4, 0.5, 0.7] {
            let found: Vec<f32> = beats(&music(12.0, every, 0.5)).into_iter().filter(|at| *at > 1.0).collect();
            let there = (11.0 / every) as usize;
            assert!(found.len().abs_diff(there) <= 1, "every {every}: {} of {there}", found.len());
            assert!(found.iter().all(|at| at % every < 0.06), "every {every}: {found:?}");
        }
    }

    #[test]
    fn silence_and_a_held_note_have_none() {
        assert!(beats(&vec![0; 480_000]).is_empty());
        assert!(beats(&music(10.0, 0.5, 0.0)).into_iter().all(|at| at < 0.6));
    }

    /// `AUXVI_SONG=<raw 48 kHz stereo i16>`: prints the beats and how far apart they mostly are.
    #[test]
    #[ignore]
    fn a_song() {
        let bytes = std::fs::read(std::env::var("AUXVI_SONG").unwrap()).unwrap();
        let samples: Vec<i16> = bytes.chunks_exact(2).map(|two| i16::from_le_bytes([two[0], two[1]])).collect();
        let began = std::time::Instant::now();
        let found = beats(&samples);
        let took = began.elapsed();
        let mut apart: Vec<f32> = found.windows(2).map(|two| two[1] - two[0]).collect();
        apart.sort_by(f32::total_cmp);
        let length = samples.len() as f32 / 2.0 / RATE;
        println!("{} beats in {length:.0} s; apart {:.2} / {:.2} / {:.2} s (a quarter, half, three quarters below); {:.3} % of one core", found.len(), apart[apart.len() / 4], apart[apart.len() / 2], apart[apart.len() * 3 / 4], took.as_secs_f32() / length * 100.0);
        println!("{:?}", &found[..found.len().min(40)]);
    }
}
