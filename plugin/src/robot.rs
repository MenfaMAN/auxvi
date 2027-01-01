//! A test game played by a script: with a file `robot.on` in the plugin's folder the game and the plugin see
//! one pad, whose buttons are the steps written into `robot.txt`, and no real pad or keyboard at all. So a test
//! runs beside someone who plays on the same PC. Only in builds with the feature `robot`.

use std::sync::atomic::{AtomicBool, AtomicI16, AtomicU16, AtomicU32, Ordering};
use std::time::Duration;

static ON: AtomicBool = AtomicBool::new(false);
static BUTTONS: AtomicU16 = AtomicU16::new(0);
/// Left and right trigger, 0 or 255.
static TRIGGERS: [AtomicU16; 2] = [AtomicU16::new(0), AtomicU16::new(0)];
/// The right stick and the left one, up being more in the second of each.
static STICK: [AtomicI16; 4] = [const { AtomicI16::new(0) }; 4];
static PACKET: AtomicU32 = AtomicU32::new(1);
const NAMES: [(&str, u16); 14] = [("up", 1), ("down", 2), ("left", 4), ("right", 8), ("start", 0x10), ("view", 0x20), ("ls", 0x40), ("rs", 0x80), ("lb", 0x100), ("rb", 0x200), ("a", 0x1000), ("b", 0x2000), ("x", 0x4000), ("y", 0x8000)];

/// With the word `steam` in `robot.on` the buttons go to a Steam Controller made up in the runner's SDL instead.
static STEAM: std::sync::OnceLock<crate::virtual_pad::Pad> = std::sync::OnceLock::new();
/// The pad is read as 0.11.0 read it: the step `old` switches it on, `new` off.
static AS_BEFORE: AtomicBool = AtomicBool::new(false);

pub fn as_before() -> bool {
    AS_BEFORE.load(Ordering::Relaxed)
}

/// The same press on the Steam Controller.
fn on_steam(pad: &crate::virtual_pad::Pad, name: &str, down: bool) {
    const BUTTONS: [(&str, i32); 14] = [("a", 0), ("b", 1), ("x", 2), ("y", 3), ("view", 4), ("start", 6), ("ls", 7), ("rs", 8), ("lb", 9), ("rb", 10), ("up", 11), ("down", 12), ("left", 13), ("right", 14)];
    const AXES: [(&str, i32, i16); 8] = [("wup", 1, -32000), ("wdown", 1, 32000), ("wleft", 0, -32000), ("wright", 0, 32000), ("rup", 3, -32000), ("rdown", 3, 32000), ("rleft", 2, -32000), ("rright", 2, 32000)];
    if let Some((_, number)) = BUTTONS.iter().find(|(known, _)| *known == name) {
        pad.button(*number, down);
    } else if let Some((_, axis, value)) = AXES.iter().find(|(known, ..)| *known == name) {
        pad.axis(*axis, if down { *value } else { 0 });
    } else if let Some(side) = ["lt", "rt"].iter().position(|known| *known == name) {
        pad.axis(4 + side as i32, if down { i16::MAX } else { i16::MIN });
    }
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// The packet's number, the buttons and the triggers.
pub fn state() -> (u32, u16, [u8; 2]) {
    (PACKET.load(Ordering::Relaxed), BUTTONS.load(Ordering::Relaxed), [0, 1].map(|side| TRIGGERS[side].load(Ordering::Relaxed) as u8))
}

pub fn stick() -> [i16; 2] {
    [0, 1].map(|axis| STICK[axis].load(Ordering::Relaxed))
}

pub fn left_stick() -> [i16; 2] {
    [2, 3].map(|axis| STICK[axis].load(Ordering::Relaxed))
}

fn set(name: &str, down: bool) {
    if let Some(pad) = STEAM.get() {
        return on_steam(pad, name, down);
    }
    if let Some((_, bit)) = NAMES.iter().find(|(known, _)| *known == name) {
        if down { BUTTONS.fetch_or(*bit, Ordering::Relaxed) } else { BUTTONS.fetch_and(!bit, Ordering::Relaxed) };
    } else if let Some(side) = ["lt", "rt"].iter().position(|known| *known == name) {
        TRIGGERS[side].store(if down { 255 } else { 0 }, Ordering::Relaxed);
    }
    const PUSHED: [(&str, usize, i16); 8] = [("wup", 3, 32000), ("wdown", 3, -32000), ("wleft", 2, -32000), ("wright", 2, 32000), ("rup", 1, 32000), ("rdown", 1, -32000), ("rleft", 0, -32000), ("rright", 0, 32000)];
    if let Some((_, axis, value)) = PUSHED.iter().find(|(known, ..)| *known == name) {
        STICK[*axis].store(if down { *value } else { 0 }, Ordering::Relaxed);
    }
    PACKET.fetch_add(1, Ordering::Relaxed);
}

/// Steps: `a:120` pressed so many milliseconds, `+left` held from now on, `-left` let go, `wait:500`.
fn play(steps: &str) {
    for step in steps.split_whitespace() {
        if let Some(name) = step.strip_prefix('+') {
            set(name, true);
        } else if let Some(name) = step.strip_prefix('-') {
            set(name, false);
        } else if step == "old" || step == "new" {
            AS_BEFORE.store(step == "old", Ordering::Relaxed);
            crate::vicehook::log(&format!("robot: the pad is read the {step} way"));
        } else {
            let (name, ms) = step.split_once(':').unwrap_or((step, "120"));
            let time = Duration::from_millis(ms.parse().unwrap_or(120));
            if name != "wait" {
                set(name, true);
            }
            std::thread::sleep(time);
            if name != "wait" {
                set(name, false);
                std::thread::sleep(Duration::from_millis(120));
            }
        }
    }
}

/// Vodka Continued's Native renderer reads a pad only while its window is in front. The test's window never is, so there the runner is told
/// that it is. (Start it with `--controller-only`, or it takes the mouse as well.)
mod in_front {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowExW(parent: *mut c_void, after: *mut c_void, class: *const u16, title: *const u16) -> *mut c_void;
        fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
    }

    static REAL: AtomicUsize = AtomicUsize::new(0);
    static AT: AtomicUsize = AtomicUsize::new(0);
    static OURS: AtomicUsize = AtomicUsize::new(0);

    fn games() -> *mut c_void {
        let class: Vec<u16> = "sgaWindowClass\0".encode_utf16().collect();
        let mut window = std::ptr::null_mut();
        loop {
            window = unsafe { FindWindowExW(std::ptr::null_mut(), window, class.as_ptr(), std::ptr::null()) };
            let mut process = 0;
            if window.is_null() || { unsafe { GetWindowThreadProcessId(window, &mut process) }; process == std::process::id() } {
                return window;
            }
        }
    }

    extern "system" fn foreground() -> *mut c_void {
        if OURS.load(Ordering::Relaxed) == 0 {
            OURS.store(games() as usize, Ordering::Relaxed);
        }
        OURS.load(Ordering::Relaxed) as *mut c_void
    }

    pub fn say_so() -> bool {
        crate::hold::is_loaded("hustler_game.dll")
            && unsafe {
                crate::hold::import(c"GetForegroundWindow").is_some_and(|place| {
                    crate::hold::put(place, foreground as extern "system" fn() -> *mut c_void as usize, &REAL, &AT);
                    AT.load(Ordering::SeqCst) != 0
                })
            }
    }
}

pub fn start() {
    // The helpers load this library too, before the game does anything: only the game has a robot.
    let game = std::env::current_exe().is_ok_and(|exe| exe.file_name().is_some_and(|name| ["vodka.exe", "vodka-continued.exe", "larp.exe", "victory-amd.exe", "tequila.exe", "clancy.exe", "darner.exe"].iter().any(|game| name.eq_ignore_ascii_case(game))));
    let folder = crate::folder::data();
    if !game || !folder.join("robot.on").is_file() {
        return;
    }
    let steam = std::fs::read_to_string(folder.join("robot.on")).is_ok_and(|word| word.trim() == "steam");
    ON.store(!steam, Ordering::SeqCst);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(6));
        if steam {
            // The runner loads its SDL some time after the plugin is there.
            let made = (0..600).find_map(|_| {
                let pad = crate::virtual_pad::Pad::attach();
                if pad.is_none() {
                    std::thread::sleep(Duration::from_millis(500));
                }
                pad.map(|pad| STEAM.set(pad).is_ok())
            });
            crate::vicehook::log(&format!("robot: a Steam Controller made up in the runner's SDL: {made:?}"));
        }
        crate::vicehook::log(&format!("robot: the buttons are a script's: {:?}", crate::hold::install()));
        crate::vicehook::log(&format!("robot: the runner takes its window for the one in front: {}", in_front::say_so()));
        while !crate::plugin::SHUTDOWN.load(Ordering::SeqCst) {
            if let Ok(steps) = std::fs::read_to_string(folder.join("robot.txt")) {
                let _ = std::fs::remove_file(folder.join("robot.txt"));
                play(&steps);
                let _ = std::fs::write(folder.join("robot.done"), steps);
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    });
}
