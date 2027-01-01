//! The Spotify station in the game: its lines on the radio menu, the pad and the keys while it is tuned in,
//! and the subtitle line. The sound and the link to Spotify are `sound`: the own player, or until that is
//! set up the Spotify app on this PC.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::browse::{Asked, Browser, Key, SETTINGS};
use crate::catch::{self, Catch};
use crate::check::At;
use crate::checker::{Checker, Station};
use crate::config::Config;
use crate::connect::Connect;
use crate::cues::{self, Cue};
use crate::audio::RATE;
use crate::keys::{self, Keyboard};
use crate::paint::clock;
use crate::covers::Covers;
use crate::glass::Did;
use crate::free::{self, Free};
use crate::phone::Phone;
use crate::larp::sprite::Picture;
use crate::library::{Library, Source};
use crate::plugin::{FIRST, LINE, LOCAL_TUNED, RADIO, SPOTIFY_GAIN, SPOTIFY_TUNED};
use crate::sound::Sound;
use crate::prefs::{self, Prefs};
use crate::remote::{Remote, Way};
use crate::screen::{self, HEIGHT, Hints, Look, Screen, WIDTH};
use crate::soloist::{App, Link, Now};
use crate::{browse, folder, larp, listen, subtitles, vicehook, ytmusic};
use crate::grid;
use crate::stay::{self, Act, Stay};
use crate::update::Updates;

const UPDATE_EVERY: Duration = Duration::from_millis(100);
/// The radio menu is surely on screen this long after its button went down.
const MENU_STANDS: Duration = Duration::from_millis(500);
/// The radio off for this long is off: while it changes the station it says nothing for a moment.
const OFF_AFTER: Duration = Duration::from_millis(400);
const SAID_FOR: Duration = Duration::from_millis(2200);
/// What a press for the song on the game's radio came to: a title and an artist take longer to read.
const SAVED_FOR: Duration = Duration::from_millis(4500);
const LINE_SHORTEST: f64 = 300.0;
const LINE_LONGEST: f64 = 30_000.0;
/// Debug: a file with `spotify` in it tunes the car in to this station.
const TUNE_FILE: &str = "tune.txt";
/// Letters of the song's name on the radio menu's own line: more would wrap into the panel.
const TITLE_LETTERS: usize = 40;
/// The rows of the settings that are the account's: the player's and the library's.
/// The most rows the account has on the Settings page: see `Car::account_rows`.
const ACCOUNT_ROWS: usize = 2;
/// The demo's name for the car's own player among its made-up devices.
const DEMO_DEVICE: &str = "GTA VI car radio";

/// Said to a listener who presses play with nothing to hear it on; while the headphones they own are put on
/// for them; and when that, or tuning them, did not work.
pub const NO_HEADPHONES: &str = "Buy headphones first";
pub const NO_RADIO: &str = "No radio here: buy headphones";
pub const PUTTING_ON: &str = "Putting your headphones on";
pub const PUT_THEM_ON: &str = "Put your headphones on first";
pub const NOT_TUNED: &str = "Your headphones could not be tuned";

pub struct Car {
    /// The station that is listened to, or was last: Spotify's, or that of the listener's own files.
    hash: u32,
    /// Both of them (0: there is none), and which of them the radio was on at the last look.
    hashes: [u32; 2],
    tuned_to: Option<u32>,
    /// Where the listener is in the other one's panel, and the lists of their own files.
    other: Option<Browser>,
    local_library: Option<Arc<Library>>,
    sound: Arc<Sound>,
    library: Arc<Library>,
    /// Given the cover the Spotify app shows for what it plays.
    covers: Arc<Covers>,
    /// Where the listener is in the library, under the radio menu.
    browser: Browser,
    /// None when nothing can be painted (the PC has none of the fonts): the radio menu's lines remain.
    screen: Option<Screen>,
    /// The pictures the game holds of the screen's layers, and which painting of each it has.
    pictures: [Option<(Picture, u32)>; screen::PANELS],
    /// The same of the widget over the map.
    widget: Option<(Picture, u32)>,
    /// The radio menu was open on this station at the last frame.
    shown: bool,
    subtitles: bool,
    can_say: bool,
    tuned: bool,
    /// When a radio that is on was last seen to play the station to the player; and whether that is a car's.
    on_at: Option<Instant>,
    in_car: bool,
    /// The widget over the map was on screen at the last frame.
    widget_shown: bool,
    updated_at: Option<Instant>,
    /// What the radio menu's lines were last written for.
    named: Option<(String, bool, u8, Link, App)>,
    /// Since when the radio menu is held open.
    menu_since: Option<Instant>,
    /// What was last seen playing, to say what comes next.
    seen: Option<(String, bool)>,
    said_until: Option<Instant>,
    cues: (String, Vec<Cue>),
    /// The words of songs, and whether those of the song that plays are still being looked for.
    lyrics: crate::lyrics::Lyrics,
    awaited: bool,
    line: Option<usize>,
    handle: u32,
    /// `demo = yes`: what is made out to be playing, and since when it has run on from its place.
    demo: Option<(Now, Instant)>,
    /// The account's side of the settings: what is connected, and the steps to connect the rest.
    connect: Connect,
    /// The radio menu was open on the station once since the game started.
    landed: bool,
    /// Debug: the last key pressed was one that stands in for a button of the pad.
    stood_in: bool,
    /// What was just done, said at the foot of the panel until then.
    toast: Option<(String, Instant)>,
    /// What the listener set on the settings, and the file it is kept in.
    prefs: Prefs,
    prefs_file: std::path::PathBuf,
    /// The app on the game's phone; made when it is first wanted.
    phone: Option<Phone>,
    /// The player's side of Spotify: shuffle and repeat, the queue, the devices. Asked on its own thread.
    remote: Arc<Remote>,
    /// When the panel is on screen, and what the D-pad, A and B do in it.
    stay: Stay,
    /// The song a station of the game's plays, saved to the Liked Songs.
    catch: Catch,
    /// The runner's ways of reading the buttons that are answered by `hold`, once that was tried; and
    /// whether something is asked of it.
    ways: Option<crate::hold::Ways>,
    telling: bool,
    /// The headphones on their way to the player's ears, and what plays once they are on.
    putting_on: Option<(larp::ears::PuttingOn, Asked)>,
    /// What the settings' page "Is it working?" says.
    checker: Checker,
    usage: crate::usage::Watch,
    /// The car dances: the last beat it was given, and what became of that.
    dancing: bool,
    /// The car the player got out of, and whether it is heard playing the station.
    left: larp::left::Left,
    left_plays: bool,
    beat: u32,
    hop: Option<larp::hop::Hop>,
    /// The station's line on the radio menu as it was last logged, and whether it could be written.
    menu_line: (String, bool),
    /// With YouTube Music as the source: its library; whether its side runs yet (it is started when it is
    /// first chosen).
    tube_library: Arc<Library>,
    window_runs: bool,
    /// YouTube's lists are looked after.
    tube_lists_run: bool,
    /// The same for Spotify without Premium.
    free: Arc<Free>,
    free_library: Arc<Library>,
    free_runs: bool,
    /// Whether SoundCloud's and Apple Music's sides run yet; and their library, which is none.
    service_runs: [bool; 2],
    no_library: Arc<Library>,
    /// A newer release of the plugin.
    updates: Arc<Updates>,
}

impl Car {
    #[allow(clippy::too_many_arguments)]
    pub fn new(hashes: [u32; 2], sound: Arc<Sound>, library: Arc<Library>, covers: Arc<Covers>, can_say: bool, demo: bool, connect: Connect, prefs: Prefs, prefs_file: std::path::PathBuf) -> Car {
        // A page of the panel is painted beside the game's thread, not on it.
        let mut screen = Screen::new(covers.clone());
        if let Some(screen) = &mut screen {
            screen.paint_apart(|run| crate::plugin::work(run));
        }
        if screen.is_none() {
            vicehook::log("Spotify: none of the fonts we draw with is on this PC: no library on screen, only the radio menu's lines");
        }
        // Asked for now, the lists are there when the radio menu is first opened.
        for source in [Source::Playlists, Source::Shows, Source::Albums] {
            library.get(&source);
        }
        library.recent();
        let browser = Browser::on(0, ACCOUNT_ROWS + prefs::ROWS);
        SPOTIFY_GAIN.store(prefs.gain().to_bits(), Ordering::SeqCst);
        let remote = Arc::new(if demo {
            // What follows the song the demo makes out to play.
            let next = crate::demo::lists().into_iter().filter(|(source, _)| matches!(source, Source::Tracks(_))).flat_map(|(_, rows)| rows).skip(1).take(8).collect();
            Remote::demo(next, DEMO_DEVICE)
        } else {
            Remote::new(library.clone(), Some(sound.own().clone()), vicehook::log)
        });
        if !demo {
            let remote = remote.clone();
            crate::plugin::work(move || remote.run(&crate::plugin::SHUTDOWN));
        }
        let catch = Catch::new(library.clone(), vicehook::log);
        let tube_library = Arc::new(sound.tube_itself().map_or_else(Library::none, |tube| Library::of_tube(tube.clone(), vicehook::log)));
        let free = Arc::new(Free::new(folder::data(), vicehook::log));
        let free_library = Arc::new(Library::of_free(free.clone(), vicehook::log));
        if let Some(tube) = sound.tube_itself() {
            tube.and_free(free.clone());
        }
        let local_library = sound.local_itself().map(|local| Arc::new(Library::of_local(local.clone(), vicehook::log)));
        if let Some(library) = local_library.clone() {
            crate::plugin::work(move || library.run(&crate::plugin::SHUTDOWN));
        }
        let mut car = Car { hashes, tuned_to: None, other: None, local_library, updates: Arc::default(), free, free_library, free_runs: false, hash: hashes[0], sound, library, covers, browser, screen, pictures: [None; screen::PANELS], widget: None, on_at: None, in_car: false, widget_shown: false, shown: false, subtitles: prefs.episodes() || prefs.songs(), can_say, tuned: false, updated_at: None, named: None, menu_since: None, seen: None, said_until: None, cues: Default::default(), lyrics: crate::lyrics::Lyrics::new(folder::data().join("lyrics"), vicehook::log), awaited: false, line: None, handle: 0, demo: demo.then(|| (crate::demo::first(), Instant::now())), connect, landed: false, stood_in: false, toast: None, prefs, prefs_file, phone: None, remote, stay: Stay::default(), catch, ways: None, telling: false, putting_on: None, checker: Checker::default(), usage: Default::default(), dancing: false, left: Default::default(), left_plays: false, beat: 0, hop: None, menu_line: Default::default(), tube_library, window_runs: false, tube_lists_run: false, service_runs: [false; 2], no_library: Arc::new(Library::none()) };
        car.take_source();
        car
    }

    /// Takes the source the listener chose. The YouTube Music window's side is started when it is first
    /// chosen, so that nothing of it runs for those who stay with Spotify.
    fn take_source(&mut self) {
        let window = self.prefs.window() && self.demo.is_none();
        self.sound.take_window(window);
        let free = self.prefs.free() && self.demo.is_none() && self.sound.tube_itself().is_some();
        let before = (ytmusic::chosen(), self.sound.is_free());
        self.sound.take_free(free);
        let was = crate::service::index();
        self.sound.take_service(self.prefs.service().filter(|_| self.demo.is_none()));
        crate::service::choose(self.sound.service());
        if was != crate::service::index()
            && let Some(screen) = &mut self.screen
        {
            screen.anew();
        }
        if let Some(which) = self.sound.service_chosen()
            && !std::mem::replace(&mut self.service_runs[which], true)
        {
            let (running, capturing) = (self.sound.services_themselves()[which].clone(), self.sound.services_themselves()[which].clone());
            crate::plugin::work(move || running.run(&crate::plugin::SHUTDOWN));
            crate::plugin::work(move || capturing.capture(&crate::plugin::SHUTDOWN));
        }
        crate::limit::choose(self.prefs.player);
        ytmusic::CHOSEN.store(self.sound.is_window(), Ordering::Relaxed);
        free::choose(free);
        if before != (self.sound.is_window(), free)
            && let Some(tube) = self.sound.tube_itself()
        {
            tube.leave();
        }
        let rows = self.account_rows() + prefs::ROWS;
        if std::mem::replace(&mut self.browser.settings, rows) != rows {
            self.browser.setting = 0;
        }
        self.browser.only(if free { &browse::FREE } else if self.sound.service().is_some() { &browse::NO_LIBRARY } else { &browse::ORDER });
        if free && !std::mem::replace(&mut self.free_runs, true) {
            let library = self.free_library.clone();
            crate::plugin::work(move || library.run(&crate::plugin::SHUTDOWN));
            self.free_library.get(&Source::Playlists);
        }
        let unseen = self.sound.tube().is_some();
        if unseen && !std::mem::replace(&mut self.window_runs, true) {
            self.run_window();
        }
        if !self.sound.is_window() || std::mem::replace(&mut self.tube_lists_run, true) {
            return;
        }
        let library = self.tube_library.clone();
        crate::plugin::work(move || library.run(&crate::plugin::SHUTDOWN));
        for source in [Source::Playlists, Source::Shows, Source::Albums, Source::Recent] {
            self.tube_library.get(&source);
        }
    }

    /// Starts what looks after the unseen browser and its sound.
    fn run_window(&self) {
        if let Some(side) = self.sound.window_itself() {
            let (running, capturing) = (side.clone(), side.clone());
            crate::plugin::work(move || running.run(&crate::plugin::SHUTDOWN));
            crate::plugin::work(move || capturing.capture(&crate::plugin::SHUTDOWN));
        }
        if let Some(tube) = self.sound.tube().cloned() {
            crate::plugin::work(move || tube.run(&crate::plugin::SHUTDOWN));
        }
    }

    /// The radio went to the other station of ours: the panel, the widget and the buttons are that one's. What plays
    /// on the one that was left stays as it is.
    fn take_station(&mut self, local: bool) {
        self.hash = self.hashes[usize::from(local)];
        self.sound.take_local(local);
        crate::local::choose(local);
        crate::service::choose(self.sound.service());
        ytmusic::CHOSEN.store(self.sound.is_window(), Ordering::Relaxed);
        let rows = self.account_rows() + self.settings().len();
        let mut next = self.other.take().unwrap_or_else(|| {
            let mut fresh = Browser::on(browse::HOME, rows);
            fresh.on_now = false;
            fresh
        });
        next.settings = rows;
        next.only(if local { &browse::LOCAL } else if self.sound.is_free() { &browse::FREE } else if self.sound.service().is_some() { &browse::NO_LIBRARY } else { &browse::ORDER });
        self.other = Some(std::mem::replace(&mut self.browser, next));
        // What was said for the station before is not left standing over this one.
        self.take_off();
        (self.named, self.seen, self.toast, self.said_until) = (None, None, None, None);
        self.cues = Default::default();
        if let Some(screen) = &mut self.screen {
            screen.anew();
        }
        vicehook::log(if local { "the panel is now of My music" } else { "the panel is now of Spotify" });
    }

    /// The library that is browsed: the listener's own on Spotify, or none.
    fn lists(&self) -> Arc<Library> {
        if let Some(library) = self.local_library.as_ref().filter(|_| self.sound.local().is_some()) {
            library.clone()
        } else if self.sound.is_window() {
            self.tube_library.clone()
        } else if self.sound.is_free() {
            self.free_library.clone()
        } else if self.sound.service().is_some() {
            self.no_library.clone()
        } else {
            self.library.clone()
        }
    }

    /// The player's side, for the panel and the phone.
    fn side(&self) -> Arc<crate::remote::View> {
        if let Some(local) = self.sound.local() {
            return local.view();
        }
        self.sound.tube().map_or_else(|| self.remote.view(), |tube| tube.view())
    }

    /// How many rows the account has at the head of the Settings page: one leads through Spotify Premium.
    fn account_rows(&self) -> usize {
        if self.sound.is_window() || self.sound.is_free() || self.sound.service().is_some() || self.sound.local().is_some() { ACCOUNT_ROWS } else { 1 }
    }

    /// The settings among the rows of the Settings page, and how many rows there are in all.
    fn settings(&self) -> Vec<usize> {
        if self.sound.local().is_some() { prefs::LOCAL_ROWS.to_vec() } else { (0..prefs::ROWS).collect() }
    }

    /// A browser of the library, on the kind numbered `tab`.
    fn browser_on(&self, tab: usize) -> Browser {
        let mut browser = Browser::on(tab, self.account_rows() + self.settings().len());
        browser.only(self.browser.kinds);
        browser
    }

    /// With the unseen browser as the source: shuffle, repeat and the devices are its own. None: it is done as for
    /// any source.
    fn ask_tube(&self, asked: &Asked) -> Option<String> {
        let tube = self.sound.tube()?;
        match asked {
            Asked::Chip(crate::modes::SHUFFLE) | Asked::Shuffle => Some(tube.flip_shuffle()),
            Asked::Chip(_) => Some(tube.step_repeat()),
            Asked::Device(_) => Some("It plays in this car".to_string()),
            Asked::Pause if tube.now().uri.is_empty() => Some("Pick something to play".to_string()),
            Asked::Add if self.sound.is_free() => Some(self.free.add(crate::clipboard::text().as_deref())),
            Asked::Add => Some(tube.add_link(crate::clipboard::text().as_deref())),
            Asked::Play { .. } | Asked::Pause | Asked::Setting(_) | Asked::Choose(_) | Asked::Nothing => None,
        }
    }

    /// The same with the listener's own files.
    fn ask_local(&self, asked: &Asked) -> Option<String> {
        let local = self.sound.local()?;
        match asked {
            Asked::Chip(crate::modes::SHUFFLE) | Asked::Shuffle => Some(if local.toggle_shuffle() { "Shuffle on" } else { "Shuffle off: in order" }.to_string()),
            Asked::Chip(_) => Some(local.step_repeat().said().to_string()),
            Asked::Device(_) => Some("It plays in this car".to_string()),
            Asked::Pause | Asked::Play { .. } if local.count() == Some(0) => Some(format!("No songs in {}: choose another folder in Settings", local.folder().display())),
            Asked::Pause | Asked::Play { .. } if local.count().is_none() => Some("Your songs are still being read".to_string()),
            _ => None,
        }
    }

    /// The listener chose where the music comes from. What is to be connected for it is begun.
    fn choose(&mut self, source: usize) -> String {
        (self.prefs.source, self.prefs.chosen) = (source, true);
        self.take_source();
        if !self.prefs.save(&self.prefs_file) {
            vicehook::log("Spotify: settings: could not be written");
        }
        vicehook::log(&format!("Spotify: the music comes from {}", prefs::SOURCES[source]));
        self.browser = self.browser_on(browse::HOME);
        self.browser.look();
        match (source, self.sound.tube()) {
            (prefs::TUBE_PREMIUM, Some(tube)) if !tube.signed_in() => {
                self.tube_library.forget();
                tube.sign_in()
            }
            (prefs::FREE, Some(tube)) if !tube.in_spotify() => tube.sign_in_spotify(),
            (prefs::PREMIUM, _) if !self.library.connected() || self.connect.wants_the_listener() => {
                self.browser.tab = SETTINGS;
                "Connect Spotify with the first row here".to_string()
            }
            _ => format!("Music from: {}", prefs::SOURCES[source]),
        }
    }

    /// The name of the station as it stands on the radio.
    fn station(&self, config: &Config) -> String {
        if self.sound.local().is_some() { crate::local::STATION.to_string() } else if self.sound.is_window() { ytmusic::STATION.to_string() } else if let Some(service) = crate::service::chosen() { service.name.to_string() } else if config.spotify_name.is_empty() { "Spotify".to_string() } else { config.spotify_name.clone() }
    }

    /// What plays right now: what Spotify says, or in the demo what is made out to play.
    fn now(&self) -> Now {
        match &self.demo {
            Some((now, since)) if !now.paused => Now { seconds: (now.seconds + since.elapsed().as_secs_f64()) % now.length.max(1.0), ..now.clone() },
            Some((now, _)) => now.clone(),
            None => self.sound.now(),
        }
    }

    /// One frame of the game.
    pub fn frame(&mut self, keyboard: &Keyboard, config: &Config) {
        self.headphones(config);
        let now = self.now();
        crate::service::heard(&now);
        // With the app on the phone open the d-pad is the app's: the radio menu is not open then.
        let on_phone = self.on_phone(keyboard, config, &now);
        // The presses first: whether the panel is on screen, and where in it the listener is.
        let acts = self.drive(keyboard, config, on_phone);
        self.tell_the_game(keyboard);
        let wheel_held = keyboard.menu() && !on_phone && !self.stay.is_inside();
        if self.updated_at.is_none_or(|at| at.elapsed() >= UPDATE_EVERY) {
            self.updated_at = Some(Instant::now());
            self.update(config, &now, wheel_held);
        }
        for uri in self.library.take_not_started() {
            self.sound.play(&uri);
        }
        let shown = self.stay.is_shown();
        if shown != self.shown {
            self.shown = shown;
            vicehook::log(if shown { "Spotify: the library is shown" } else { "Spotify: the library is put away" });
            if shown {
                // The first time, with something missing only the listener can bring: the settings, where
                // the account is connected. Later they are where they were.
                if self.sound.local().is_some() {
                    // Nothing is to be connected or chosen there.
                } else if !self.prefs.chosen && self.demo.is_none() && !self.library.connected() {
                    (self.browser.choosing, self.browser.first_choice) = (Some(self.browser.choosing.unwrap_or(0)), true);
                } else if !std::mem::replace(&mut self.landed, true) && !self.sound.is_free() && !self.sound.is_window() && self.sound.service().is_none() && self.connect.wants_the_listener() {
                    self.browser = self.browser_on(SETTINGS);
                    self.browser.look();
                    vicehook::log("Spotify: settings: something is not connected yet: the menu opens on the settings");
                }
            }
        }
        self.updates.frame(self.prefs.updates && self.demo.is_none(), vicehook::log);
        // What the player's side is asked while the panel is up; nothing is asked of Spotify on this thread.
        let own = if self.demo.is_some() { Some(crate::modes::Modes { shuffle: now.shuffle, repeat: Default::default(), can_shuffle: true, can_repeat: true }) } else { self.sound.own().modes() };
        // With the app on the phone open its page of what plays shows the same things.
        let asks_spotify = (shown || on_phone) && !self.sound.is_window() && !self.sound.is_free() && self.sound.service().is_none() && self.sound.local().is_none();
        self.remote.frame(self.way(), asks_spotify, self.browser.device.is_some() || self.phone.as_ref().is_some_and(Phone::on_devices), &now.uri, if self.demo.is_some() { DEMO_DEVICE } else { &config.spotify_device }, own);
        self.browser.devices = self.side().devices.len();
        let hears = self.demo.is_none() && self.tuned && now.heard && !self.sound.is_window() && !self.sound.is_free() && self.sound.service().is_none() && self.sound.local().is_none();
        self.remote.listen(hears);
        let said = self.act(acts, keyboard, config);
        let news = self.connect.frame().or_else(|| self.sound.tube().and_then(|tube| tube.take_news())).or_else(|| self.free.take_news()).or_else(|| self.remote.take_news()).or_else(|| if hears { self.sound.own().take_added().map(|added| added.told()) } else { None }).or_else(|| self.take_news(&now)).or_else(|| if shown { self.updates.take_news() } else { None });
        if let Some(text) = said.or(news) {
            // With the panel up it is said at the panel's foot: the game's subtitle line lies across it.
            if shown && self.screen.is_some() {
                self.toast = Some((text, Instant::now() + SAID_FOR));
            } else {
                self.say_marked(&larp::subtitle::sung(&self.station(config), &cues::clean(&text)), &text, SAID_FOR);
            }
        }
        // While the panel is put away its page is let go; an opening is timed.
        let opening = crate::rest::panel(shown, self.tuned, self.screen.as_mut(), &mut self.pictures, &self.covers);
        if shown {
            self.show(keyboard, config, &now);
        } else {
            self.toast = None;
        }
        crate::rest::opened(opening, self.screen.as_ref());
        self.show_widget(keyboard, on_phone, &now);
        self.catch_the_song(keyboard, config, on_phone);
        self.dance(keyboard, config, on_phone);
        self.lines(config, &self.now());
    }

    fn toggle_dance(&mut self) {
        self.dancing = !self.dancing;
        self.beat = crate::beat::last().0;
        vicehook::log(if self.dancing { "dance: on" } else { "dance: off" });
        self.say(if self.dancing { "The car dances to the music" } else { "The car stands still again" });
    }

    /// The car hops to the beat while that is switched on, which its key does.
    fn dance(&mut self, keyboard: &Keyboard, config: &Config, on_phone: bool) {
        if config.dance != 0 && !on_phone && self.tuned && keyboard.fresh().contains(&config.dance) {
            self.toggle_dance();
        }
        let on = self.dancing && self.tuned && self.is_on();
        crate::beat::want(on);
        let (beat, strength) = crate::beat::last();
        if on && std::mem::replace(&mut self.beat, beat) != beat {
            let hop = larp::hop::hop(beat, strength, config.dance_push);
            if self.hop != Some(hop) {
                self.hop = Some(hop);
                vicehook::log(&format!("dance: beat {beat} of {strength:.2}: {hop:?}"));
            }
        }
    }

    /// The button for the song that plays on a station of the game's: pressed, it goes into the Liked Songs.
    fn catch_the_song(&mut self, keyboard: &Keyboard, config: &Config, on_phone: bool) {
        if self.demo.is_some() {
            return;
        }
        let buttons = catch::Buttons { menu: keyboard.menu() && !on_phone && !self.stay.is_inside(), fresh: if on_phone { &[] } else { keyboard.fresh() }, key: config.save_song, stand_in: config.debug };
        let radio = || {
            let song = larp::on_air();
            let station = song.as_ref().map(|song| song.station);
            catch::Radio { ours: station.is_some_and(larp::is_ours), on_the_air: station.and_then(larp::on_the_air), song }
        };
        let Some(said) = self.catch.frame(&buttons, radio) else {
            return;
        };
        vicehook::log(&format!("catch: told: {said}"));
        if self.shown && self.screen.is_some() {
            self.toast = Some((said, Instant::now() + SAVED_FOR));
        } else {
            let station = if config.spotify_name.is_empty() { "Spotify" } else { &config.spotify_name };
            self.say_marked(&larp::subtitle::sung(station, &cues::clean(&said)), &said, SAVED_FOR);
        }
    }

    /// Which way shuffle and repeat are read and set: by the Spotify app while that is the sound, by the
    /// Web API once the library is connected, else over the own player's link.
    fn way(&self) -> Way {
        if self.demo.is_some() {
            Way::Demo
        } else if self.sound.is_window() || self.sound.local().is_some() {
            Way::None
        } else if self.sound.from() != App::NotUsed {
            Way::App
        } else if self.library.api().is_some_and(|api| api.may_play()) {
            Way::Api
        } else {
            Way::Own
        }
    }

    /// X was kept down: the song or episode the listener is on is to play after what plays.
    fn queue_it(&mut self) -> Option<String> {
        let browser = &self.browser;
        match crate::queue::song_on(browser, &self.lists()) {
            Some(song) => {
                vicehook::log(&format!("Spotify: queue: asked to add {}", song.title));
                match self.sound.tube() {
                    _ if let Some(local) = self.sound.local() => local.add(&song.uri).then(|| format!("Plays next: {}", song.title)),
                    Some(tube) => Some(tube.add(&song)),
                    None => self.remote.add(&song),
                }
            }
            // Kept down on a playlist that was added: it is taken away again.
            None if self.sound.is_free() && browser.detail.is_none() && !browser.on_now && !browser.tabs && browser.tab != SETTINGS => {
                let cards = browser.cards(&self.free_library);
                Some(cards.get(browser.at()).and_then(|card| self.free.remove(&card.uri)).unwrap_or_else(|| "Only playlists you added can be removed".to_string()))
            }
            None if let Some(said) = self.remove_link() => Some(said),
            // On a cover, which holds several.
            None if browser.detail.is_none() && !browser.on_now && browser.chip.is_none() && browser.device.is_none() && browser.tab != SETTINGS => Some("Open it and hold on a song to queue that one".to_string()),
            None => None,
        }
    }

    /// The same on YouTube Music: None when the listener is on none that was added by its link.
    fn remove_link(&self) -> Option<String> {
        let (tube, browser) = (self.sound.tube().filter(|_| self.sound.is_window())?, &self.browser);
        let on_a_cover = browser.detail.is_none() && !browser.on_now && !browser.tabs && browser.chip.is_none() && browser.device.is_none();
        let cards = if on_a_cover { browser.cards(&self.tube_library) } else { Vec::new() };
        tube.remove_link(&cards.get(browser.at())?.uri)
    }

    /// Notes whether the car is tuned in to the station and keeps its two lines on the radio menu.
    fn update(&mut self, config: &Config, now: &Now, wheel_held: bool) {
        // Where the sound comes from is chosen anew: the own player may have come up, or gone.
        self.sound.choose();
        crate::search::configure(config.search_pause, self.demo.is_some());
        if let Some((name, file)) = self.sound.take_cover() {
            self.covers.give(&name, file);
        }
        if config.debug
            && let Ok(asked) = std::fs::read_to_string(folder::data().join(TUNE_FILE))
        {
            let _ = std::fs::remove_file(folder::data().join(TUNE_FILE));
            if asked.trim() == "inplace" {
                vicehook::log("debug: from now on a new painting replaces the picture the game draws from, as before the pictures took turns");
                larp::sprite::replace_in_place(true);
            }
            if asked.trim() == "dance" {
                self.toggle_dance();
            }
            if asked.trim() == "local" {
                vicehook::log(&format!("debug: tuning the car in to My music: {}", larp::tune_in(self.hashes[1])));
            }
            if asked.trim() == "spotify" {
                vicehook::log(&format!("debug: tuning the car in to Spotify: {}", larp::tune_in(self.hashes[0])));
                // A test begins where a listener begins: on the first kind, nothing opened.
                self.browser = self.browser_on(0);
            }
        }
        let Ok(radio) = RADIO.lock() else {
            return;
        };
        let Some(radio) = radio.as_ref() else {
            return;
        };
        let tuned_to = radio.tuned();
        if tuned_to != std::mem::replace(&mut self.tuned_to, tuned_to)
            && let Some(which) = tuned_to.and_then(|hash| self.hashes.iter().position(|ours| *ours == hash && hash != 0))
            && self.hash != self.hashes[which]
        {
            self.take_station(which == 1);
            // The rest of this look is the new station's: at the next one.
            self.updated_at = None;
            return;
        }
        let tuned = tuned_to == Some(self.hash);
        let (in_car, on) = radio.plays(self.hash);
        let was_on = self.is_on();
        self.in_car = in_car;
        if on {
            self.on_at = Some(Instant::now());
        }
        if was_on != self.is_on() {
            vicehook::log(if on { "Spotify: the radio is on, on this station" } else { "Spotify: the radio is off, or on another station" });
        }
        // The car they got out of plays on: its sound is wanted, but the keys and the panel are not the station's.
        let left = if config.car_plays_on { self.left.look() == Some(self.hash) } else { false };
        if left != std::mem::replace(&mut self.left_plays, left) {
            vicehook::log(if left { "Spotify: the car they left plays on" } else { "Spotify: the car they left is not heard any more" });
        }
        SPOTIFY_TUNED.store((tuned || left) && self.sound.local().is_none(), Ordering::SeqCst);
        LOCAL_TUNED.store((tuned || left) && self.sound.local().is_some(), Ordering::SeqCst);
        if tuned != self.tuned {
            self.tuned = tuned;
            vicehook::log(if tuned { "Spotify: tuned in" } else { "Spotify: tuned out" });
        }
        let link = if self.demo.is_some() || self.sound.is_window() || self.sound.is_free() || self.sound.service().is_some() || self.sound.local().is_some() { Link::Ready } else { self.sound.link() };
        // The menu reads its lines when it opens: they are written again then, and once more when it surely stands
        // open, for it reads them anew only when the song's number changes under it.
        self.menu_since = if wheel_held { self.menu_since.or_else(|| Some(Instant::now())) } else { None };
        let menu = self.menu_since.map_or(0, |since| if since.elapsed() < MENU_STANDS { 1 } else { 2 });
        let named = Some((now.uri.clone(), now.paused, menu, link.clone(), now.app));
        if self.named == named {
            return;
        }
        let first = first_line(now, &link, &config.spotify_device);
        // What the buttons do is said in the panel; without one (no font), who it is by.
        let second = if self.screen.is_some() { " ".to_string() } else { now.by.clone() };
        let written = radio.show_song(self.hash, &cues::clean(&first), &second);
        // Told once for each text: a line that stays an older one on the menu is then the menu's doing, or ours.
        if self.menu_line != (first.clone(), written) {
            vicehook::log(&format!("menu: the station's line is {first:?}, written: {written}"));
            self.menu_line = (first, written);
        }
        if written {
            self.named = named;
        }
    }

    /// A radio that is on plays the station to the player: without that nothing of ours is on the screen.
    fn is_on(&self) -> bool {
        self.on_at.is_some_and(|at| at.elapsed() < OFF_AFTER)
    }

    /// What plays, over the game's map while the player drives on the station: see `screen::Screen::widget`.
    fn show_widget(&mut self, keyboard: &Keyboard, on_phone: bool, now: &Now) {
        let wanted = self.prefs.widget && self.tuned && self.in_car && self.is_on() && !self.shown && !on_phone && !keyboard.is_down(keys::LEFT) && larp::hud_may_show();
        #[cfg(feature = "robot")]
        let wanted = wanted && !crate::perf::hides_widget();
        self.widget_shown = false;
        if let Some(screen) = self.screen.as_mut().filter(|_| wanted) {
            let sprites = screen.widget(now, Look::of(&self.prefs), Instant::now());
            if !sprites.is_empty() {
                give(&screen.layers[screen::WIDGET], &mut self.widget);
            }
            if let Some((picture, _)) = self.widget.filter(|_| !sprites.is_empty()) {
                self.widget_shown = true;
                let [left, foot] = larp::hud::place("radio", sprites[0].area[3]).unwrap_or(screen::WIDGET_ELSEWHERE);
                let [across, down] = shape();
                for sprite in sprites {
                    // The map keeps to the screen's left edge, however wide the game is.
                    let [x, y, w, h] = sprite.area;
                    let (x, y) = (left + x, foot + y);
                    larp::sprite::draw(picture, [x / WIDTH * across, 0.5 + (y / HEIGHT - 0.5) * down, w / WIDTH * across, h / HEIGHT * down], sprite.color, sprite.part);
                }
            }
        }
        larp::hud::settle();
        crate::rest::widget(self.widget_shown, self.screen.as_mut(), &mut self.widget);
    }

    /// What of ours is on the screen, in a word: for `perf`.
    #[cfg(feature = "robot")]
    pub fn on_screen(&self) -> &'static str {
        match (self.shown, self.stay.is_inside(), self.widget_shown, self.tuned && self.is_on()) {
            (true, true, ..) => "panel",
            (true, false, ..) => "bar",
            (_, _, true, _) => "widget",
            (_, _, _, true) => "playing",
            _ => "off",
        }
    }

    /// What the bar under the radio menu says while nothing plays.
    fn idle_words(&self, now: &Now, config: &Config) -> String {
        if self.browser.choosing.is_some() && self.browser.first_choice {
            return "Choose where your music comes from".to_string();
        }
        let link = if self.demo.is_some() || self.sound.is_window() || self.sound.is_free() || self.sound.service().is_some() || self.sound.local().is_some() { Link::Ready } else { self.sound.link() };
        first_line(now, &link, &config.spotify_device)
    }

    /// Has the game draw the panel under the radio menu.
    fn show(&mut self, keyboard: &Keyboard, config: &Config, now: &Now) {
        let (library, side) = (self.lists(), self.side());
        let account = self.account_rows();
        let idle = self.idle_words(now, config);
        let Some(screen) = &mut self.screen else {
            return;
        };
        let pad = keyboard.pad() || self.stood_in;
        let mut hints = if pad {
            Hints::pad()
        } else {
            let pair = |first: u32, second: u32| [keys::label(first), keys::label(second)];
            Hints::keyboard(keys::label(config.play_pause), pair(config.previous, config.next), pair(config.volume_down, config.volume_up))
        };
        hints.said = self.toast.as_ref().filter(|(_, until)| Instant::now() < *until).map(|(text, _)| text.clone()).unwrap_or_default();
        // Shuffle shows as Spotify says it stands, wherever it shows.
        screen.player = side;
        screen.stay = self.stay.foot(pad, self.prefs.stay());
        let now = &Now { shuffle: screen.player.modes.map_or(now.shuffle, |modes| modes.shuffle), ..now.clone() };
        // The settings' rows are put together only while they are in view.
        let mut lines = match self.browser.tab {
            SETTINGS if let Some(local) = self.sound.local() => {
                let all = screen::lines(&local.rows(&hints.take), &self.prefs);
                all.into_iter().enumerate().filter(|(at, _)| *at < ACCOUNT_ROWS || prefs::LOCAL_ROWS.contains(&(at - ACCOUNT_ROWS))).map(|(_, line)| line).collect()
            }
            SETTINGS if self.sound.is_window() => screen::lines(&ytmusic::rows(self.sound.tube().is_some_and(|tube| tube.signed_in()), &hints.take), &self.prefs),
            SETTINGS if self.sound.is_free() => screen::lines(&free::rows(self.free.count(), self.sound.tube_itself().is_some_and(|tube| tube.in_spotify()), &hints.take), &self.prefs),
            SETTINGS if let Some(service) = crate::service::chosen() => screen::lines(&service.rows(now.app == App::Open, &hints.take), &self.prefs),
            SETTINGS => screen::lines(&self.connect.rows(&hints.take), &self.prefs),
            _ => Vec::new(),
        };
        if self.sound.local().is_none() && let (Some(line), Some(ready)) = (lines.get_mut(account + prefs::UPDATES_ROW), self.updates.ready()) {
            line.about = ready;
        }
        if let Some(line) = lines.get_mut(account + prefs::PLAYER_ROW)
            && let Some((core, memory)) = self.sound.tube().and_then(|_| crate::limit::takes())
        {
            line.about = format!("Now: {:.1}% of one core, {memory} MB. {}", f64::from(core) / 10.0, line.about.trim_start_matches("For YouTube and Spotify Free. "));
        }
        if self.browser.tab == SETTINGS {
            let station = Station { sound: &self.sound, connect: &self.connect, library: &self.library, elsewhere: screen.player.elsewhere.clone(), tuned: self.tuned, demo: self.demo.is_some() };
            screen.checks = self.checker.lines(&station, &hints.take, &config.spotify_device, self.browser.check == At::Page, Instant::now());
            screen.uses = if self.browser.check == At::Uses { self.usage.lines(self.sound.player(), Instant::now()) } else { Vec::new() };
        }
        // Until the listener goes in, a small bar is all there is.
        let look = Look::of(&self.prefs);
        let mut sprites = if self.stay.is_inside() { screen.panel(&self.browser, &library, now, &hints, &lines, look) } else { Vec::new() };
        if pad && !sprites.is_empty() {
            sprites.extend(screen.over_the_stations());
        }
        // And for the frame or two in which its first page is still being painted.
        if sprites.is_empty() {
            sprites = screen.bar(now, pad, &hints, &idle, look);
        }
        for (number, (layer, held)) in screen.layers.iter().zip(&mut self.pictures).enumerate() {
            // Only what is drawn from is handed over: the bar does not cost the page.
            if sprites.iter().any(|sprite| sprite.layer == number) {
                let started = Instant::now();
                if give(layer, held) && config.debug {
                    vicehook::log(&format!("Spotify: {} of {} x {} given to the game in {:.1} ms", layer.name, layer.canvas.width, layer.canvas.height, started.elapsed().as_secs_f64() * 1000.0));
                }
            }
        }
        // The panel is laid out for 16 to 9: on a wider game it keeps its shape in the middle.
        let [across, down] = shape();
        let strength = self.stay.strength(Instant::now());
        for sprite in sprites {
            let Some((picture, _)) = self.pictures[sprite.layer] else {
                continue;
            };
            let ([x, y, w, h], [r, g, b, a]) = (sprite.area, sprite.color);
            larp::sprite::draw(picture, [0.5 + (x / WIDTH - 0.5) * across, 0.5 + (y / HEIGHT - 0.5) * down, w / WIDTH * across, h / HEIGHT * down], [r, g, b, (f32::from(a) * strength) as u8], sprite.part);
        }
    }

    /// The listener is in the panel and the menu's button is the panel's.
    pub fn staying(&self) -> bool {
        self.stay.takes_the_menus_button()
    }

    /// The plugin is going: the phone's home screen gets back what the app took of it.
    pub fn leave_phone(&mut self) {
        if let Some(phone) = &mut self.phone {
            phone.leave();
        }
    }

    /// The app on the game's phone was open at the last frame.
    pub fn on_the_phone(&self) -> bool {
        self.phone.as_ref().is_some_and(Phone::is_open)
    }

    /// The app on the game's phone, for this frame: gives whether it is open.
    fn on_phone(&mut self, keyboard: &Keyboard, config: &Config, now: &Now) -> bool {
        if !config.phone {
            return false;
        }
        let (library, side) = (self.lists(), self.side());
        let phone = self.phone.get_or_insert_with(|| Phone::new(self.covers.clone()));
        phone.set_player(side);
        phone.first = !self.prefs.chosen && self.demo.is_none() && !self.library.connected();
        phone.uses = crate::phone::tile_of(self.prefs.source);
        let asked = phone.frame(keyboard, config, &library, now, Look::of(&self.prefs), self.tuned);
        // The tile that was opened says which service is wanted.
        let wanted = phone.take_wanted();
        // The phone's tiles are Spotify and YouTube Music.
        if wanted.is_some() && self.sound.local().is_some() {
            self.take_station(false);
        }
        let Some(phone) = &mut self.phone else {
            return false;
        };
        // SoundCloud's and Apple Music's are there only while they are the source.
        if let Some(tube) = wanted.filter(|which| *which < 2 && *which != crate::phone::tile_of(self.prefs.source)).map(|which| which == 1)
            && !phone.first
            && self.demo.is_none()
        {
            let signed_in = self.sound.tube_itself().is_some_and(|tube| tube.signed_in());
            self.prefs.source = match (tube, signed_in, self.library.connected()) {
                (true, true, _) => prefs::TUBE_PREMIUM,
                (true, false, _) => prefs::WINDOW,
                (false, _, true) => prefs::PREMIUM,
                (false, _, false) => prefs::FREE,
            };
            self.take_source();
            if !self.prefs.save(&self.prefs_file) {
                vicehook::log("Spotify: settings: could not be written");
            }
        }
        for did in asked {
            let said = match did {
                Did::Asked(asked) => self.ask(asked, config),
                Did::Skip(forward) => {
                    if self.demo.is_none() { Some(self.sound.skip(forward)) } else { Some((if forward { "Next" } else { "Previous" }).to_string()) }
                }
                Did::Queue(song) if self.sound.tube().is_some() => self.sound.tube().map(|tube| tube.add(&song)),
                Did::Queue(song) => {
                    vicehook::log(&format!("Spotify: queue: asked to add {}", song.title));
                    self.remote.add(&song)
                }
                Did::Nothing | Did::Leave => None,
            };
            if let (Some(said), Some(phone)) = (said, &mut self.phone) {
                vicehook::log(&format!("Spotify: phone: {said}"));
                phone.say(said);
            }
        }
        self.on_the_phone()
    }

    /// One press in the library: gives what to tell the listener.
    fn press(&mut self, key: Key, config: &Config) -> Option<String> {
        let library = self.lists();
        let opening = self.browser.device.is_none();
        let asked = grid::press(&mut self.browser, key, &library);
        if opening && self.browser.device.is_some() {
            // The devices open on the one that plays.
            self.browser.device = Some(self.side().devices.iter().position(|device| device.active).unwrap_or(0));
        }
        self.ask(asked, config)
    }

    /// Before something plays: what the player listens with is on the station. In a car that is its radio, on
    /// foot and on a ride without one their headphones, which are put on when they own a pair. Ok(None): it can
    /// play. Ok(Some): once those are on. Err: what to tell a listener who has neither.
    fn listen(&self) -> Result<Option<larp::ears::PuttingOn>, &'static str> {
        use larp::ears::{self, Ears};
        let (ride, carried) = (larp::ride(), larp::carried_on());
        let through = listen::through(ride, carried, self.tuned, self.sound.now().heard);
        vicehook::log(&format!("Spotify: play is heard through: {through:?}; {}; headphones on: {carried}", larp::ride_told()));
        if through == listen::Through::Already || (through == listen::Through::Vehicle && (larp::tune_vehicle(self.hash) || self.tuned)) {
            return Ok(None);
        }
        match if carried { Ears::On } else { ears::look() } {
            Ears::On => larp::tune_headphones(self.hash).then_some(None).ok_or(NOT_TUNED),
            Ears::Off => ears::put_on().map(Some).ok_or(PUT_THEM_ON),
            Ears::Without => Err(if ride == larp::Ride::OnFoot { NO_HEADPHONES } else { NO_RADIO }),
        }
    }

    /// The headphones being put on: once they are, what was asked for plays.
    fn headphones(&mut self, config: &Config) {
        let Some(on) = self.putting_on.as_mut().and_then(|(putting, _)| putting.done()) else {
            return;
        };
        let asked = self.putting_on.take().map(|(_, asked)| asked);
        let said = if on { asked.and_then(|asked| self.ask(asked, config)) } else { Some(PUT_THEM_ON.to_string()) };
        let Some(said) = said else {
            return;
        };
        vicehook::log(&format!("Spotify: headphones: {said}"));
        if self.on_the_phone()
            && let Some(phone) = &mut self.phone
        {
            phone.say(said);
        } else {
            self.say(&said);
        }
    }

    /// Does what was asked of the station, in the panel or on the phone: gives what to tell the listener.
    fn ask(&mut self, asked: Asked, config: &Config) -> Option<String> {
        if let Asked::Chip(_) | Asked::Device(_) = asked {
            vicehook::log(&format!("Spotify: panel: {asked:?}"));
        }
        if let Some(said) = self.ask_local(&asked).or_else(|| self.ask_tube(&asked)) {
            return Some(said);
        }
        // Shuffle is one thing, on its chip and on an opened playlist's button.
        let asked = if asked == Asked::Chip(crate::modes::SHUFFLE) { Asked::Shuffle } else { asked };
        match asked {
            Asked::Setting(row) => return self.set(row),
            Asked::Choose(source) => return Some(self.choose(source)),
            Asked::Add => return Some(self.free.add(crate::clipboard::text().as_deref())),
            Asked::Chip(_) => return self.remote.step_repeat(),
            Asked::Device(at) => return self.remote.move_to(at),
            // Asked of Spotify on the other thread: what it says then comes as news.
            Asked::Shuffle if self.way() != Way::Demo => return self.remote.flip_shuffle(),
            _ => {}
        }
        if self.demo.is_some() {
            // Nothing is asked of Spotify: what is made out to play follows the press.
            let now = self.now();
            let filmed = self.sound.app_itself().is_some();
            if filmed && matches!(asked, Asked::Play { .. } | Asked::Pause) && !(self.tuned && can_hear()) {
                match self.listen() {
                    Ok(None) => {}
                    Ok(Some(putting)) => {
                        self.putting_on = Some((putting, asked));
                        return Some(PUTTING_ON.to_string());
                    }
                    Err(why) => return Some(why.to_string()),
                }
            }
            let (playing, since) = self.demo.as_mut()?;
            let (next, said) = match asked {
                Asked::Play { uri, title, .. } => (Now { shuffle: now.shuffle, ..crate::demo::playing(&uri)? }, format!("Playing {title}")),
                Asked::Shuffle => {
                    let on = !now.shuffle;
                    (Now { shuffle: on, ..now }, format!("Shuffle {}", if on { "on" } else { "off" }))
                }
                Asked::Pause => {
                    let next = Now { paused: !now.paused, ..now };
                    let said = format!("{}  -  {}", if next.paused { "Paused" } else { "Playing" }, place(&next));
                    (next, said)
                }
                Asked::Nothing | Asked::Setting(_) | Asked::Chip(_) | Asked::Device(_) | Asked::Add | Asked::Choose(_) => return None,
            };
            if filmed {
                // tools/film_follow.py starts this in the Spotify app, which is what is heard.
                vicehook::log(&format!("Spotify: demo: {}\t{}\t{}", if next.paused { "pause" } else { "play" }, next.title, next.by));
            }
            (*playing, *since) = (next, Instant::now());
            return Some(said);
        }
        let now = self.sound.now();
        // It plays and they can hear it: on foot, and on a ride without a radio, only with the carried one on.
        let hears = self.tuned && can_hear();
        // Carrying on is a play like any other; on another device of the account it is that one's.
        let plays = match asked {
            Asked::Play { .. } => self.sound.from() == App::NotUsed,
            Asked::Pause => (now.paused || !hears) && self.side().elsewhere.is_none(),
            _ => false,
        };
        if plays {
            if let Some((_, waiting)) = &mut self.putting_on {
                *waiting = asked;
                return Some(PUTTING_ON.to_string());
            }
            match self.listen() {
                Ok(None) => {}
                Ok(Some(putting)) => {
                    self.putting_on = Some((putting, asked));
                    return Some(PUTTING_ON.to_string());
                }
                Err(why) => return Some(why.to_string()),
            }
        }
        match asked {
            Asked::Play { .. } if self.sound.from() != App::NotUsed => Some(crate::setup::PLAYER_LEFT.to_string()),
            Asked::Play { uri, context, title } => {
                vicehook::log(&format!("Spotify: picked {title} ({uri}){}", context.as_ref().map(|context| format!(" in {context}")).unwrap_or_default()));
                if let Some(local) = self.sound.local() {
                    if !local.play(&uri, context.as_deref()) {
                        return Some("That song is not there any more".to_string());
                    }
                } else if let Some(tube) = self.sound.tube() {
                    let library = self.lists();
                    let whole = context.clone().unwrap_or_else(|| uri.clone());
                    let head = self.browser.detail.as_ref().map(|detail| detail.head.clone()).filter(|head| head.uri == whole).or_else(|| library.named(&whole)).filter(|_| context.is_some() || !uri.contains(":track:"));
                    let known = if head.is_some() || context.is_some() {
                        let source = if browse::kind_of(&whole) == browse::Kind::Show { Source::Episodes(whole.clone()) } else { Source::Tracks(whole.clone()) };
                        let listing = library.get(&source);
                        if listing.done { listing.rows.clone() } else { Vec::new() }
                    } else {
                        Vec::new()
                    };
                    tube.play(&uri, context.as_deref(), &title, known, head);
                } else if context.is_some_and(|context| self.library.play_in(&context, &uri, &config.spotify_device)) {
                    self.sound.started();
                    self.sound.own().picked(&uri);
                } else {
                    self.sound.play(&uri);
                }
                self.stay.picked(Instant::now());
                Some(format!("Playing {title}"))
            }
            Asked::Shuffle => Some(match self.sound.toggle_shuffle() {
                Some(on) => format!("Shuffle {}", if on { "on" } else { "off" }),
                None => "No shuffle for what is playing".to_string(),
            }),
            Asked::Pause => {
                if plays && !now.paused {
                    // It was playing to nobody: it is heard now.
                    return Some(format!("Playing  -  {}", place(&now)));
                }
                // A press that was to be heard plays, also when the app is only taken a moment later.
                let paused = self.sound.toggle_pause() && !plays;
                Some(format!("{}  -  {}", if paused { "Paused" } else { "Playing" }, place(&self.sound.now())))
            }
            Asked::Nothing | Asked::Setting(_) | Asked::Chip(_) | Asked::Device(_) | Asked::Add | Asked::Choose(_) => None,
        }
    }

    /// The row of the settings numbered `row` was taken: a step of the account, or a setting's next value.
    fn set(&mut self, row: usize) -> Option<String> {
        if let Some(local) = self.sound.local().filter(|_| row < ACCOUNT_ROWS) {
            if row == 0 {
                return Some(local.take_folder(crate::clipboard::text().as_deref()));
            }
            local.read_again();
            return Some("Looking through the folder again".to_string());
        }
        if self.sound.local().is_none() && row == self.account_rows() + prefs::SOURCE_ROW {

            (self.browser.choosing, self.browser.first_choice) = (Some(self.prefs.source), false);
            return None;
        }
        if row < ACCOUNT_ROWS && self.sound.is_free() {
            if row == 0 {
                return Some(self.free.add(crate::clipboard::text().as_deref()));
            }
            return self.sound.tube_itself().map(|tube| tube.sign_in_spotify());
        }
        if let Some(service) = crate::service::chosen().filter(|_| row < ACCOUNT_ROWS) {
            return Some(service.open());
        }
        if row < ACCOUNT_ROWS && self.sound.is_window() {
            return Some(match self.sound.tube() {
                Some(tube) if row == 0 => {
                    self.tube_library.forget();
                    tube.sign_in()
                }
                _ => "It starts by itself with a song".to_string(),
            });
        }
        if row < self.account_rows() {
            return Some(self.connect.take());
        }
        let said = self.prefs.step(*self.settings().get(row - self.account_rows())?)?;
        crate::limit::choose(self.prefs.player);
        if self.sound.local().is_none() {
            self.take_source();
        }
        if !self.prefs.save(&self.prefs_file) {
            vicehook::log(&format!("Spotify: settings: could not be written to {}", self.prefs_file.display()));
        }
        vicehook::log(&format!("Spotify: settings: {said}"));
        self.subtitles = self.prefs.episodes() || self.prefs.songs();
        // Whose words are wanted may have changed: what plays is looked at anew.
        self.cues.0.clear();
        if !self.subtitles && self.said_until.is_none() {
            self.take_off();
            self.line = None;
        }
        SPOTIFY_GAIN.store(self.prefs.gain().to_bits(), Ordering::SeqCst);
        Some(said)
    }

    /// The game's radio menu stays open while the listener is in the panel, and the panel's buttons are not
    /// the game's: what the runner reads of them is answered by `hold`.
    fn tell_the_game(&mut self, keyboard: &Keyboard) {
        let (told, pad) = (self.stay.told(), keyboard.pad());
        if told == Default::default() {
            if std::mem::take(&mut self.telling) {
                crate::hold::ask(told, pad);
            }
            return;
        }
        if self.ways.is_none() {
            let ways = crate::hold::install();
            vicehook::log(&format!("Spotify: panel: the runner's reading of the buttons is answered here: {ways:?}"));
            self.ways = Some(ways);
        }
        self.telling = true;
        // A pad only the loader sees would be read back here with the Left that is made up.
        if self.ways.is_some_and(|ways| ways.serve(pad)) && (!pad || keyboard.pad_is_our_own()) {
            crate::hold::ask(told, pad);
        } else if told.menu || told.hidden & crate::hold::LEFT != 0 {
            // No way to tell the game that much: its menu closes, and the panel's buttons are kept from it.
            crate::hold::ask(Default::default(), pad);
            vicehook::keep_keys_from_game(&stay::KEYS);
            crate::guard::ask(&stay::KEYS, false);
        }
    }

    /// This frame's presses, given to the panel: what is to be done for them.
    fn drive(&mut self, keyboard: &Keyboard, config: &Config, on_phone: bool) -> Vec<Act> {
        let now = Instant::now();
        let mut fresh: Vec<u32> = keyboard.fresh().to_vec();
        if self.stay.is_inside() && !keyboard.pad() {
            // Someone at a keyboard, on the letters of the search, types.
            let before = fresh.len();
            fresh.retain(|key| !self.types(*key, config));
            if fresh.len() != before {
                self.stay.typed(now);
            }
        }
        // Debug: Space and F stand in for the pad's X and Y while the menu is held open.
        let stands_in = |key: u32| config.debug && fresh.contains(&key);
        if config.debug && !fresh.is_empty() {
            self.stood_in = fresh.iter().all(|key| [keys::SPACE, 0x46].contains(key));
        }
        let toggle = self.screen.is_some() && self.tuned && fresh.contains(&config.panel);
        let input = stay::Input {
            held: keyboard.menu(),
            fresh: &fresh,
            pad: keyboard.pad(),
            down: &|key| keyboard.is_down(key),
            x: fresh.contains(&keys::PAD_X) || stands_in(keys::SPACE),
            y: fresh.contains(&keys::PAD_Y) || stands_in(0x46),
            toggle,
        };
        let facts = stay::Facts { tuned: self.tuned && self.is_on() && self.screen.is_some(), in_car: !self.stay.asks_for_the_car(toggle) || can_hear(), on_phone, lasts: self.prefs.stay() };
        let library = self.lists();
        self.stay.frame(&mut self.browser, &library, &input, facts, now)
    }

    /// What the panel's presses and the keys come to: gives what to tell the listener.
    fn act(&mut self, acts: Vec<Act>, keyboard: &Keyboard, config: &Config) -> Option<String> {
        if !self.tuned {
            // The key that tunes the car in, when this is the station it goes to.
            let asked = keyboard.fresh().contains(&config.tune_in) && FIRST.load(Ordering::SeqCst) == self.hash;
            // On a bicycle there is no radio to tune: that key, or the one that plays, is for the headphones.
            if (asked || keyboard.fresh().contains(&config.play_pause)) && listen::plays_untuned(larp::ride(), larp::carried_on()) {
                return self.ask(Asked::Pause, config);
            }
            return (asked && !larp::tune_in(self.hash)).then(|| format!("{}: get in a vehicle with a radio, or put headphones on, first", self.station(config)));
        }
        let sound = self.sound.clone();
        let skip = |forward: bool| sound.skip(forward);
        let volume = |up: bool| format!("Volume {}", sound.step_volume(up));
        let seek = |on: bool| {
            if sound.seek_by(if on { config.seek_seconds } else { -config.seek_seconds }) {
                format!("{}{} s  -  {}", if on { '+' } else { '-' }, config.seek_seconds, time(&sound.now()))
            } else {
                if sound.is_window() { "YouTube Music does not let this be moved in".to_string() } else { crate::service::named("The Spotify app does not let this be moved in") }
            }
        };
        let mut said = None;
        for act in acts {
            let told = match act {
                Act::Take => self.press(Key::Take, config),
                Act::Queue => self.queue_it(),
                Act::Pause => self.ask(Asked::Pause, config),
                Act::Track(next) => Some(skip(next)),
                Act::Volume(up) => Some(volume(up)),
                Act::Seek(on) => Some(seek(on)),
                Act::Shown | Act::Entered | Act::Moved | Act::HandedBack | Act::Gone(_) => None,
            };
            vicehook::log(&format!("Spotify: panel: {act:?}: on {:?}", grid::stop(&self.browser, &self.lists())));
            said = told.or(said);
        }
        // The keyboard's own keys, whatever is on screen; but not a letter being typed.
        let typing = self.stay.is_inside() && self.browser.typing();
        for key in keyboard.fresh() {
            let key = *key;
            if key == config.previous || key == config.next {
                said = Some(skip(key == config.next));
            } else if key == config.volume_down || key == config.volume_up {
                said = Some(volume(key == config.volume_up));
            } else if key == config.play_pause && !typing {
                said = self.ask(Asked::Pause, config);
            } else if key == config.back || key == config.forward {
                said = Some(seek(key == config.forward));
            }
        }
        said
    }

    /// What the listener is told without having pressed anything: just tuned in, or the next item began.
    fn take_news(&mut self, now: &Now) -> Option<String> {
        let state = Some((now.uri.clone(), self.tuned));
        let before = std::mem::replace(&mut self.seen, state.clone())?;
        if !self.tuned || Some(&before) == state.as_ref() || now.uri.is_empty() {
            return None;
        }
        let (uri, tuned) = before;
        if !tuned {
            // The station's name is put before it where it is shown.
            return Some(place(now));
        }
        // The widget says it where there is one: not twice.
        (uri != now.uri && !self.widget_shown).then(|| place(now))
    }

    fn say(&mut self, text: &str) {
        self.say_marked(&cues::clean(text), text, SAID_FOR);
    }

    /// Says `marked`, a text with the game's marks in it, on the subtitle line for as long as `time`; `plain` is the
    /// same without them, for where there is no such line.
    fn say_marked(&mut self, marked: &str, plain: &str, time: Duration) {
        if !self.can_say {
            vicehook::notify(plain);
            return;
        }
        self.take_off();
        self.handle = larp::subtitle::show(marked, time.as_millis() as u32);
        LINE.store(self.handle, Ordering::SeqCst);
        self.said_until = Some(Instant::now() + time);
    }

    /// A podcast episode the listener has a subtitle file for gets its lines on the game's subtitle line,
    /// and a song its lyrics, timed by where Spotify is.
    fn lines(&mut self, config: &Config, now: &Now) {
        if self.said_until.is_some_and(|until| Instant::now() < until) {
            return;
        }
        if self.said_until.take().is_some() {
            self.take_off();
        }
        // Under the panel an episode's lines would lie across its foot: they wait until it is put away.
        if !self.subtitles || (self.shown && self.screen.is_some()) {
            self.take_off();
            return;
        }
        if self.cues.0 != now.uri {
            let file = if now.episode && self.prefs.episodes() { subtitles::file(&config.subtitles_folder, &now.by, &now.title) } else { None };
            let lines = if self.demo.is_some() { crate::demo::cues(now) } else { file.as_deref().map(cues::load).unwrap_or_default() };
            if !lines.is_empty() {
                vicehook::log(&format!("Spotify: {} subtitle lines for {}{}", lines.len(), now.title, file.map(|file| format!(", from {}", file.display())).unwrap_or_default()));
            }
            self.cues = (now.uri.clone(), lines);
            // A song's words come from elsewhere and take a moment the first time.
            self.awaited = (self.demo.is_none() || self.sound.app_itself().is_some()) && !now.episode && !now.uri.is_empty() && self.prefs.songs() && !(self.sound.service().is_some() && now.length <= 0.0);
            self.take_off();
        }
        if self.awaited
            && let Some(lines) = self.lyrics.of(&now.uri, &now.title, &now.by, now.length)
        {
            self.cues.1 = lines.as_ref().clone();
            self.awaited = false;
        }
        if !(self.tuned && now.heard && !now.paused) || self.cues.1.is_empty() {
            self.take_off();
            return;
        }
        let behind = f64::from(larp::buffered(self.hash)) / RATE as f64 + config.subtitle_delay / 1000.0;
        let at = ((now.seconds - behind).max(0.0) * 1000.0) as u64;
        let due = cues::at(&self.cues.1, at);
        if due == self.line {
            return;
        }
        self.take_off();
        if let Some(cue) = due.and_then(|due| self.cues.1.get(due)) {
            let shown = ((cue.end - at) as f64).clamp(LINE_SHORTEST, LINE_LONGEST);
            // The speaker's name is for episodes; a song's words are the station's own.
            let named = !config.speaker.is_empty() && (config.speaker_always || larp::subtitle::speaker_names());
            self.handle = if !now.episode {
                larp::subtitle::show_sung(&self.station(config), &cue.text, shown as u32)
            } else if named {
                larp::subtitle::show_spoken(&config.speaker, &config.speaker_color, &cue.text, shown as u32)
            } else {
                larp::subtitle::show(&cue.text, shown as u32)
            };
            LINE.store(self.handle, Ordering::SeqCst);
            if config.debug {
                vicehook::log(&format!("Spotify: line at {:.2}s for {:.0} ms, handle {}: {}", at as f64 / 1000.0, shown, self.handle, cue.text));
            }
        }
        self.line = due;
    }

    fn take_off(&mut self) {
        if self.handle != 0 {
            larp::subtitle::clear(&mut self.handle);
            LINE.store(0, Ordering::SeqCst);
        }
        self.line = None;
    }

    /// Someone at a keyboard, on the letters of the search: a letter is typed. (Enter takes the
    /// letter under the highlight, as A does; Backspace is seen to in `stay`.)
    fn types(&mut self, key: u32, config: &Config) -> bool {
        let has_a_job = [config.previous, config.next, config.volume_down, config.volume_up, config.back, config.forward, config.panel, config.tune_in].contains(&key);
        if !self.browser.typing() || has_a_job || [keys::ENTER, stay::BACKSPACE].contains(&key) {
            return false;
        }
        crate::search::typed(key).is_some_and(|typed| self.browser.search.key(typed, &self.library))
    }
}

/// Hands the layer's picture to the game when it was painted anew: gives whether it was taken. Not taken now (the
/// game still draws from every picture of the layer), the one held stays on the screen and the painting is
/// offered again at the next frame.
fn give(layer: &screen::Layer, held: &mut Option<(Picture, u32)>) -> bool {
    // Without pixels it is being painted anew.
    if held.is_some_and(|(_, version)| version == layer.version) || layer.canvas.rested() {
        return false;
    }
    let picture = Picture::set(layer.name, layer.canvas.width, layer.canvas.height, &layer.canvas.pixels);
    if let Some(picture) = picture {
        *held = Some((picture, layer.version));
    }
    picture.is_some()
}

/// How much of the game's width and height what is laid out for 16 to 9 takes.
fn shape() -> [f32; 2] {
    let shape = keys::game_shape() / (WIDTH / HEIGHT);
    if shape >= 1.0 { [1.0 / shape, 1.0] } else { [1.0, shape] }
}

/// The listener has something on to hear the station through: see `listen`.
fn can_hear() -> bool {
    listen::hears(larp::ride(), larp::carried_on())
}

/// The radio menu's own line for the station: the song, or what has to be done before there is one.
fn first_line(now: &Now, link: &Link, device: &str) -> String {
    // One line at most: the panel under the menu says the rest.
    let title = || now.title.chars().take(TITLE_LETTERS).collect::<String>();
    match (now.app, link) {
        (App::Closed, _) => crate::service::named("Open Spotify on this PC"),
        (App::Open, _) if now.uri.is_empty() => crate::service::named("Play something in the Spotify app").chars().take(TITLE_LETTERS).collect(),
        (App::Open, _) => title(),
        (App::WindowClosed, _) => "Open YouTube Music below".to_string(),
        (App::WindowOpen, _) if now.uri.is_empty() => ytmusic::PICK.chars().take(TITLE_LETTERS).collect(),
        (App::WindowOpen, _) => title(),
        (App::NotUsed, Link::Ready) if now.uri.is_empty() => "Pick something to play".to_string(),
        (App::NotUsed, Link::Ready) => title(),
        (App::NotUsed, Link::Starting) => "Starting Spotify".to_string(),
        (App::NotUsed, Link::NeedsPairing) => format!("Pick {device} once in the Spotify app's device list"),
        (App::NotUsed, Link::Missing(_)) => "Finish Spotify Premium in Settings".to_string(),
        (App::NotUsed, Link::NeedsKey) => "Give Spotify its key in Settings".to_string(),
        (App::NotUsed, Link::Down(_)) => "Spotify is not answering".to_string(),
    }
}

/// "Tame Impala  -  Let It Happen"
fn place(now: &Now) -> String {
    if now.by.is_empty() { now.title.clone() } else { format!("{}  -  {}", now.by, now.title) }
}

/// "1:02 / 7:47"
fn time(now: &Now) -> String {
    format!("{} / {}", clock(now.seconds), clock(now.length))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_radio_menus_line_is_the_song_or_what_has_to_be_done_first() {
        let song = Now { uri: "x".into(), title: "A song with a name that goes on and on and on for ever".into(), ..Now::default() };
        let line = |now: &Now, link: Link| first_line(now, &link, "the car");
        assert_eq!(line(&song, Link::Ready), "A song with a name that goes on and on a");
        assert_eq!(line(&Now::default(), Link::Ready), "Pick something to play");
        assert_eq!(line(&Now::default(), Link::Missing("gone".into())), "Finish Spotify Premium in Settings");
        assert_eq!(line(&Now::default(), Link::NeedsPairing), "Pick the car once in the Spotify app's device list");
        // With the Spotify app as the sound, the own player missing is nothing to say.
        let from_app = |app: App, now: &Now| Now { app, ..now.clone() };
        assert_eq!(line(&from_app(App::Open, &song), Link::Missing("gone".into())), "A song with a name that goes on and on a");
        assert_eq!(line(&from_app(App::Open, &Now::default()), Link::NeedsKey), "Play something in the Spotify app");
        assert_eq!(line(&from_app(App::Closed, &Now::default()), Link::Missing("gone".into())), "Open Spotify on this PC");
        // With the YouTube Music window as the source nothing is said of Spotify, however that stands.
        for link in [Link::Ready, Link::NeedsKey, Link::Missing("gone".into())] {
            assert_eq!(line(&from_app(App::WindowOpen, &song), link.clone()), "A song with a name that goes on and on a");
            assert_eq!(line(&from_app(App::WindowOpen, &Now::default()), link.clone()), "Play something in its window");
            assert_eq!(line(&from_app(App::WindowClosed, &Now::default()), link), "Open YouTube Music below");
        }
        assert_eq!((place(&song).len(), time(&Now { seconds: 62.0, length: 467.0, ..Now::default() })), (54, "1:02 / 7:47".to_string()));
    }
}
