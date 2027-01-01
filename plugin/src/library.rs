//! What the listener has on Spotify, as lists fetched once and kept: playlists, saved podcasts and albums,
//! the songs of a playlist or album, the episodes of a show. Fetched on a thread of its own.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::tube::Tube;
use crate::webapi::{Api, Entry};

/// A list older than this is fetched again when it is asked for (what was there shows meanwhile).
const FRESH_FOR: Duration = Duration::from_secs(600);
/// What was played lately changes with every song.
const MORE_FRESH_FOR: Duration = Duration::from_secs(1800);
const RECENT_FRESH_FOR: Duration = Duration::from_secs(60);
const IDLE: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    Playlists,
    Shows,
    Albums,
    /// The albums and playlists last played from, for Home.
    Recent,
    /// The episodes of the show with this URI.
    Episodes(String),
    /// The songs of the playlist or album with this URI, or the liked songs.
    Tracks(String),
}

#[derive(Debug, Clone, Default)]
pub struct Listing {
    pub rows: Vec<Entry>,
    /// All of it is there.
    pub done: bool,
    pub failed: Option<String>,
    fetched_at: Option<Instant>,
}

enum Job {
    Fetch(Source),
}

/// A song to be started inside its playlist or album, and when it was picked.
struct Pick {
    context: String,
    uri: String,
    device: String,
    at: Instant,
}

pub struct Library {
    /// The login. None until there is one: it can be made while the game runs.
    api: Mutex<Option<Arc<Api>>>,
    lists: Mutex<HashMap<Source, Arc<Listing>>>,
    /// The further rows of Home, each with its title.
    more: Mutex<Arc<Vec<(String, Vec<Entry>)>>>,
    /// When they were last asked for, and whether they are to be fetched now.
    more_at: Mutex<Option<Instant>>,
    more_wanted: AtomicBool,
    jobs: Mutex<VecDeque<Job>>,
    /// The last pick not started yet. It does not stand in line behind the lists.
    pick: Mutex<Option<Pick>>,
    /// What could not be started inside its playlist: to be started alone.
    not_started: Mutex<Vec<String>>,
    /// Goes up whenever a list changed, so that what is shown can follow.
    version: AtomicU32,
    /// The source has no library that other programs can read (the YouTube Music window).
    none: bool,
    /// YouTube Music, when this is its library.
    tube: Option<Arc<Tube>>,
    /// Spotify without Premium, when this is its library.
    free: Option<Arc<crate::free::Free>>,
    /// The listener's own files, when this is their library.
    local: Option<Arc<crate::local::Local>>,
    log: fn(&str),
}

impl Library {
    /// `file` holds the login made by `spauth login`; without it there is no library to choose from.
    pub fn new(file: &Path, log: fn(&str)) -> Library {
        let api = Api::open(file);
        log(&match &api {
            Some(api) => format!("Spotify: the listener's library can be read{}", if api.may_play() { "" } else { "; a song picked from a playlist plays alone until spauth login is run again" }),
            None => format!("Spotify: no library login in {} (spauth login makes it): nothing to choose from", file.display()),
        });
        Library { api: Mutex::new(api.map(Arc::new)), lists: Mutex::default(), more: Mutex::default(), more_at: Mutex::default(), more_wanted: AtomicBool::new(false), jobs: Mutex::default(), pick: Mutex::default(), not_started: Mutex::default(), version: AtomicU32::new(0), none: false, tube: None, free: None, local: None, log }
    }

    /// The login, for those who ask Spotify other things than lists.
    pub fn api(&self) -> Option<Arc<Api>> {
        self.api.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    pub fn connected(&self) -> bool {
        self.tube.is_some() || self.free.is_some() || self.api().is_some()
    }

    /// Whose library it is.
    pub fn user(&self) -> Option<String> {
        self.api().map(|api| api.user())
    }

    /// A login was made in `file`: the library is read with it from now on, from the start.
    pub fn connect(&self, file: &Path) -> bool {
        let Some(api) = Api::open(file) else {
            return false;
        };
        (self.log)("Spotify: the listener's library can be read");
        *self.api.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(api));
        self.jobs().clear();
        self.lists().clear();
        self.version.fetch_add(1, Ordering::Relaxed);
        true
    }

    pub fn version(&self) -> u32 {
        self.version.load(Ordering::Relaxed)
    }

    /// Whether Spotify answered when it was last asked for one of the listener's own lists; None until it was.
    pub fn answered(&self) -> Option<bool> {
        let lists = self.lists();
        let own = [Source::Playlists, Source::Shows, Source::Albums, Source::Recent];
        let asked = own.iter().filter_map(|source| lists.get(source)).filter(|listing| listing.done && listing.fetched_at.is_some());
        asked.max_by_key(|listing| listing.fetched_at).map(|listing| listing.failed.is_none())
    }

    /// What was played lately, as far as it is known: asked of Spotify only when the listener agreed to
    /// that at their login.
    pub fn recent(&self) -> Arc<Listing> {
        if self.tube.is_some() {
            return self.get(&Source::Recent);
        }
        if self.api().is_some_and(|api| api.may_recent()) { self.get(&Source::Recent) } else { self.lists().get(&Source::Recent).cloned().unwrap_or_default() }
    }

    /// The further rows of Home, as far as they are there: Spotify's with a login.
    pub fn more(&self) -> Arc<Vec<(String, Vec<Entry>)>> {
        // They are put together from the shows: those first.
        if self.api().is_some() && self.lists().get(&Source::Shows).is_some_and(|shows| shows.done) {
            let mut at = self.more_at.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if at.is_none_or(|at| at.elapsed() >= MORE_FRESH_FOR) {
                *at = Some(Instant::now());
                self.more_wanted.store(true, Ordering::Relaxed);
            }
        }
        self.more.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Fetches the further rows of Home, until `stop`. On a thread of its own: it is some thirty questions, and no
    /// list the listener opens meanwhile is to wait for them.
    pub fn run_more(&self, stop: &AtomicBool) {
        while !stop.load(Ordering::SeqCst) {
            match self.api().filter(|_| self.more_wanted.swap(false, Ordering::Relaxed)) {
                Some(api) => self.fetch_home(&api),
                None => std::thread::sleep(IDLE * 4),
            }
        }
    }

    fn fetch_home(&self, api: &Api) {
        let began = Instant::now();
        let shows = self.lists().get(&Source::Shows).map(|listing| listing.rows.clone()).unwrap_or_default();
        let mut rows: Vec<(String, Vec<Entry>)> = Vec::new();
        api.home(&shows, |title, cards| {
            if !cards.is_empty() {
                rows.push((title, cards));
            }
        });
        // All at once: a row that came between would move the listener's page under them.
        (self.log)(&format!("Spotify: Home has {} more rows, after {:.1} s: {}", rows.len(), began.elapsed().as_secs_f64(), rows.iter().map(|(title, cards)| format!("{title} ({})", cards.len())).collect::<Vec<_>>().join(", ")));
        if !rows.is_empty() {
            *self.more.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::new(rows);
            self.version.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// There is a login, and the listener did not agree in it to our seeing what they played lately.
    pub fn lacks_recent(&self) -> bool {
        self.api().is_some_and(|api| !api.may_recent())
    }

    /// The login is an older one, made before something that is asked for now: logging in again mends it.
    pub fn narrow(&self) -> bool {
        self.api().is_some_and(|api| api.narrow())
    }

    /// The login can save songs to the Liked Songs.
    pub fn may_save(&self) -> bool {
        self.api().is_some_and(|api| api.may_save())
    }

    /// A song was added to the liked songs: their list is fetched anew when it is next looked at, and what is
    /// known of it stays in view until then.
    pub fn liked_changed(&self) {
        let mut lists = self.lists();
        for (_, listing) in lists.iter_mut().filter(|(source, _)| matches!(source, Source::Tracks(of) if of.ends_with(":collection"))) {
            *listing = Arc::new(Listing { fetched_at: None, ..listing.as_ref().clone() });
        }
    }

    /// The id of the listener's app, as the login has it.
    pub fn client_id(&self) -> Option<String> {
        self.api().map(|api| api.client_id()).filter(|id| !id.is_empty())
    }

    /// The liked songs as something to play and to list.
    pub fn liked_songs(&self) -> Option<String> {
        if let Some(tube) = &self.tube {
            return tube.liked_songs();
        }
        match self.api() {
            Some(api) => api.liked_songs(),
            // A library kept here (the demo's) has them when it has their list.
            None => self.lists().keys().find_map(|source| match source {
                Source::Tracks(of) if of.ends_with(":collection") => Some(of.clone()),
                _ => None,
            }),
        }
    }

    /// The list as far as it is known, asking for it when it is not there or old.
    pub fn get(&self, source: &Source) -> Arc<Listing> {
        let known = self.lists().get(source).cloned();
        let fresh_for = if *source == Source::Recent { RECENT_FRESH_FOR } else { FRESH_FOR };
        if known.as_ref().and_then(|listing| listing.fetched_at).is_none_or(|at| at.elapsed() >= fresh_for) {
            let mut jobs = self.jobs();
            if !jobs.iter().any(|job| matches!(job, Job::Fetch(wanted) if wanted == source)) {
                jobs.push_back(Job::Fetch(source.clone()));
            }
        }
        known.unwrap_or_default()
    }

    /// Starts `uri` inside `context` on `device`, so that the rest of the playlist, album or show follows.
    /// False when that cannot be asked of Spotify: the caller starts `uri` alone.
    pub fn play_in(&self, context: &str, uri: &str, device: &str) -> bool {
        if !self.api().is_some_and(|api| api.may_play()) {
            return false;
        }
        *self.pick.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Pick { context: context.to_string(), uri: uri.to_string(), device: device.to_string(), at: Instant::now() });
        true
    }

    /// What `play_in` took but Spotify then refused: to be started alone.
    pub fn take_not_started(&self) -> Vec<String> {
        std::mem::take(&mut *self.not_started.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    /// Starts what is picked, until `stop`. On a thread of its own, so that no list on its way holds a song up.
    pub fn run_picks(&self, stop: &AtomicBool) {
        while !stop.load(Ordering::SeqCst) {
            let pick = self.pick.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
            let (Some(pick), Some(api)) = (pick, self.api()) else {
                std::thread::sleep(IDLE);
                continue;
            };
            match api.play_in(&pick.context, &pick.uri, &pick.device) {
                Ok(()) => (self.log)(&format!("Spotify: Spotify took the pick after {} ms", pick.at.elapsed().as_millis())),
                Err(error) => {
                    (self.log)(&format!("Spotify: could not start it inside {} after {} ms: {error}", pick.context, pick.at.elapsed().as_millis()));
                    self.not_started.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(pick.uri);
                }
            }
        }
    }

    /// Does what was asked, until `stop`. On a thread of its own.
    pub fn run(&self, stop: &AtomicBool) {
        let mut read = 0;
        while !stop.load(Ordering::SeqCst) {
            if let Some(local) = &self.local {
                if std::mem::replace(&mut read, local.version()) != local.version() {
                    self.forget();
                }
                let next = self.jobs().pop_front();
                let Some(Job::Fetch(source)) = next else {
                    std::thread::sleep(IDLE);
                    continue;
                };
                let rows = match &source {
                    Source::Playlists => local.playlists(),
                    Source::Albums => local.albums(),
                    Source::Tracks(of) => local.tracks(of),
                    _ => Vec::new(),
                };
                self.set(&source, Listing { rows, done: local.count().is_some(), failed: None, fetched_at: Some(Instant::now()) });
                continue;
            }
            if let Some(free) = &self.free {
                if free.take_changed() {
                    self.show_added(free);
                }
                let next = self.jobs().pop_front();
                match next {
                    Some(Job::Fetch(Source::Playlists)) => self.set(&Source::Playlists, Listing { rows: free.playlists(), done: true, failed: None, fetched_at: Some(Instant::now()) }),
                    Some(Job::Fetch(Source::Tracks(of))) => {
                        let (rows, failed) = match free.tracks(&of) {
                            Ok(rows) => (rows, None),
                            Err(error) => (Vec::new(), Some(error)),
                        };
                        self.set(&Source::Tracks(of), Listing { rows, done: true, failed, fetched_at: Some(Instant::now()) });
                    }
                    Some(Job::Fetch(source)) => self.set(&source, Listing { done: true, fetched_at: Some(Instant::now()), ..Listing::default() }),
                    _ => std::thread::sleep(IDLE),
                }
                continue;
            }
            if let Some(tube) = &self.tube {
                if let Some(gone) = tube.take_links_changed() {
                    self.show_links(tube, &gone);
                }
                let next = self.jobs().pop_front();
                match next {
                    Some(Job::Fetch(source)) => self.fetch_tube(tube, &source),
                    _ => std::thread::sleep(IDLE),
                }
                continue;
            }
            // Without a login there is nothing to ask; one may come.
            let Some(api) = self.api() else {
                std::thread::sleep(IDLE * 4);
                continue;
            };
            let api = &*api;
            let next = self.jobs().pop_front();
            match next {
                None => std::thread::sleep(IDLE),
                Some(Job::Fetch(source)) => self.fetch(api, &source),
            }
        }
    }

    fn fetch_tube(&self, tube: &Tube, source: &Source) {
        let before = self.lists().get(source).cloned().unwrap_or_default();
        let own = tube.signed_in();
        let fetched = match source {
            Source::Playlists => tube.playlists(),
            Source::Shows => tube.shows(),
            Source::Albums => tube.albums(),
            Source::Recent => Ok(tube.recent()),
            Source::Episodes(of) | Source::Tracks(of) => tube.tracks(of),
        };
        // It turned out that nobody is signed in: the public lists are asked for instead.
        if own && !tube.signed_in() {
            self.jobs().push_front(Job::Fetch(source.clone()));
            return;
        }
        let (rows, failed) = match fetched {
            Ok(rows) => (rows, None),
            Err(error) => {
                (self.log)(&format!("YouTube Music: a list did not come: {error}"));
                (before.rows.clone(), Some(error))
            }
        };
        let rows = if *source == Source::Playlists { tube.with_links(rows) } else { rows };
        self.set(source, Listing { rows, done: true, failed, fetched_at: Some(Instant::now()) });
    }

    /// A playlist was added by its link, or those in `gone` were taken away: shown at once, nothing is asked.
    /// A list that has not come yet gets them when it does.
    fn show_links(&self, tube: &Tube, gone: &[String]) {
        let known = self.lists().get(&Source::Playlists).cloned();
        if let Some(listing) = known.filter(|listing| listing.done) {
            let mut listing = listing.as_ref().clone();
            listing.rows.retain(|row| !gone.contains(&row.uri));
            listing.rows = tube.with_links(listing.rows);
            self.set(&Source::Playlists, listing);
        }
    }

    /// The same without Premium: the new one stands in the row the moment it is added.
    fn show_added(&self, free: &crate::free::Free) {
        let known = self.lists().get(&Source::Playlists).cloned();
        match known.filter(|listing| listing.done) {
            Some(listing) => self.set(&Source::Playlists, Listing { rows: free.with_added(&listing.rows), ..listing.as_ref().clone() }),
            None => self.jobs().push_front(Job::Fetch(Source::Playlists)),
        }
    }

    /// Playlists can be added to it by their link: it has the card for that.
    pub fn takes_links(&self) -> bool {
        self.free.is_some() || self.tube.is_some()
    }

    /// Spotify without Premium, when this is its library.
    pub fn free(&self) -> Option<&Arc<crate::free::Free>> {
        self.free.as_ref()
    }

    pub fn of_free(free: Arc<crate::free::Free>, log: fn(&str)) -> Library {
        Library { free: Some(free), log, ..Library::with(&[]) }
    }

    /// The listener's own files, when this is their library.
    pub fn local(&self) -> Option<&Arc<crate::local::Local>> {
        self.local.as_ref()
    }

    pub fn of_local(local: Arc<crate::local::Local>, log: fn(&str)) -> Library {
        Library { local: Some(local), log, ..Library::with(&[]) }
    }

    /// YouTube Music, when this is its library.
    pub fn tube(&self) -> Option<&Arc<Tube>> {
        self.tube.as_ref()
    }

    /// The listener signed in or out: everything is asked for anew.
    pub fn forget(&self) {
        self.lists().clear();
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    /// The playlist, album or show with this URI, where one of the lists has it.
    pub fn named(&self, uri: &str) -> Option<Entry> {
        self.lists().values().flat_map(|listing| &listing.rows).find(|row| row.uri == uri).cloned()
    }

    fn fetch(&self, api: &Api, source: &Source) {
        let before = self.lists().get(source).cloned().unwrap_or_default();
        // What was there stays in view until the first page of the new list has come.
        let mut fresh = Listing { fetched_at: Some(Instant::now()), ..Listing::default() };
        let fetched = match source {
            Source::Playlists => api.playlists().map(|rows| fresh.rows = rows),
            Source::Shows => api.shows().map(|rows| fresh.rows = rows),
            Source::Albums => api.albums().map(|rows| fresh.rows = rows),
            Source::Recent => {
                let playlists = self.lists().get(&Source::Playlists).map(|listing| listing.rows.clone()).unwrap_or_default();
                api.recent(&playlists).map(|rows| fresh.rows = rows)
            }
            Source::Episodes(show) => api.episodes(show, |mut page| {
                fresh.rows.append(&mut page);
                self.set(source, fresh.clone());
            }),
            Source::Tracks(of) => api.tracks(of, |mut page| {
                fresh.rows.append(&mut page);
                self.set(source, fresh.clone());
            }),
        };
        // Spotify's own playlists it keeps from apps: what is in one is on its public page.
        let fetched = match (fetched, source) {
            (Err(_), Source::Tracks(of)) if of.contains(":playlist:") && fresh.rows.is_empty() => crate::free::on_its_page(of).map(|rows| fresh.rows = rows),
            (fetched, _) => fetched,
        };
        match fetched {
            Ok(()) => fresh.done = true,
            Err(error) => {
                (self.log)(&format!("Spotify: the library did not answer: {error}"));
                fresh = Listing { rows: if fresh.rows.is_empty() { before.rows.clone() } else { fresh.rows }, done: true, failed: Some(error), fetched_at: Some(Instant::now()) };
            }
        }
        self.set(source, fresh);
    }

    pub(crate) fn set(&self, source: &Source, listing: Listing) {
        let mut lists = self.lists();
        lists.insert(source.clone(), Arc::new(listing));
        // What the lists hold of the heap, about: each row's fields and its texts.
        let rows = lists.values().flat_map(|listing| &listing.rows);
        let bytes = rows.clone().map(|row| size_of::<Entry>() + row.title.len() + row.by.len() + row.uri.len() + row.image.len() + row.thumb.len()).sum();
        crate::mem::hold(crate::mem::Holder::Library, bytes, rows.count());
        drop(lists);
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    fn lists(&self) -> MutexGuard<'_, HashMap<Source, Arc<Listing>>> {
        self.lists.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn jobs(&self) -> MutexGuard<'_, VecDeque<Job>> {
        self.jobs.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The library of a source that gives other programs none: always empty.
    pub fn none() -> Library {
        Library { none: true, ..Library::with(&[]) }
    }

    /// YouTube Music's, which is browsed without a login.
    pub fn of_tube(tube: Arc<Tube>, log: fn(&str)) -> Library {
        Library { tube: Some(tube), log, ..Library::with(&[]) }
    }

    /// What the phone says where a library that is not connected would be, and what to do about it.
    pub fn why_not(&self) -> (&'static str, &'static str) {
        if crate::service::chosen().is_some() { ("It plays what your app plays", "Pick your music in the app on your PC") } else if self.none { ("YouTube Music has no library here", "Pick your music in its window on the PC") } else { ("Your library is not connected", "The radio menu's Settings lead you through it") }
    }

    /// A library with these lists and no Spotify behind it, for tests and previews.
    pub fn with(lists: &[(Source, Vec<Entry>)]) -> Library {
        let library = Library { api: Mutex::new(None), lists: Mutex::default(), more: Mutex::default(), more_at: Mutex::default(), more_wanted: AtomicBool::new(false), jobs: Mutex::default(), pick: Mutex::default(), not_started: Mutex::default(), version: AtomicU32::new(0), none: false, tube: None, free: None, local: None, log: |_| {} };
        for (source, rows) in lists {
            library.set(source, Listing { rows: rows.clone(), done: true, failed: None, fetched_at: Some(Instant::now()) });
        }
        library
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playlist_added_by_its_link_is_shown_at_once_and_gone_when_it_is_taken_away() {
        let folder = std::env::temp_dir().join(format!("library-links-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("my-youtube-playlists.txt"), "yt:playlist:VLPL1\tMine\n").unwrap();
        let tube = Arc::new(Tube::new(folder.clone(), Arc::new(crate::desktop::Desktop::new(folder.join("note.txt"), 100, |_| {})), |_| {}));
        let library = Library::of_tube(tube.clone(), |_| {});
        assert!(library.takes_links() && !Library::with(&[]).takes_links());
        let titles = || library.lists().get(&Source::Playlists).map(|listing| listing.rows.iter().map(|row| row.title.clone()).collect::<Vec<_>>());
        // Nothing has come yet: nothing is made up.
        library.show_links(&tube, &[]);
        assert_eq!(titles(), None);
        let row = |id: &str, title: &str| Entry { uri: format!("yt:playlist:VL{id}"), title: title.into(), ..Entry::default() };
        library.set(&Source::Playlists, Listing { rows: vec![row("PL1", "Theirs"), row("PL2", "Hits")], done: true, ..Listing::default() });
        library.show_links(&tube, &[]);
        assert_eq!(titles().unwrap(), ["Mine", "Hits"]);
        assert!(tube.remove_link("yt:playlist:VLPL1").is_some());
        library.show_links(&tube, &tube.take_links_changed().unwrap());
        assert_eq!(titles().unwrap(), ["Hits"]);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn spotify_answered_only_when_a_list_of_the_listeners_came_and_the_last_one_counts() {
        let library = Library::with(&[]);
        assert_eq!(library.answered(), None);
        let start = Instant::now();
        let came = |after: u64, failed: Option<&str>, done: bool| Listing { rows: Vec::new(), done, failed: failed.map(str::to_string), fetched_at: Some(start + Duration::from_secs(after)) };
        // Someone's playlist that Spotify does not list says nothing of the login; nor does a list still coming.
        library.set(&Source::Tracks("spotify:playlist:1".into()), came(1, Some("404"), true));
        library.set(&Source::Playlists, came(1, None, false));
        assert_eq!(library.answered(), None);
        library.set(&Source::Playlists, came(1, None, true));
        assert_eq!(library.answered(), Some(true));
        library.set(&Source::Albums, came(2, Some("no answer"), true));
        assert_eq!(library.answered(), Some(false));
        library.set(&Source::Shows, came(3, None, true));
        assert_eq!(library.answered(), Some(true));
    }
}
