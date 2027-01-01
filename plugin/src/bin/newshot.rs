//! Paints the pages of YouTube, of Spotify without Premium and of the choice between them, with what the
//! services say right now.   newshot <covers folder> <backdrop.png> <out folder>
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use spotify_radio::app::{App as Phone, Around};
use spotify_radio::browse::{self, Browser, Key};
use spotify_radio::covers::Covers;
use spotify_radio::desktop::Desktop;
use spotify_radio::free::{self, Free};
use spotify_radio::glass::{Glass, Press};
use spotify_radio::grid::{self, Way};
use spotify_radio::library::{Library, Source};
use spotify_radio::modes::{Modes, Repeat};
use spotify_radio::paint::Canvas;
use spotify_radio::prefs::Prefs;
use spotify_radio::remote::View;
use spotify_radio::screen::{self, HEIGHT, Hints, Layer, Look, Screen, Sprite, WIDTH, preview};
use spotify_radio::soloist::{App, Now};
use spotify_radio::stay::Foot;
use spotify_radio::tube::Tube;
use spotify_radio::ytmusic;

static STOP: AtomicBool = AtomicBool::new(false);

fn settle(library: &Library, covers: &Covers, mut paint: impl FnMut() -> Vec<Sprite>) -> Vec<Sprite> {
    let (started, mut seen, mut quiet) = (Instant::now(), (0, 0), Instant::now());
    loop {
        paint();
        let state = (library.version(), covers.version());
        if state != seen || !covers.idle() {
            (seen, quiet) = (state, Instant::now());
        }
        if quiet.elapsed() > Duration::from_millis(2500) || started.elapsed() > Duration::from_secs(45) {
            std::thread::sleep(Duration::from_millis(300));
            return paint();
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn save(out: &Path, name: &str, under: &Canvas, layers: &[Layer], sprites: &[Sprite]) {
    let frame = preview(under, layers, sprites);
    image::RgbaImage::from_raw(frame.width, frame.height, frame.pixels).expect("a frame").save(out.join(format!("{name}.png"))).expect("saving");
    println!("{name}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = Path::new(&args[3]);
    std::fs::create_dir_all(out).expect("the out folder");
    let covers = Arc::new(Covers::new(args[1].clone().into()));
    for _ in 0..4 {
        let covers = covers.clone();
        std::thread::spawn(move || covers.run(&STOP));
    }
    let backdrop = image::open(&args[2]).expect("the backdrop").resize_exact(WIDTH as u32, HEIGHT as u32, image::imageops::FilterType::Triangle).to_rgba8();
    let under = Canvas { width: WIDTH as u32, height: HEIGHT as u32, pixels: backdrop.into_raw() };
    let log = |text: &str| println!("   . {text}");
    let mut screen = Screen::new(covers.clone()).expect("a font");
    let mut glass = Glass::new(covers.clone()).expect("a font");
    let mut prefs = Prefs::first(true, 3.0);
    let (pad, keyboard) = (Hints::pad(), Hints::keyboard("P".into(), ["PgUp".into(), "PgDn".into()], ["[".into(), "]".into()]));
    let folder = out.join("data");
    std::fs::create_dir_all(&folder).expect("a folder");
    let tube = Arc::new(Tube::new(folder.clone(), Arc::new(Desktop::new(folder.join("note.txt"), 100, log)), log));
    let of_tube = Arc::new(Library::of_tube(tube.clone(), log));
    let free_side = Arc::new(Free::new(folder.clone(), log));
    let of_free = Arc::new(Library::of_free(free_side.clone(), log));
    for library in [&of_tube, &of_free] {
        let library = library.clone();
        std::thread::spawn(move || library.run(&STOP));
    }
    let inside = Foot::Inside { pad: true, lasts: None };
    // The page itself; the bar of how far it is comes over it in the game.
    let keep = |name: &str, glass: &Glass| {
        let page = &glass.layers[0].canvas;
        image::RgbaImage::from_raw(page.width, page.height, page.pixels.clone()).expect("a page").save(out.join(format!("{name}.png"))).expect("saving");
        println!("{name}");
    };
    let nothing = Now { paused: true, ..Now::default() };

    // The choice.
    let mut browser = Browser::on(0, 8);
    (browser.choosing, browser.first_choice) = (Some(0), true);
    screen.stay = inside;
    let sprites = settle(&of_free, &covers, || screen.panel(&browser, &of_free, &nothing, &pad, &[], Look::of(&prefs)));
    save(out, "a1-choice", &under, &screen.layers, &sprites);
    let mut phone = Phone::default();
    phone.choosing = Some(1);
    let view = View::default();
    settle(&of_free, &covers, || glass.app_page(&phone, &of_free, &view, &nothing, Look::of(&prefs), true, ""));
    keep("a2-phone-choice", &glass);

    // SoundCloud and Apple Music: the choice, what plays, nothing yet, the settings, the phone.
    let none = Library::none();
    for (which, name) in [(0, "soundcloud"), (1, "applemusic")] {
        spotify_radio::service::choose(Some(which));
        let songs: Vec<_> = spotify_radio::demo::lists().into_iter().filter(|(source, _)| matches!(source, spotify_radio::library::Source::Tracks(_))).flat_map(|(_, rows)| rows).collect();
        for song in songs.iter().skip(which * 5).step_by(3).take(5) {
            spotify_radio::service::heard(&Now { title: song.title.clone(), by: song.by.clone(), cover: song.image.clone(), ..Now::default() });
        }
        let song = &songs[which * 5 + 12];
        prefs.source = spotify_radio::prefs::SERVICES + which;
        screen.anew();
        let mut choice = Browser::on(0, 8);
        choice.choosing = Some(prefs.source);
        let sprites = settle(&none, &covers, || screen.panel(&choice, &none, &nothing, &pad, &[], Look::of(&prefs)));
        save(out, &format!("s{which}-choice"), &under, &screen.layers, &sprites);
        let mut home = Browser::on(browse::HOME, 11);
        home.only(&browse::NO_LIBRARY);
        home.enter();
        for (state, now) in [("closed", Now { app: App::Closed, ..nothing.clone() }), ("open", Now { app: App::Open, ..nothing.clone() }), ("plays", Now { app: App::Open, uri: "app:x".into(), title: song.title.clone(), by: song.by.clone(), cover: song.image.clone(), paused: false, volume: 60, ready: true, ..Now::default() })] {
            let sprites = settle(&none, &covers, || screen.panel(&home, &none, &now, &pad, &[], Look::of(&prefs)));
            save(out, &format!("s{which}-{state}"), &under, &screen.layers, &sprites);
            let sprites = settle(&none, &covers, || screen.bar(&now, true, &pad, "Play something in its app", Look::of(&prefs)));
            save(out, &format!("s{which}-bar-{state}"), &under, &screen.layers, &sprites);
            let phone = Phone::default();
            let view = View::default();
            settle(&none, &covers, || glass.app_page(&phone, &none, &view, &now, Look::of(&prefs), true, ""));
            keep(&format!("s{which}-phone-{state}"), &glass);
        }
        let lines = screen::lines(&spotify_radio::service::get(which).expect(name).rows(true, "A"), &prefs);
        let mut settings = Browser::on(browse::SETTINGS, lines.len());
        settings.only(&browse::NO_LIBRARY);
        settings.enter();
        let open = Now { app: App::Open, ..nothing.clone() };
        let sprites = settle(&none, &covers, || screen.panel(&settings, &none, &open, &pad, &lines, Look::of(&prefs)));
        save(out, &format!("s{which}-settings"), &under, &screen.layers, &sprites);
    }
    spotify_radio::service::choose(None);
    screen.anew();
    if std::env::var_os("SERVICES_ONLY").is_some() {
        return;
    }

    // Without Premium.
    free::choose(true);
    prefs.source = spotify_radio::prefs::FREE;
    println!("{}", free_side.add(Some("https://open.spotify.com/playlist/37i9dQZF1DX4WYpdgoIcn6?si=x")));
    let since = Instant::now();
    let news = loop {
        if let Some(news) = free_side.take_news() {
            break news;
        }
        assert!(since.elapsed() < Duration::from_secs(20), "no news");
        std::thread::sleep(Duration::from_millis(50));
    };
    println!("{news} after {:.1} s", since.elapsed().as_secs_f64());
    browser = Browser::on(browse::HOME, 8);
    browser.only(&browse::FREE);
    browser.enter();
    let open = Now { app: App::Open, ..nothing.clone() };
    settle(&of_free, &covers, || screen.panel(&browser, &of_free, &open, &pad, &[], Look::of(&prefs)));
    grid::step(&mut browser, Way::Down, &of_free);
    let said = Hints { said: news, ..Hints::pad() };
    let sprites = settle(&of_free, &covers, || screen.panel(&browser, &of_free, &open, &said, &[], Look::of(&prefs)));
    save(out, "b1-free-added", &under, &screen.layers, &sprites);
    println!("take on it: {:?}", grid::press(&mut browser, Key::Take, &of_free));
    grid::step(&mut browser, Way::Right, &of_free);
    grid::press(&mut browser, Key::Take, &of_free);
    settle(&of_free, &covers, || screen.panel(&browser, &of_free, &open, &pad, &[], Look::of(&prefs)));
    grid::step(&mut browser, Way::Down, &of_free);
    let sprites = settle(&of_free, &covers, || screen.panel(&browser, &of_free, &open, &pad, &[], Look::of(&prefs)));
    save(out, "b2-free-opened", &under, &screen.layers, &sprites);
    let lines = screen::lines(&free::rows(1, true, "A"), &prefs);
    let mut settings = Browser::on(browse::SETTINGS, lines.len());
    settings.only(&browse::FREE);
    settings.enter();
    grid::step(&mut settings, Way::Down, &of_free);
    let sprites = settle(&of_free, &covers, || screen.panel(&settings, &of_free, &open, &pad, &lines, Look::of(&prefs)));
    save(out, "b3-free-settings", &under, &screen.layers, &sprites);
    phone = Phone::default();
    settle(&of_free, &covers, || glass.app_page(&phone, &of_free, &view, &open, Look::of(&prefs), true, ""));
    keep("b4-phone-free", &glass);
    free::choose(false);

    // YouTube.
    ytmusic::CHOSEN.store(true, Ordering::Relaxed);
    prefs.source = spotify_radio::prefs::WINDOW;
    let found = tube.search("tame impala currents").expect("an answer");
    let songs: Vec<_> = found.kinds[0].iter().map(|hit| hit.entry.clone()).collect();
    let playing = Now { uri: songs[0].uri.clone(), title: songs[0].title.clone(), by: songs[0].by.clone(), cover: songs[0].image.clone(), seconds: 72.0, length: songs[0].seconds.max(200.0), ready: true, ..Now::default() };
    let view = Arc::new(View { version: 7, queue: songs[1..].to_vec(), queue_known: true, modes: Some(Modes { shuffle: true, repeat: Repeat::Off, can_shuffle: true, can_repeat: true }), ..View::default() });
    screen.player = view.clone();
    browser = Browser::on(browse::HOME, 8);
    browser.enter();
    let mut shot = |name: &str, browser: &Browser, now: &Now, hints: &Hints, lines: &[screen::Line], foot: Foot| {
        screen.stay = foot;
        let sprites = settle(&of_tube, &covers, || screen.panel(browser, &of_tube, now, hints, lines, Look::of(&prefs)));
        save(out, name, &under, &screen.layers, &sprites);
    };
    shot("c1-home", &browser, &playing, &pad, &[], inside);
    let walk = |browser: &mut Browser, ways: &[Way]| {
        ways.iter().for_each(|way| _ = grid::step(browser, *way, &of_tube));
        println!("on {:?}", grid::stop(browser, &of_tube));
    };
    walk(&mut browser, &[Way::Right, Way::Right, Way::Down]);
    shot("c2-home-on-a-cover", &browser, &playing, &keyboard, &[], Foot::Inside { pad: false, lasts: Some(10) });
    grid::press(&mut browser, Key::Take, &of_tube);
    shot("c3-opened", &browser, &playing, &pad, &[], inside);
    walk(&mut browser, &[Way::Right, Way::Right, Way::Down]);
    shot("c4-opened-on-a-song", &browser, &playing, &pad, &[], inside);
    browser = Browser::on(browse::PLAYLISTS, 8);
    browser.enter();
    walk(&mut browser, &[Way::Right, Way::Down]);
    shot("c5-playlists", &browser, &playing, &pad, &[], inside);
    walk(&mut browser, &[Way::Down; 12]);
    shot("c6-what-plays", &browser, &playing, &pad, &[], inside);
    browser = Browser::on(browse::SEARCH, 8);
    browser.enter();
    browser.search.text = "daft punk".into();
    shot("c7-search", &browser, &playing, &pad, &[], inside);
    let since = Instant::now();
    while browser.search.found(&of_tube).0.is_empty() && since.elapsed() < Duration::from_secs(15) {
        std::thread::sleep(Duration::from_millis(50));
    }
    walk(&mut browser, &[Way::Right, Way::Down, Way::Down, Way::Down, Way::Down]);
    shot("c8-search-found", &browser, &playing, &pad, &[], inside);
    let lines = screen::lines(&ytmusic::rows(false, "A"), &prefs);
    browser = Browser::on(browse::SETTINGS, lines.len());
    browser.enter();
    walk(&mut browser, &[Way::Right]);
    shot("c9-settings", &browser, &nothing, &pad, &lines, inside);

    phone = Phone::default();
    let mut app = |name: &str, phone: &Phone| {
        settle(&of_tube, &covers, || glass.app_page(phone, &of_tube, &view, &playing, Look::of(&prefs), true, ""));
        keep(name, &glass);
    };
    app("d1-phone-home", &phone);
    let around = Around { library: &of_tube, player: &view, playing: true };
    phone.press(Press::Take, &around);
    app("d2-phone-opened", &phone);
    phone.press(Press::Back, &around);
    phone.player = Some(spotify_radio::app::Player { row: 1, control: 2, sub: None });
    app("d3-phone-what-plays", &phone);

    // Playlists added by their link: the card, what it says, the playlist it made, on the panel and the phone.
    let mut news = String::new();
    for link in ["https://www.youtube.com/playlist?list=PLMC9KNkIncKtPzgY-5rmhvj7fax8fdxoj", "https://youtu.be/dQw4w9WgXcQ?si=x&list=RDCLAK5uy_kmPRjHDECIcuVwnKsx2Ng7fyNgFKWNJFs"] {
        println!("{}", tube.add_link(Some(link)));
        let since = Instant::now();
        news = loop {
            if let Some(news) = tube.take_news() {
                break news;
            }
            assert!(since.elapsed() < Duration::from_secs(20), "no news");
            std::thread::sleep(Duration::from_millis(50));
        };
        println!("{news} after {:.1} s", since.elapsed().as_secs_f64());
    }
    // The settings with a newer AuxVI in place.
    let mut lines = screen::lines(&ytmusic::rows(false, "A"), &prefs);
    lines.last_mut().expect("rows").about = "AuxVI 0.9.1 is ready: it starts with the next launch.".into();
    for (name, chosen, library, kinds) in [("f1-youtube-settings-update", true, &of_tube, &browse::ORDER[..]), ("f2-spotify-settings-update", false, &of_free, &browse::FREE[..])] {
        ytmusic::CHOSEN.store(chosen, Ordering::Relaxed);
        free::choose(!chosen);
        if !chosen {
            prefs.source = spotify_radio::prefs::FREE;
            lines = screen::lines(&free::rows(1, true, "A"), &prefs);
        }
        let mut settings = Browser::on(browse::SETTINGS, lines.len());
        settings.only(kinds);
        settings.enter();
        settings.tabs = false;
        settings.setting = lines.len() - 1;
        screen.stay = inside;
        let sprites = settle(library, &covers, || screen.panel(&settings, library, &nothing, &pad, &lines, Look::of(&prefs)));
        save(out, name, &under, &screen.layers, &sprites);
    }
    ytmusic::CHOSEN.store(true, Ordering::Relaxed);
    free::choose(false);
    prefs.source = spotify_radio::prefs::WINDOW;
    let mut shot = |name: &str, browser: &Browser, now: &Now, hints: &Hints| {
        screen.stay = inside;
        let sprites = settle(&of_tube, &covers, || screen.panel(browser, &of_tube, now, hints, &[], Look::of(&prefs)));
        save(out, name, &under, &screen.layers, &sprites);
    };
    browser = Browser::on(browse::PLAYLISTS, 8);
    browser.enter();
    walk(&mut browser, &[Way::Right]);
    println!("take on it: {:?}", grid::press(&mut browser, Key::Take, &of_tube));
    shot("e1-youtube-card", &browser, &playing, &Hints { said: spotify_radio::tube::COPY_FIRST.into(), ..Hints::pad() });
    walk(&mut browser, &[Way::Right]);
    shot("e2-youtube-added", &browser, &playing, &Hints { said: news, ..Hints::pad() });
    grid::press(&mut browser, Key::Take, &of_tube);
    shot("e3-youtube-added-opened", &browser, &playing, &pad);
    phone = Phone::default();
    let mut app = |name: &str, phone: &Phone| {
        settle(&of_tube, &covers, || glass.app_page(phone, &of_tube, &view, &playing, Look::of(&prefs), true, ""));
        keep(name, &glass);
    };
    let around = Around { library: &of_tube, player: &view, playing: true };
    phone.section = spotify_radio::app::LIBRARY;
    app("e4-phone-library", &phone);
    println!("take on the phone's card: {:?}", phone.press(Press::Take, &around));
    phone.press(Press::Down, &around);
    phone.press(Press::Take, &around);
    app("e5-phone-added-opened", &phone);
    of_tube.get(&Source::Playlists);
    STOP.store(true, Ordering::SeqCst);
}
