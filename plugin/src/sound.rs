//! Where the station's sound comes from: Spotify's own player run beside the game (`soloist`), which the
//! listener sets up once, or, until they have, the Spotify app on this PC (`desktop`); or, when the
//! listener chose YouTube Music on the Settings page, that service's window (`ytmusic`), taken as the app
//! is. The rest of the station asks here and does not care which.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::desktop::Desktop;
use crate::local::Local;
use crate::soloist::{App, Link, Now, Soloist};
use crate::tube::Tube;

/// Whether the station takes its sound from the Spotify app, with the own player standing like `link`.
/// `lite`: the app may be used at all. `was`: it is used now.
///
/// The app serves while the own player is not set up (no program, or no key). A player that is starting
/// or does not answer changes nothing: one without a key is started over every few seconds. A player
/// that runs takes over.
pub fn from_app(lite: bool, link: &Link, was: bool) -> bool {
    lite && match link {
        Link::Missing(_) | Link::NeedsKey => true,
        Link::Starting | Link::Down(_) => was,
        Link::NeedsPairing | Link::Ready => false,
    }
}

pub struct Sound {
    own: Arc<Soloist>,
    /// None when the settings file says the app is not to be used.
    app: Option<Arc<Desktop>>,
    from_app: AtomicBool,
    /// The YouTube Music window's side; and whether the listener chose it.
    window: Option<Arc<Desktop>>,
    from_window: AtomicBool,
    /// Spotify without Premium: its web player plays, in the browser YouTube Music has.
    free: AtomicBool,
    /// SoundCloud's and Apple Music's apps, as `service` numbers them; and which is the source, from 1 on (0: none).
    services: Vec<Arc<Desktop>>,
    service: AtomicUsize,
    /// What plays there, and the browser it plays in.
    tube: Option<Arc<Tube>>,
    /// The listener's own files; and whether their station is the one that is listened to and looked at. The other
    /// source stays chosen underneath, and is what the other station gives.
    local: Option<Arc<Local>>,
    on_local: AtomicBool,
}

impl Sound {
    pub fn new(own: Arc<Soloist>, app: Option<Arc<Desktop>>) -> Sound {
        Sound { own, app, from_app: AtomicBool::new(false), window: None, from_window: AtomicBool::new(false), free: AtomicBool::new(false), services: Vec::new(), service: AtomicUsize::new(0), tube: None, local: None, on_local: AtomicBool::new(false) }
    }

    /// The same with the YouTube Music window to choose as well.
    pub fn and_window(self, window: Arc<Desktop>, folder: PathBuf, log: fn(&str)) -> Sound {
        Sound { tube: Some(Arc::new(Tube::new(folder, window.clone(), log))), window: Some(window), ..self }
    }

    /// The same with the station of the listener's own files.
    pub fn and_local(self, local: Option<Arc<Local>>) -> Sound {
        Sound { local, ..self }
    }

    /// The same with SoundCloud's and Apple Music's apps to choose as well.
    pub fn and_services(self, services: Vec<Arc<Desktop>>) -> Sound {
        Sound { services, ..self }
    }

    /// SoundCloud or Apple Music was chosen, or something else again. After `take_free`.
    pub fn take_service(&self, which: Option<usize>) {
        let now = which.filter(|which| *which < self.services.len()).map_or(0, |which| which + 1);
        if self.service.swap(now, Ordering::Relaxed) != now {
            self.own.park(now != 0 || self.unseen());
        }
    }

    /// Which service's app the Spotify station takes its sound from, whichever station is listened to.
    pub fn service_chosen(&self) -> Option<usize> {
        self.service.load(Ordering::Relaxed).checked_sub(1)
    }

    /// The same while that station is the one listened to.
    pub fn service(&self) -> Option<usize> {
        self.service_chosen().filter(|_| self.local().is_none())
    }

    pub fn services_themselves(&self) -> &[Arc<Desktop>] {
        &self.services
    }

    pub fn take_local(&self, on: bool) {
        self.on_local.store(on && self.local.is_some(), Ordering::Relaxed);
    }

    /// The listener's own files, while theirs is the station.
    pub fn local(&self) -> Option<&Arc<Local>> {
        self.local.as_ref().filter(|_| self.on_local.load(Ordering::Relaxed))
    }

    /// The same, listened to or not.
    pub fn local_itself(&self) -> Option<&Arc<Local>> {
        self.local.as_ref()
    }

    /// The Spotify station's source is YouTube Music, whichever station is listened to.
    pub fn window_chosen(&self) -> bool {
        self.from_window.load(Ordering::Relaxed)
    }

    /// An unseen browser plays: YouTube's player, or Spotify's for those without Premium.
    fn unseen(&self) -> bool {
        self.window_chosen() || self.free.load(Ordering::Relaxed)
    }

    /// The browser's side, while it is the source.
    pub fn tube(&self) -> Option<&Arc<Tube>> {
        self.tube.as_ref().filter(|_| self.unseen() && self.local().is_none())
    }

    /// The same, chosen or not.
    pub fn tube_itself(&self) -> Option<&Arc<Tube>> {
        self.tube.as_ref()
    }

    /// The listener chose the YouTube Music window for the source, or Spotify again: from `choose` on.
    pub fn take_window(&self, on: bool) {
        let on = on && self.window.is_some();
        if self.from_window.swap(on, Ordering::Relaxed) != on {
            self.own.park(on);
        }
    }

    /// Spotify without Premium was chosen, or something else again. After `take_window`.
    pub fn take_free(&self, on: bool) {
        let on = on && self.window.is_some();
        if self.free.swap(on, Ordering::Relaxed) != on {
            self.own.park(on || self.window_chosen());
        }
    }

    pub fn is_free(&self) -> bool {
        self.free.load(Ordering::Relaxed) && self.local().is_none()
    }

    /// The sound is the YouTube Music window's: nothing of Spotify is started or asked then.
    pub fn is_window(&self) -> bool {
        self.window_chosen() && self.local().is_none()
    }

    /// Where the music comes from, for the page that says whether all is there.
    pub fn music(&self) -> crate::check::Music {
        use crate::check::Music;
        match () {
            () if self.local().is_some() => Music::Files,
            () if self.window_chosen() => Music::Tube,
            () if self.is_free() => Music::Free,
            () if self.service_chosen().is_some() => Music::Service,
            () => Music::Spotify,
        }
    }

    /// What plays the music, for the page that says what the mod takes.
    pub fn player(&self) -> crate::usage::Player {
        use crate::usage::Player;
        match self.own().process() {
            _ if self.local().is_some() => Player::Inside,
            _ if self.tube().is_some() => Player::Browser,
            _ if matches!(self.from(), App::Open | App::Closed) => Player::App,
            0 => Player::Nothing,
            pid => Player::Own(pid),
        }
    }

    /// The window's side, chosen or not.
    pub fn window_itself(&self) -> Option<&Arc<Desktop>> {
        self.window.as_ref()
    }

    /// The own player is not started at all (the demo with sound): the app serves from the first moment.
    pub fn from_the_app(&self) {
        self.from_app.store(true, Ordering::Relaxed);
    }

    /// The own player: what is set up on the Settings page.
    pub fn own(&self) -> &Arc<Soloist> {
        &self.own
    }

    /// Chooses where the sound comes from, as the own player stands now. Asked now and then, never by the
    /// game's audio. Gives whether it is the app.
    pub fn choose(&self) -> bool {
        let window = self.unseen();
        if let Some(side) = &self.window {
            side.want(window);
        }
        let service = self.service_chosen();
        for (which, side) in self.services.iter().enumerate() {
            side.want(service == Some(which));
        }
        let from = !window && service.is_none() && from_app(self.app.is_some(), &self.own.link(), self.from_app.load(Ordering::Relaxed));
        self.from_app.store(from, Ordering::Relaxed);
        if let Some(app) = &self.app {
            app.want(from);
        }
        from
    }

    /// The Spotify app's side, used or not; None when it is switched off.
    pub fn app_itself(&self) -> Option<&Arc<Desktop>> {
        self.app.as_ref()
    }

    /// The app, or the window, while the sound is taken from it.
    fn app(&self) -> Option<&Arc<Desktop>> {
        if self.unseen() {
            return self.window.as_ref();
        }
        if let Some(which) = self.service_chosen() {
            return self.services.get(which);
        }
        self.app.as_ref().filter(|_| self.from_app.load(Ordering::Relaxed))
    }

    /// Where the Spotify app stands, when the station takes its sound from it.
    pub fn from(&self) -> App {
        // What YouTube Music plays is picked here, as with the own player; and so are the listener's own files.
        if self.unseen() || self.local().is_some() { App::NotUsed } else { self.app().map_or(App::NotUsed, |app| app.app()) }
    }

    /// The game wants `out.len() / 2` frames now. Never waits: what is not ready is silence.
    pub fn fill(&self, out: &mut [i16], own: bool) {
        match self.app() {
            Some(app) => app.fill(out, own),
            None => self.own.fill(out, own),
        }
    }

    pub fn now(&self) -> Now {
        if let Some(local) = self.local() {
            return local.now();
        }
        if let Some(tube) = self.tube() {
            return tube.now();
        }
        self.app().map_or_else(|| self.own.now(), |app| app.now())
    }

    /// Whether the listener's own radio asks for the station's sound, and whether what it is given is more than silence.
    pub fn hearing(&self) -> (bool, bool) {
        self.app().map_or_else(|| self.own.hearing(), |app| app.hearing())
    }

    /// How the own player stands.
    pub fn link(&self) -> Link {
        self.own.link()
    }

    /// The cover of what the app plays, once after it changed: its name and the picture's file.
    pub fn take_cover(&self) -> Option<(String, Arc<Vec<u8>>)> {
        if self.unseen() {
            return None;
        }
        self.app()?.take_cover()
    }

    /// Pauses or carries on. Gives whether it is paused now.
    pub fn toggle_pause(&self) -> bool {
        if let Some(local) = self.local() {
            return local.toggle_pause();
        }
        if let Some(tube) = self.tube() {
            return tube.toggle_pause();
        }
        self.app().map_or_else(|| self.own.toggle_pause(), |app| app.toggle_pause())
    }

    /// Goes to the next song or the one before. Gives what to tell the listener.
    pub fn skip(&self, forward: bool) -> String {
        if let Some(local) = self.local() {
            local.skip(forward);
        } else if let Some(tube) = self.tube() {
            tube.skip(forward);
        } else if let Some(app) = self.app() {
            if !app.skip(forward) {
                return "Live radio: songs cannot be skipped".to_string();
            }
        } else {
            self.own.skip(forward);
        }
        (if forward { "Next" } else { "Previous" }).to_string()
    }

    /// False when what plays cannot be moved in.
    pub fn seek_by(&self, seconds: f64) -> bool {
        if let Some(local) = self.local() {
            local.seek_by(seconds);
            return true;
        }
        if let Some(tube) = self.tube() {
            return tube.seek_by(seconds);
        }
        match self.app() {
            Some(app) => app.seek_by(seconds),
            None => {
                self.own.seek_by(seconds);
                true
            }
        }
    }

    /// One step louder or quieter. Gives the volume, 0 to 100.
    pub fn step_volume(&self, up: bool) -> u32 {
        if let Some(local) = self.local() {
            return local.step_volume(up);
        }
        self.app().map_or_else(|| self.own.step_volume(up), |app| app.step_volume(up))
    }

    /// Gives whether shuffle is on now; None when what plays cannot be shuffled.
    pub fn toggle_shuffle(&self) -> Option<bool> {
        if let Some(local) = self.local() {
            return Some(local.toggle_shuffle());
        }
        self.app().map_or_else(|| self.own.toggle_shuffle(), |app| app.toggle_shuffle())
    }

    /// Starts `uri` on the own player. False while the sound is the app's: it plays what is picked in it.
    pub fn play(&self, uri: &str) -> bool {
        if let Some(local) = self.local() {
            return local.play(uri, None);
        }
        if self.app().is_some() {
            return false;
        }
        self.own.play(uri);
        true
    }

    /// Something was started on the own player from elsewhere at the listener's wish.
    pub fn started(&self) {
        self.own.started();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soloist::Settings;

    #[test]
    fn the_app_serves_until_the_own_player_runs_and_never_when_it_is_switched_off() {
        let (missing, down) = (Link::Missing("not there".into()), Link::Down("ended".into()));
        for link in [&missing, &Link::NeedsKey] {
            assert!(from_app(true, link, false) && from_app(true, link, true));
        }
        // A player without a key is started over every few seconds: the app stays the source meanwhile.
        for link in [&Link::Starting, &down] {
            assert!(from_app(true, link, true) && !from_app(true, link, false));
        }
        // A player that runs takes over, also one that waits to be picked in the Spotify app.
        for link in [&Link::NeedsPairing, &Link::Ready] {
            assert!(!from_app(true, link, true) && !from_app(true, link, false));
        }
        for link in [&missing, &Link::NeedsKey, &Link::Starting, &down, &Link::NeedsPairing, &Link::Ready] {
            assert!(!from_app(false, link, true) && !from_app(false, link, false));
        }
    }

    #[test]
    fn with_youtube_music_chosen_its_window_is_asked_and_spotify_is_left_alone_until_it_is_chosen_again() {
        let settings = Settings { folder: Default::default(), device: String::new(), start: String::new(), volume: 80, log_file: Default::default() };
        let folder = std::env::temp_dir().join("radio-sound-test-no-such-folder");
        let app = Arc::new(Desktop::new(folder.join("spotify-app-volume.txt"), 64, |_| {}));
        let window = Arc::new(Desktop::new(folder.join(crate::ytmusic::NOTE), 40, |_| {}));
        let sound = Sound::new(Arc::new(Soloist::new(settings, |_| {})), Some(app)).and_window(window, folder.clone(), |_| {});
        assert!(!sound.is_window());
        assert_eq!(sound.from(), App::NotUsed);
        sound.take_window(true);
        // The Spotify app is not the source then, whatever the own player lacks.
        assert!(!sound.choose() && sound.is_window());
        assert_eq!((sound.from(), sound.now().app, sound.now().volume), (App::NotUsed, App::NotUsed, 40));
        // Nothing of Spotify is started, and a window that is not there plays nothing.
        assert!(!sound.play("spotify:track:1") && !sound.seek_by(5.0) && sound.toggle_pause() && sound.toggle_shuffle().is_none());
        let mut out = [7i16; 4];
        sound.fill(&mut out, true);
        assert_eq!((out, sound.now().heard, sound.own().now().heard), ([0; 4], true, false));
        sound.take_window(false);
        sound.choose();
        assert_eq!((sound.from(), sound.now().volume), (App::NotUsed, 80));
        // Without a window's side (the demo) it cannot be chosen.
        let settings = Settings { folder: Default::default(), device: String::new(), start: String::new(), volume: 80, log_file: Default::default() };
        let bare = Sound::new(Arc::new(Soloist::new(settings, |_| {})), None);
        bare.take_window(true);
        assert!(!bare.is_window());
    }

    #[test]
    fn with_the_app_switched_off_everything_goes_to_the_own_player() {
        let settings = Settings { folder: Default::default(), device: String::new(), start: String::new(), volume: 80, log_file: Default::default() };
        let sound = Sound::new(Arc::new(Soloist::new(settings, |_| {})), None);
        assert!(!sound.choose());
        assert_eq!((sound.from(), sound.now().volume, sound.step_volume(true)), (App::NotUsed, 80, 88));
        assert!(sound.take_cover().is_none() && sound.play("spotify:track:1") && sound.seek_by(5.0));
        let mut out = [7i16; 4];
        sound.fill(&mut out, true);
        assert_eq!((out, sound.now().heard), ([0; 4], true));
    }

    #[test]
    fn with_no_own_player_the_app_is_asked_and_a_closed_app_plays_nothing() {
        let settings = Settings { folder: Default::default(), device: String::new(), start: String::new(), volume: 80, log_file: Default::default() };
        let app = Arc::new(Desktop::new(std::env::temp_dir().join("radio-sound-test-no-such-note.txt"), 64, |_| {}));
        let sound = Sound::new(Arc::new(Soloist::new(settings, |_| {})), Some(app.clone()));
        // Nothing is known of the own player yet: it is not passed over.
        assert!(!sound.choose());
        assert_eq!(sound.from(), App::NotUsed);
        // Nobody looks for the app in this test: it counts as closed, and nothing crashes or plays.
        app.want(true);
        let now = app.now();
        assert_eq!((now.app, now.uri.as_str(), now.paused, now.volume), (App::Closed, "", true, 64));
        // Asked to carry on with nobody hearing the station, it stays paused: the app is not set playing aloud.
        assert!(app.toggle_pause() && !app.seek_by(5.0) && app.toggle_shuffle().is_none() && app.take_cover().is_none());
        assert_eq!(app.step_volume(false), 56);
        let mut out = [7i16; 4];
        app.fill(&mut out, true);
        assert_eq!((out, app.now().heard, app.holding()), ([0; 4], true, false));
    }
}
