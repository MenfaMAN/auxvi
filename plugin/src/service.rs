//! SoundCloud and Apple Music: the service's own app on this PC plays, and `desktop` takes its sound as it takes the
//! Spotify app's. The listener signs in and picks in that app. Neither service lets another program show its library.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::paint::{Canvas, Color};
use crate::setup::Row;
use crate::soloist::Now;
use crate::webapi::Entry;

#[derive(Debug, PartialEq)]
pub struct Service {
    /// As `prefs::SOURCES` names it.
    pub name: &'static str,
    /// The program that makes the sound, and the one that has the window.
    pub player: &'static str,
    pub window: &'static str,
    /// What the Store calls the app: the names in Windows' media controls begin with it.
    pub package: &'static str,
    /// Where its volume is noted while it is turned down; also tells the guard whose that is.
    pub note: &'static str,
    pub slider: &'static str,
    pub guard: &'static str,
    /// It has live radio, which takes no pause.
    pub live: bool,
    colour: Color,
    /// What its own app marks the chosen with.
    pub accent: Color,
    /// Its app has its kinds down a side, not along the top.
    pub side: bool,
}

static SERVICES: [Service; 2] = [
    Service { name: "SoundCloud", player: "soundcouch.exe", window: "soundcouch.exe", package: "SoundcloudLtd.SoundCloud-MusicAudio_2xc63xn306dnw", note: "soundcloud-volume.txt", slider: "soundcloud-slider.txt", guard: "soundcloud-volume-guard.txt", live: false, colour: [255, 112, 32, 255], accent: [255, 85, 0, 255], side: false },
    Service { name: "Apple Music", player: "AMPLibraryAgent.exe", window: "AppleMusic.exe", package: "AppleInc.AppleMusicWin_nzyj5cx40ttqa", note: "applemusic-volume.txt", slider: "applemusic-slider.txt", guard: "applemusic-volume-guard.txt", live: true, colour: [250, 70, 110, 255], accent: [0, 145, 255, 255], side: true },
];

/// Which one is the source, counted from 1; 0: none.
static CHOSEN: AtomicUsize = AtomicUsize::new(0);

/// What the station played since the game was started, the newest first, with which service it was.
static LATELY: Mutex<Vec<(usize, Entry)>> = Mutex::new(Vec::new());
const LATELY_MOST: usize = 6;

/// Notes what plays. Called in every frame.
pub fn heard(now: &Now) {
    let Some(which) = index() else {
        return;
    };
    // A live station names itself before its first song: nobody it is by.
    if now.paused || now.title.is_empty() || now.by.trim_matches([' ', '-']).is_empty() {
        return;
    }
    let mut lately = LATELY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    note(&mut lately, which, now);
}

fn note(lately: &mut Vec<(usize, Entry)>, which: usize, now: &Now) {
    let same = |(of, entry): &(usize, Entry)| *of == which && entry.title == now.title && entry.by == now.by;
    if let Some(first) = lately.first_mut().filter(|first| same(first)) {
        // The cover comes a moment after the song.
        if !now.cover.is_empty() && first.1.image != now.cover {
            first.1.image.clone_from(&now.cover);
        }
        return;
    }
    lately.retain(|known| !same(known));
    lately.insert(0, (which, Entry { title: now.title.clone(), by: now.by.clone(), image: now.cover.clone(), ..Entry::default() }));
    lately.truncate(LATELY_MOST);
}

pub fn choose(which: Option<usize>) {
    CHOSEN.store(which.map_or(0, |which| which + 1), Ordering::Relaxed);
}

pub fn index() -> Option<usize> {
    CHOSEN.load(Ordering::Relaxed).checked_sub(1)
}

pub fn chosen() -> Option<&'static Service> {
    index().and_then(get)
}

pub fn get(which: usize) -> Option<&'static Service> {
    SERVICES.get(which)
}

pub fn of_note(note: &Path) -> Option<&'static Service> {
    SERVICES.iter().find(|service| note.file_name().is_some_and(|name| name == service.note))
}

/// A line written for the Spotify app, in the name of the app that is the source.
pub fn named(line: &str) -> String {
    chosen().map_or_else(|| line.to_string(), |service| line.replace("Spotify", service.name))
}

/// Whether a time bar says anything: not where the app tells no times.
pub fn has_times(length: f64) -> bool {
    length > 0.0 || chosen().is_none()
}

impl Service {
    /// Whether what calls itself `id` in Windows' media controls is this app.
    pub fn is_session(&self, id: &str) -> bool {
        id.trim().to_ascii_lowercase().starts_with(&self.package.to_ascii_lowercase())
    }

    /// Its processes among `all`: the one that makes the sound, and all of them. None while its window's program or
    /// that one does not run.
    pub fn among(&self, all: &[(u32, u32, String)]) -> Option<(u32, Vec<u32>)> {
        let of = |program: &str| all.iter().filter(|(.., name)| name.eq_ignore_ascii_case(program)).map(|(pid, ..)| *pid).collect::<Vec<_>>();
        let (players, mut ours) = (of(self.player), of(self.window));
        let root = *players.first().filter(|_| !ours.is_empty())?;
        ours.extend(players);
        ours.sort_unstable();
        ours.dedup();
        Some((root, ours))
    }

    /// What it played before what plays now.
    pub fn lately(&self, now: &Now) -> Vec<Entry> {
        let lately = LATELY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        lately.iter().filter(|(which, entry)| get(*which) == Some(self) && !(entry.title == now.title && entry.by == now.by)).map(|(_, entry)| entry.clone()).collect()
    }

    fn installed(&self) -> bool {
        std::env::var_os("LOCALAPPDATA").is_some_and(|local| Path::new(&local).join("Packages").join(self.package).is_dir())
    }

    /// Opens the app, or its page in the Microsoft Store where it is not on this PC. Gives what to tell the listener.
    pub fn open(&self) -> String {
        let (there, what) = if self.installed() { (true, format!("shell:AppsFolder\\{}!App", self.package)) } else { (false, format!("ms-windows-store://pdp/?PFN={}", self.package)) };
        match crate::desktop::through_the_shell("explorer.exe", &what, 1) {
            Ok(()) if there => format!("Opening {}: play something in it", self.name),
            Ok(()) => format!("{} is not on this PC: its page in the Store is opening", self.name),
            Err(_) => format!("Open the {} app on this PC", self.name),
        }
    }

    /// The first rows of the Settings page.
    pub fn rows(&self, open: bool, take: &str) -> [Row; 2] {
        let state = if open { "Open" } else { "Not open" };
        [
            Row { title: "The app on this PC", state: state.to_string(), about: format!("The station plays what the {} app plays. Sign in there once. {take} opens it.", self.name), good: open },
            Row { title: "Songs and playlists", state: "Picked in the app".to_string(), about: format!("{} shows other programs no library. Pause{} from here.", self.name, if self.live { " works, and next and previous with songs, not live radio," } else { ", next and previous work" }), good: true },
        ]
    }

    /// The source's own sign, nobody's logo: the station's three level bars on its colour.
    pub fn draw_sign(&self, canvas: &mut Canvas, x: f32, y: f32, size: f32) {
        canvas.circle(x + size / 2.0, y + size / 2.0, size / 2.0, self.colour);
        let wide = size * 0.11;
        for (at, tall) in [(0.28, 0.24), (0.445, 0.5), (0.61, 0.34)] {
            let (left, top) = (x + size * at, y + size * (0.5 - tall / 2.0));
            canvas.round([left.round() as i32, top.round() as i32, wide.round() as i32, (size * tall).round() as i32], wide / 2.0, [255, 255, 255, 255]);
        }
    }

    /// The station's tile on the radio menu while this is the source, as a PNG.
    pub fn tile(&self) -> Option<Vec<u8>> {
        crate::ytmusic::tile_of(&|canvas, x, y, size| self.draw_sign(canvas, x, y, size))
    }
}

/// The sign of the source numbered `card` in `prefs::SOURCES`.
pub fn sign_of(card: usize, canvas: &mut Canvas, x: f32, y: f32, size: f32) {
    match card.checked_sub(crate::prefs::SERVICES).and_then(get) {
        Some(service) => service.draw_sign(canvas, x, y, size),
        None if card >= crate::prefs::TUBE_PREMIUM => crate::ytmusic::draw_sign(canvas, x, y, size),
        None => crate::screen::logo(canvas, x, y, size),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apple_musics_sound_is_that_of_its_helper_and_only_while_its_window_runs() {
        let process = |pid: u32, name: &str| (pid, 1, name.to_string());
        let (cloud, apple) = (&SERVICES[0], &SERVICES[1]);
        let all = [process(5, "AppleMusic.exe"), process(9, "amplibraryagent.exe"), process(7, "soundcouch.exe"), process(8, "Spotify.exe")];
        assert_eq!((apple.among(&all), cloud.among(&all)), (Some((9, vec![5, 9])), Some((7, vec![7]))));
        // The helper runs on for a while after the window was closed.
        assert_eq!((apple.among(&all[1..]), cloud.among(&all[..2])), (None, None));
    }

    #[test]
    fn what_was_played_is_kept_once_the_newest_first_with_the_cover_that_came_late() {
        let mut lately = Vec::new();
        let song = |title: &str, cover: &str| Now { title: title.into(), by: "Somebody".into(), cover: cover.into(), ..Now::default() };
        for now in [song("a", ""), song("a", "app:1"), song("a", ""), song("b", "app:2"), song("a", "app:3")] {
            note(&mut lately, 0, &now);
        }
        assert_eq!(lately.iter().map(|(_, entry)| (entry.title.as_str(), entry.image.as_str())).collect::<Vec<_>>(), [("a", "app:3"), ("b", "app:2")]);
        (0..20).for_each(|number| note(&mut lately, 1, &song(&number.to_string(), "")));
        assert_eq!((lately.len(), lately[0].1.title.as_str()), (LATELY_MOST, "19"));
    }

    #[test]
    fn each_app_is_known_by_its_name_in_the_media_controls_and_by_its_note() {
        let ids = ["SoundcloudLtd.SoundCloud-MusicAudio_2xc63xn306dnw!App", "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"];
        for (service, id) in SERVICES.iter().zip(ids) {
            assert!(service.is_session(id) && !service.is_session("Chrome") && !crate::desktop::is_spotify(id));
            assert_eq!(of_note(&Path::new("C:/x").join(service.note)), Some(service));
            assert!(service.tile().is_some());
        }
        assert!(!SERVICES[0].is_session(ids[1]) && of_note(Path::new("C:/x/spotify-app-volume.txt")).is_none());
        assert_eq!(crate::prefs::SOURCES[crate::prefs::SERVICES..], [SERVICES[0].name, SERVICES[1].name]);
    }
}
