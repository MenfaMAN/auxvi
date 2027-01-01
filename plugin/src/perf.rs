//! Measuring, in test builds only (feature `robot`): with a file `perf.on` in the plugin's folder every turn of
//! ours in a frame is written down with how long it took, how long the frame was and what of ours was on the
//! screen. The widget is hidden and shown by turns of some seconds, so that frames with and without it come
//! from the same scene. `perf.tsv`: began, frame, ours (microseconds), state, sound filled (microseconds, calls).

use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::plugin::micros;

const TURN: u64 = 4_000_000;
static ON: AtomicBool = AtomicBool::new(false);
static FILL_MICROS: AtomicU64 = AtomicU64::new(0);
static FILLS: AtomicU64 = AtomicU64::new(0);

pub fn start() {
    ON.store(crate::folder::data().join("perf.on").is_file(), Ordering::Relaxed);
}

/// The widget's turn to be hidden.
pub fn hides_widget() -> bool {
    ON.load(Ordering::Relaxed) && (micros() / TURN) % 2 == 1
}

pub fn filled(nanos: u64) {
    FILL_MICROS.fetch_add(nanos, Ordering::Relaxed);
    FILLS.fetch_add(1, Ordering::Relaxed);
}

/// Each time the game asked for sound: when (microseconds), samples wanted, held before, held after, and how many of
/// those given were silence at the start. `asks.tsv`.
static ASKS: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn asked(held: usize, after: usize, out: &[i16]) {
    if ON.load(Ordering::Relaxed) && let Ok(mut rows) = ASKS.lock() {
        let silent = out.iter().take_while(|sample| **sample == 0).count();
        let _ = writeln!(rows, "{}\t{}\t{held}\t{after}\t{silent}", micros(), out.len());
    }
}

#[derive(Default)]
pub struct Frames {
    before: u64,
    rows: String,
    count: u32,
}

impl Frames {
    /// The turn that began at `began` is over.
    pub fn turn(&mut self, began: u64, nanos: u64, state: &str) {
        if !ON.load(Ordering::Relaxed) {
            return;
        }
        let (sound, calls) = (FILL_MICROS.swap(0, Ordering::Relaxed), FILLS.swap(0, Ordering::Relaxed));
        let _ = writeln!(self.rows, "{began}\t{}\t{:.2}\t{state}\t{:.2}\t{calls}", began.saturating_sub(self.before), nanos as f64 / 1000.0, sound as f64 / 1000.0);
        self.before = began;
        self.count += 1;
        if self.count >= 300 {
            self.count = 0;
            let rows = std::mem::take(&mut self.rows);
            let asks = ASKS.lock().map(|mut asks| std::mem::take(&mut *asks)).unwrap_or_default();
            // Off this thread: writing must not be part of what is measured.
            std::thread::spawn(move || {
                if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(crate::folder::data().join("perf.tsv")) {
                    let _ = file.write_all(rows.as_bytes());
                }
                if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(crate::folder::data().join("asks.tsv")) {
                    let _ = file.write_all(asks.as_bytes());
                }
            });
        }
    }
}
