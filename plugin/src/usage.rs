//! "What it uses": the page beside "Is it working?" that says what the mod takes of the PC. `mem` counts the memory;
//! here the processor's time is added up, and the figures are put into words.
//!
//! Measured only while somebody looks: every `EVERY`, on a thread of its own that is left out of the count. What is
//! said is the last `OVER` seconds. The parts of the processor's time:
//! - the plugin's own threads, as Windows counts them;
//! - our turn in each of the game's frames, and the handing over of sound, which run on the game's threads: by the clock.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::{desktop, limit, mem};

const EVERY: Duration = Duration::from_secs(2);
const OVER: Duration = Duration::from_secs(10);
/// Not looked at for this long: the next look begins anew.
const STALE: Duration = Duration::from_secs(6);

static TURNS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
static FILLS: AtomicU64 = AtomicU64::new(0);

/// Our turn in one of the game's frames took so long.
pub fn turn(took: Duration) {
    TURNS[0].fetch_add(took.as_nanos() as u64, Ordering::Relaxed);
    TURNS[1].fetch_add(1, Ordering::Relaxed);
}

/// Sound was handed to the game, which took so long.
pub fn filled(took: Duration) {
    FILLS.fetch_add(took.as_nanos() as u64, Ordering::Relaxed);
}

/// The program that plays the music, where that is another one than the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Player {
    /// Nothing runs beside the game.
    #[default]
    Nothing,
    /// The listener's own files: played inside the game.
    Inside,
    /// Spotify's own player, by its process.
    Own(u32),
    /// The unseen browser.
    Browser,
    /// The Spotify app.
    App,
}

/// What was measured. Shares are parts of one core.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Figures {
    pub memory: usize,
    pub pictures: usize,
    pub core: Option<f64>,
    /// Milliseconds of each frame.
    pub frame: Option<f64>,
    pub player: Player,
    pub player_memory: usize,
    pub player_core: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub title: &'static str,
    pub value: String,
    pub about: String,
}

/// How many lines the page has.
pub const LINES: usize = 5;

/// All that was added up at one time, in nanoseconds.
#[derive(Clone, Copy)]
struct Sum {
    at: Instant,
    ours: u64,
    turns: u64,
    frames: u64,
    player: u64,
}

#[derive(Default)]
struct Kept {
    figures: Option<Figures>,
    sums: VecDeque<Sum>,
    threads: HashMap<u32, u64>,
    spent: u64,
    player: Player,
}

impl Kept {
    /// The threads' time so far; one that ended keeps what it had, one that is new counts from now on.
    fn spend(&mut self, threads: &[(u32, u64)]) -> u64 {
        self.spent += threads.iter().map(|(id, time)| self.threads.get(id).map_or(0, |had| time.saturating_sub(*had))).sum::<u64>();
        self.threads = threads.iter().copied().collect();
        self.spent
    }

    /// Takes `sum` in and gives the shares since the oldest that still counts: ours, a frame's milliseconds, the player's.
    fn shares(&mut self, sum: Sum) -> [Option<f64>; 3] {
        if self.sums.back().is_some_and(|last| sum.at.duration_since(last.at) > STALE) {
            self.sums.clear();
        }
        self.sums.push_back(sum);
        while self.sums.len() > 2 && sum.at.duration_since(self.sums[1].at) >= OVER {
            self.sums.pop_front();
        }
        let first = self.sums[0];
        let gone = sum.at.duration_since(first.at).as_nanos() as f64;
        if gone <= 0.0 {
            return [None; 3];
        }
        let frames = sum.frames - first.frames;
        [
            Some((sum.ours - first.ours) as f64 / gone),
            (frames > 0).then(|| (sum.turns - first.turns) as f64 / frames as f64 / 1e6),
            Some(sum.player.saturating_sub(first.player) as f64 / gone),
        ]
    }
}

/// Looked at from the game's thread: gives what is known, and has it measured again when it is time.
#[derive(Default)]
pub struct Watch {
    kept: Arc<Mutex<Kept>>,
    busy: Arc<AtomicBool>,
    asked: Option<Instant>,
}

fn locked(kept: &Mutex<Kept>) -> MutexGuard<'_, Kept> {
    kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Watch {
    pub fn lines(&mut self, player: Player, now: Instant) -> Vec<Line> {
        if self.asked.is_some_and(|at| now.duration_since(at) > STALE) {
            locked(&self.kept).figures = None;
        }
        if self.asked.is_none_or(|at| now.duration_since(at) >= EVERY) && !self.busy.swap(true, Ordering::SeqCst) {
            self.asked = Some(now);
            let (kept, busy) = (self.kept.clone(), self.busy.clone());
            crate::plugin::work(move || {
                measure(&kept, player);
                busy.store(false, Ordering::SeqCst);
            });
        }
        let figures = locked(&self.kept).figures;
        lines(figures.as_ref(), threads_of_the_pc()).to_vec()
    }
}

fn threads_of_the_pc() -> usize {
    static COUNT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *COUNT.get_or_init(|| std::thread::available_parallelism().map_or(1, usize::from))
}

fn measure(kept: &Mutex<Kept>, player: Player) {
    let (outside, threads) = mem::outside_and_times();
    let pids = match player {
        Player::Own(pid) => vec![pid],
        Player::App => desktop::source_pids(),
        _ => Vec::new(),
    };
    let (mut time, mut player_memory) = limit::totals(&pids);
    // The browser is measured by whoever looks after it.
    let browser = (player == Player::Browser).then(limit::takes).flatten();
    if let Some((_, megabytes)) = browser {
        (time, player_memory) = (0, (megabytes as usize) << 20);
    }
    let (turns, frames, fills) = (TURNS[0].load(Ordering::Relaxed), TURNS[1].load(Ordering::Relaxed), FILLS.load(Ordering::Relaxed));
    let mut kept = locked(kept);
    if std::mem::replace(&mut kept.player, player) != player {
        kept.sums.clear();
    }
    let spent = kept.spend(&threads);
    let [core, frame, player_core] = kept.shares(Sum { at: Instant::now(), ours: spent + turns + fills, turns, frames, player: time });
    let player_core = if player == Player::Browser { browser.map(|(core, _)| f64::from(core) / 1000.0) } else { player_core };
    kept.figures = Some(Figures { memory: mem::heap().now + outside.image + outside.stacks, pictures: mem::textures().0, core, frame, player: if player_memory == 0 && player != Player::Inside { Player::Nothing } else { player }, player_memory, player_core });
}

fn megabytes(bytes: usize) -> String {
    match bytes as f64 / 1_048_576.0 {
        small if small < 0.1 => "Under 0.1 MB".to_string(),
        some if some < 10.0 => format!("{some:.1} MB"),
        many => format!("{many:.0} MB"),
    }
}

fn percent(part: f64) -> String {
    match part * 100.0 {
        small if small < 0.01 => "under 0.01%".to_string(),
        some if some < 1.0 => format!("{some:.2}%"),
        many => format!("{many:.1}%"),
    }
}

const MEASURING: &str = "Measuring";

/// The page's lines, on a PC whose processor has `threads`.
pub fn lines(figures: Option<&Figures>, threads: usize) -> [Line; LINES] {
    let line = |title, value: Option<String>, about: String| Line { title, value: value.unwrap_or_else(|| MEASURING.to_string()), about };
    let of_whole = |core: f64| percent(core / threads.max(1) as f64);
    let first = |words: String| words[..1].to_uppercase() + &words[1..];
    let core = figures.and_then(|figures| figures.core);
    let (plays, about) = match figures.map(|figures| figures.player) {
        None => (None, "The program that plays the music."),
        Some(Player::Nothing) => (Some("Not running".to_string()), "No other program plays music for AuxVI right now."),
        Some(Player::Inside) => (Some("None needed".to_string()), "Your own files are played by AuxVI itself: it is in the figures above."),
        Some(player) => {
            let figures = figures.copied().unwrap_or_default();
            let memory = megabytes(figures.player_memory);
            let value = figures.player_core.map_or_else(|| memory.clone(), |core| format!("{memory}, {} of the processor", of_whole(core)));
            let about = match player {
                Player::Own(_) => "Spotify's own small player, beside the game. Not in the figures above.",
                Player::Browser => "The hidden browser that plays the music. Not in the figures above.",
                _ => "The Spotify app on this PC. Not in the figures above.",
            };
            (Some(value), about)
        }
    };
    let about = crate::service::named(about);
    [
        line("Memory", figures.map(|figures| megabytes(figures.memory)), "What AuxVI holds inside the game: covers, lists, fonts and its own file.".to_string()),
        line("Graphics memory", figures.map(|figures| megabytes(figures.pictures)), "The pictures of this panel and the phone app. Tiny ones take their place soon after you close them.".to_string()),
        line("Processor", core.map(|core| first(of_whole(core))), core.map_or_else(|| "All of AuxVI's work, as a share of your whole processor.".to_string(), |core| format!("Of your whole processor, or {} of one of its {threads} threads. Showing this page is part of it.", percent(core)))),
        line("Time in each frame", figures.and_then(|figures| figures.frame).map(|frame| if frame < 0.01 { "Under 0.01 ms".to_string() } else { format!("{frame:.2} ms") }), "How long the game waits for AuxVI. At 60 frames a second, a frame has 16.7 ms.".to_string()),
        line("Music player", plays, about.to_string()),
    ]
}

/// Someone listening through Spotify's own player: for the previews and the tests.
pub fn example() -> Figures {
    Figures { memory: 14_900_000, pictures: 9_434_880, core: Some(0.0131), frame: Some(0.043), player: Player::Own(7), player_memory: 43_000_000, player_core: Some(0.021) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_of_the_last_ten_seconds_and_begins_anew_after_a_pause() {
        let (mut kept, start) = (Kept::default(), Instant::now());
        let sum = |seconds: u64, ours: u64| Sum { at: start + Duration::from_secs(seconds), ours: ours * 1_000_000, turns: seconds * 6_000_000, frames: seconds * 60, player: 0 };
        assert_eq!(kept.shares(sum(0, 0)), [None; 3]);
        let [core, frame, player] = kept.shares(sum(2, 20));
        assert!((core.unwrap() - 0.01).abs() < 1e-9 && (frame.unwrap() - 0.1).abs() < 1e-9 && player == Some(0.0));
        // Busy in the first seconds and idle since: that is forgotten after ten.
        for seconds in [4, 6, 8, 10] {
            kept.shares(sum(seconds, 20));
        }
        assert_eq!(kept.shares(sum(12, 20))[0], Some(0.0));
        assert_eq!(kept.shares(sum(30, 900)), [None; 3]);
    }

    #[test]
    fn a_thread_that_ended_keeps_its_time_and_a_new_one_counts_from_when_it_was_seen() {
        let mut kept = Kept::default();
        assert_eq!(kept.spend(&[(1, 500), (2, 70)]), 0);
        assert_eq!(kept.spend(&[(1, 520), (2, 75), (3, 900)]), 25);
        assert_eq!(kept.spend(&[(3, 910)]), 35);
        assert_eq!(kept.spend(&[(1, 5), (3, 910)]), 35);
    }

    #[test]
    fn nothing_is_said_before_it_is_measured_and_every_line_is_whole() {
        assert!(lines(None, 16).iter().all(|line| line.value == MEASURING && line.about.ends_with('.')));
        let said = lines(Some(&example()), 16).map(|line| line.value);
        assert_eq!(said, ["14 MB", "9.0 MB", "0.08%", "0.04 ms", "41 MB, 0.13% of the processor"]);
        let idle = Figures { core: Some(0.0), frame: Some(0.001), pictures: 64, player: Player::Nothing, ..example() };
        assert_eq!(lines(Some(&idle), 16).map(|line| line.value)[1..], ["Under 0.1 MB", "Under 0.01%", "Under 0.01 ms", "Not running"]);
    }

    #[test]
    fn work_on_a_thread_of_ours_is_measured() {
        let kept = Mutex::new(Kept::default());
        let stop = Arc::new(AtomicBool::new(false));
        let until = stop.clone();
        let busy = std::thread::spawn(move || {
            while !until.load(Ordering::Relaxed) {
                std::hint::spin_loop();
            }
        });
        measure(&kept, Player::Own(std::process::id()));
        std::thread::sleep(Duration::from_millis(600));
        measure(&kept, Player::Own(std::process::id()));
        stop.store(true, Ordering::Relaxed);
        busy.join().unwrap();
        let figures = locked(&kept).figures.unwrap();
        assert!(figures.core.unwrap() > 0.3 && figures.player_core.unwrap() > 0.3 && figures.player_memory > 1_000_000 && figures.memory > 100_000, "{figures:?}");
    }
}
