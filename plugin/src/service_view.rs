//! The panel while SoundCloud or Apple Music is the source, each laid out as its own Windows app is. Apple Music: the
//! kinds down a dark side, the buttons and the field of what plays along the top, and large titles on grey. SoundCloud:
//! black, the cover at the left with the small player under it, a grey card with the name, and a list. Neither shows a
//! library: where the apps have one, here is what the station played lately. A part of `screen`; where each press
//! lands on it is `grid::step_service`'s.

use super::*;
use crate::glass::skip_sign;
use crate::grid::{Stop, stop};
use crate::service::Service;

const QUIET: Color = [170, 170, 170, 255];
const DIM: Color = [112, 112, 112, 255];
const TRACK: Color = [90, 90, 90, 255];

/// Apple Music: the side, the bar along the top with its field, and the page.
mod apple {
    use super::Color;
    pub const PAGE: [u8; 3] = [28, 28, 28];
    pub const SIDE_GROUND: Color = [10, 10, 10, 255];
    pub const CHOSEN: Color = [34, 34, 34, 255];
    pub const BAR_GROUND: Color = [32, 32, 32, 255];
    pub const FIELD_GROUND: Color = [47, 47, 47, 255];
    pub const SIDE: i32 = 232;
    pub const L: i32 = 264;
    pub const R: i32 = 1536;
    pub const BAR: i32 = 88;
    pub const KIND_TOP: i32 = 84;
    pub const KIND_STEP: i32 = 46;
    pub const FIELD: [i32; 4] = [500, 10, 630, 68];
    pub const VOLUME: f32 = 1168.0;
    pub const TITLE: i32 = 142;
    pub const COVER: [i32; 2] = [L, 170];
    pub const COVER_SIDE: u32 = 290;
    pub const LATELY: i32 = 512;
    pub const SMALL: u32 = 100;
    pub const SETTINGS_TOP: i32 = 104;
    pub const SETTING_STEP: i32 = 50;
}

/// SoundCloud: the left with the cover and the small player, the right with the card and the list.
mod cloud {
    use super::Color;
    pub const CARD: Color = [48, 48, 48, 255];
    pub const ROW_GROUND: Color = [34, 34, 34, 255];
    pub const L: i32 = 40;
    pub const SIDE: u32 = 300;
    pub const COVER_TOP: i32 = 84;
    pub const BUTTONS: i32 = 424;
    pub const VOLUME: i32 = 500;
    pub const PLAYER: [i32; 4] = [L, 560, SIDE as i32, 86];
    pub const LIST_L: i32 = super::LEFT;
    pub const R: i32 = super::RIGHT - 8;
    pub const HEAD: [i32; 4] = [LIST_L, 84, R - LIST_L, 132];
    pub const ROWS: i32 = 236;
    pub const ROW_STEP: i32 = 84;
    pub const ROWS_SHOWN: usize = 4;
    pub const SMALL: u32 = 60;
    pub const SETTINGS_TOP: i32 = 84;
    pub const SETTING_STEP: i32 = 52;
}

fn apple_kind(kinds: &[usize], tab: usize) -> [f32; 4] {
    let at = kinds.iter().position(|kind| *kind == tab).unwrap_or(0) as i32;
    [8.0, (apple::KIND_TOP + at * apple::KIND_STEP) as f32, (apple::SIDE - 16) as f32, (apple::KIND_STEP - 4) as f32]
}

fn apple_setting(slot: usize) -> [f32; 4] {
    [apple::L as f32, (apple::SETTINGS_TOP + slot as i32 * apple::SETTING_STEP) as f32, (apple::R - apple::L) as f32, (apple::SETTING_STEP - 2) as f32]
}

fn cloud_setting(slot: usize) -> [f32; 4] {
    [cloud::LIST_L as f32, (cloud::SETTINGS_TOP + slot as i32 * cloud::SETTING_STEP) as f32, (cloud::R - cloud::LIST_L) as f32, (cloud::SETTING_STEP - 2) as f32]
}

/// The kinds along SoundCloud's top; `pad`: LB stands before the first of them.
fn cloud_kind(fonts: &Fonts, kinds: &[usize], tab: usize, pad: bool) -> [f32; 4] {
    let wide = |kind: usize| fonts.width(Face::Bold, 24.0, TABS[kind]).round() + 24.0;
    let shift = if pad { key_width(fonts, "LB") + 10.0 } else { 0.0 };
    let x: f32 = kinds.iter().take_while(|kind| **kind != tab).map(|kind| wide(*kind) + 10.0).sum();
    [cloud::L as f32 + shift + x, 20.0, wide(tab), 44.0]
}

/// Whether Apple's live radio plays: it tells no length.
fn is_live(service: &Service, now: &Now) -> bool {
    service.live && !now.uri.is_empty() && now.length <= 0.0
}

pub(super) fn panel(screen: &mut Screen, service: &'static Service, browser: &Browser, library: &Library, now: &Now, hints: &Hints, lines: &[Line], look: Look) -> Vec<Sprite> {
    let pad = screen.stay.pad();
    let settings = browser.tab == SETTINGS;
    let checks = browser.check.is_open();
    let peeks = matches!(screen.stay, crate::stay::Foot::Peek { .. });
    let lately = service.lately(now);
    let fresh = screen.covers_due();
    let painted_for = format!("{} {settings} {lines:?} {:?} {:?} {:?} {peeks} {:?} {} {} {hints:?} {:?} {:?} {} {lately:?} {}", service.name, screen.checks, screen.uses, browser.check, (&now.uri, &now.by, now.app), now.paused, now.cover, look.accent, screen.stay, now.volume, now.length > 0.0);
    if painted_for != screen.painted_for || fresh {
        screen.painted_for = painted_for;
        screen.begin();
        let canvas = &mut screen.layers[PAGE].canvas;
        let (fonts, covers) = (&screen.fonts, &*screen.covers);
        canvas.clear();
        let keys = controls_view::keys(pad, hints);
        if service.side {
            paint_side(canvas, fonts, service, browser, pad);
        }
        if browser.check == At::Uses {
            check_view::paint_uses(canvas, fonts, &screen.uses);
        } else if checks {
            check_view::paint_page(canvas, fonts, &screen.checks);
        } else {
            if service.side {
                paint_bar(canvas, fonts, covers, service, now, &keys, settings);
            } else {
                paint_kinds(canvas, fonts, service, browser, pad);
                paint_left(canvas, fonts, covers, service, now, &keys);
            }
            if settings {
                paint_settings(canvas, fonts, lines, look.accent, if service.side { apple_setting } else { cloud_setting });
                check_view::paint_chip(canvas, fonts, &screen.checks);
            } else if service.side {
                paint_apple(canvas, fonts, covers, service, now, &lately);
            } else {
                paint_cloud(canvas, fonts, covers, service, now, &lately);
            }
        }
        let take = match browser.check {
            At::Chip => "Open",
            At::Page | At::Uses => "Done",
            At::Elsewhere if browser.on_now => "Pause / play",
            At::Elsewhere => if settings { "Change" } else { "Select" },
        };
        stay_view::paint(canvas, fonts, &screen.stay, hints, take, crate::grid::back_word(browser, pad), now.episode, false);
        screen.finish();
    }

    let [r, g, b] = if service.side { apple::PAGE } else { [0, 0, 0] };
    let mut sprites = nine(ROUND_AT, on_screen([0.0, 0.0, PANEL[0] as f32, PANEL[1] as f32]), [r, g, b, look.ground.max(232)]);
    let mut over = Vec::new();
    if !peeks && !checks {
        match stop(browser, library) {
            Stop::Check => over.extend(nine(RING_AT, on_screen(grown(check_view::chip_rect(&screen.fonts), 5)), WHITE)),
            Stop::Now => over.extend(nine(RING_AT, on_screen(grown(if service.side { apple::FIELD } else { cloud::PLAYER }.map(|side| side as f32), 4)), WHITE)),
            Stop::Setting(row) if !lines.is_empty() => {
                let row = row.min(lines.len() - 1);
                if service.side {
                    sprites.extend(nine(ROUND_AT, on_screen(apple_setting(row)), FOCUS));
                } else {
                    over.extend(nine(RING_AT, on_screen(cloud_setting(row)), WHITE));
                }
            }
            _ => over.extend(nine(RING_AT, on_screen(if service.side { apple_kind(browser.kinds, browser.tab) } else { cloud_kind(&screen.fonts, browser.kinds, browser.tab, pad) }), WHITE)),
        }
    }
    sprites.push(whole(PAGE, on_screen([0.0, 0.0, PANEL[0] as f32, PANEL[1] as f32])));
    sprites.extend(over);
    // How far the song is, where the app tells it: along the foot of the field, or of the small player.
    if !checks && !now.uri.is_empty() && now.length > 0.0 {
        let [x, y, w, h] = if service.side { apple::FIELD } else { cloud::PLAYER };
        let (x, wide) = if service.side { (x + h, w - h) } else { (x + 6, w - 12) };
        let done = (now.seconds / now.length).clamp(0.0, 1.0) as f32;
        let line = [x as f32, (y + h - 4) as f32, wide as f32, 4.0];
        sprites.extend([block(on_screen(line), TRACK), block(on_screen([line[0], line[1], line[2] * done, line[3]]), if service.side { QUIET } else { WHITE })]);
    }
    sprites
}

fn paint_side(canvas: &mut Canvas, fonts: &Fonts, service: &Service, browser: &Browser, pad: bool) {
    canvas.round([0, 0, apple::SIDE, HINTS_TOP], 14.0, apple::SIDE_GROUND);
    service.draw_sign(canvas, 20.0, 24.0, 30.0);
    canvas.text(fonts, Face::Bold, 20.0, 60.0, 46.0, WHITE, service.name);
    for kind in browser.kinds {
        let [x, y, w, h] = rect(apple_kind(browser.kinds, *kind));
        let chosen = *kind == browser.tab;
        if chosen {
            canvas.round([x, y, w, h], 6.0, apple::CHOSEN);
            canvas.round([x, y + 11, 4, h - 22], 2.0, service.accent);
        }
        tube_view::kind_sign(canvas, *kind, (x + 30) as f32, y as f32 + h as f32 / 2.0, chosen);
        canvas.text(fonts, Face::Bold, 18.0, (x + 58) as f32, (y + 27) as f32, WHITE, TABS[*kind]);
    }
    if pad {
        let y = (apple::KIND_TOP + browser.kinds.len() as i32 * apple::KIND_STEP + 14) as f32;
        key(canvas, fonts, "LB", 20.0, y);
        let x = 20.0 + key_width(fonts, "LB") + 6.0;
        key(canvas, fonts, "RB", x, y);
        canvas.text(fonts, Face::Regular, 16.0, x + key_width(fonts, "RB") + 10.0, y + 19.0, QUIET, "Up / down");
    }
}

/// The three buttons with their keys under them, their middles at `at`.
fn paint_buttons(canvas: &mut Canvas, fonts: &Fonts, service: &Service, now: &Now, keys: &controls_view::Keys, at: [f32; 3], y: f32) {
    let idle = now.uri.is_empty();
    // Live radio cannot be skipped: those two stand back, as in the app.
    let skips = if idle || is_live(service, now) { DIM } else { WHITE };
    skip_sign(canvas, at[0], y, 24, false, skips);
    if now.paused || idle {
        canvas.play_sign(at[1] - 9.0, y - 13.0, 26.0, if idle { DIM } else { WHITE });
    } else {
        canvas.pause_sign(at[1] - 12.0, y - 12.0, 24.0, WHITE);
    }
    skip_sign(canvas, at[2], y, 24, true, skips);
    controls_view::before_key(canvas, fonts, &keys.before, at[0], y + 20.0);
    for (name, middle) in [(&keys.pause, at[1]), (&keys.next, at[2])] {
        key(canvas, fonts, name, middle - key_width(fonts, name) / 2.0, y + 20.0);
    }
}

/// Three level bars, as both apps have beside what plays; low while it is paused.
fn bars(canvas: &mut Canvas, x: i32, foot: i32, paused: bool, colour: Color) {
    for (at, tall) in [(0, 14), (9, 28), (18, 20)] {
        let tall = if paused { 5 } else { tall };
        canvas.round([x + at, foot - tall, 5, tall], 2.0, colour);
    }
}

fn paint_bar(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, service: &Service, now: &Now, keys: &controls_view::Keys, settings: bool) {
    canvas.fill([apple::SIDE, 2, PANEL[0] as i32 - apple::SIDE - 2, apple::BAR], apple::BAR_GROUND);
    paint_buttons(canvas, fonts, service, now, keys, [296.0, 366.0, 436.0], 28.0);
    let [x, y, w, h] = apple::FIELD;
    canvas.round(apple::FIELD, 6.0, apple::FIELD_GROUND);
    let middle = (x + h + (w - h) / 2) as f32;
    if now.uri.is_empty() {
        canvas.round([x, y, h, h], 6.0, [58, 58, 58, 255]);
        service.draw_sign(canvas, (x + 17) as f32, (y + 17) as f32, 34.0);
        canvas.text_mid(fonts, Face::Regular, 17.0, middle, (y + 40) as f32, QUIET, "Nothing is playing");
    } else {
        cover(canvas, covers, &Entry { image: now.cover.clone(), ..Entry::default() }, x, y, h as u32, 6.0);
        let live = is_live(service, now);
        let room = (w - h) as f32 - if live { 150.0 } else { 40.0 };
        canvas.text_mid(fonts, Face::Bold, 18.0, middle, (y + 30) as f32, WHITE, &fonts.fit(Face::Bold, 18.0, &cues::clean(&now.title), room));
        canvas.text_mid(fonts, Face::Regular, 16.0, middle, (y + 52) as f32, QUIET, &fonts.fit(Face::Regular, 16.0, &cues::clean(&now.by), room));
        if live {
            canvas.round([x + w - 62, y + 24, 48, 20], 4.0, [84, 84, 84, 255]);
            canvas.text_mid(fonts, Face::Bold, 13.0, (x + w - 38) as f32, (y + 39) as f32, WHITE, "LIVE");
        }
    }
    // The settings have their chip there.
    if !settings {
        controls_view::volume(canvas, fonts, keys, now.volume, apple::VOLUME, 31, 110);
    }
}

/// What to do when nothing plays: two lines.
fn waits(service: &Service, now: &Now) -> [String; 2] {
    if now.app == App::Closed {
        [format!("Open {}", service.name), format!("Open the {} app on this PC and play something in it.", service.name)]
    } else {
        ["Nothing is playing".to_string(), format!("Play something in the {} app on this PC.", service.name)]
    }
}

fn paint_apple(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, service: &Service, now: &Now, lately: &[Entry]) {
    let [x, y] = apple::COVER;
    let side = apple::COVER_SIDE as i32;
    let (left, room) = ((x + side + 40) as f32, (apple::R - x - side - 40) as f32);
    canvas.text(fonts, Face::Bold, 36.0, apple::L as f32, apple::TITLE as f32, [235, 235, 235, 255], "Now Playing");
    let idle = now.uri.is_empty();
    if idle {
        let [what, how] = waits(service, now);
        canvas.round([x, y, side, side], 10.0, [44, 44, 44, 255]);
        service.draw_sign(canvas, (x + side / 2 - 55) as f32, (y + side / 2 - 55) as f32, 110.0);
        canvas.text_in(fonts, Face::Bold, 38.0, left, (y + 110) as f32, room, WHITE, &what);
        canvas.text_in(fonts, Face::Regular, 21.0, left, (y + 150) as f32, room, QUIET, &how);
    } else {
        cover(canvas, covers, &Entry { image: now.cover.clone(), ..Entry::default() }, x, y, apple::COVER_SIDE, 10.0);
        canvas.text(fonts, Face::Bold, 16.0, left, (y + 62) as f32, QUIET, if is_live(service, now) { "LIVE RADIO" } else { "SONG" });
        let title = cues::clean(&now.title);
        let size = if fonts.width(Face::Bold, 42.0, &title) <= room { 42.0 } else { 30.0 };
        canvas.text_in(fonts, Face::Bold, size, left, (y + 112) as f32, room, WHITE, &title);
        canvas.text_in(fonts, Face::Regular, 23.0, left, (y + 152) as f32, room, QUIET, &cues::clean(&now.by));
        bars(canvas, left as i32, y + 216, now.paused, service.accent);
        canvas.text(fonts, Face::Regular, 18.0, left + 38.0, (y + 212) as f32, QUIET, &format!("{} from the {} app", if now.paused { "Paused," } else { "Playing" }, service.name));
    }
    let top = apple::LATELY;
    if lately.is_empty() {
        canvas.text(fonts, Face::Regular, 18.0, apple::L as f32, (top + 40) as f32, QUIET, &picked_in(service));
        return;
    }
    canvas.text(fonts, Face::Bold, 22.0, apple::L as f32, (top - 8) as f32, WHITE, "Recently Played");
    let note = picked_in(service);
    canvas.text(fonts, Face::Regular, 15.0, apple::R as f32 - fonts.width(Face::Regular, 15.0, &note), (top - 8) as f32, QUIET, &note);
    let wide = (apple::R - apple::L) / 3;
    for (slot, song) in lately.iter().take(3).enumerate() {
        let (x, y, small) = (apple::L + slot as i32 * wide, top + 10, apple::SMALL as i32);
        cover(canvas, covers, &Entry { image: song.image.clone(), ..Entry::default() }, x, y, apple::SMALL, 6.0);
        let (left, room) = ((x + small + 16) as f32, (wide - small - 36) as f32);
        canvas.text_in(fonts, Face::Bold, 14.0, left, (y + 38) as f32, room, QUIET, &cues::clean(&song.by).to_uppercase());
        canvas.text_in(fonts, Face::Bold, 19.0, left, (y + 64) as f32, room, WHITE, &cues::clean(&song.title));
        canvas.fill([x + small + 16, y + small, wide - small - 36, 1], [255, 255, 255, 24]);
    }
}

fn picked_in(service: &Service) -> String {
    format!("Songs and playlists are picked in the {} app", service.name)
}

fn paint_kinds(canvas: &mut Canvas, fonts: &Fonts, service: &Service, browser: &Browser, pad: bool) {
    if pad {
        key(canvas, fonts, "LB", cloud::L as f32, 29.0);
    }
    for kind in browser.kinds {
        let area = cloud_kind(fonts, browser.kinds, *kind, pad);
        let chosen = *kind == browser.tab;
        canvas.text(fonts, Face::Bold, 24.0, area[0] + 12.0, area[1] + 31.0, if chosen { WHITE } else { [128, 128, 128, 255] }, TABS[*kind]);
        if pad && Some(kind) == browser.kinds.last() {
            key(canvas, fonts, "RB", area[0] + area[2] + 10.0, 29.0);
        }
    }
    // The app's corner has its own sign; the settings have their chip there.
    if browser.tab != SETTINGS {
        service.draw_sign(canvas, (cloud::R - 44) as f32, 20.0, 44.0);
    }
}

fn paint_left(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, service: &Service, now: &Now, keys: &controls_view::Keys) {
    let (x, y, side) = (cloud::L, cloud::COVER_TOP, cloud::SIDE as i32);
    let idle = now.uri.is_empty();
    if idle {
        canvas.round([x, y, side, side], 2.0, cloud::ROW_GROUND);
        service.draw_sign(canvas, (x + side / 2 - 55) as f32, (y + side / 2 - 55) as f32, 110.0);
    } else {
        cover(canvas, covers, &Entry { image: now.cover.clone(), ..Entry::default() }, x, y, cloud::SIDE, 2.0);
    }
    let middle = (x + side / 2) as f32;
    paint_buttons(canvas, fonts, service, now, keys, [middle - 96.0, middle, middle + 96.0], cloud::BUTTONS as f32);
    controls_view::volume(canvas, fonts, keys, now.volume, middle - controls_view::volume_width(fonts, keys, 110) / 2.0, cloud::VOLUME, 110);
    let [x, y, w, _] = cloud::PLAYER;
    canvas.round(cloud::PLAYER, 6.0, cloud::ROW_GROUND);
    let room = (w - 90) as f32;
    let (title, by) = if idle { ("Nothing is playing".to_string(), service.name.to_string()) } else { (cues::clean(&now.title), cues::clean(&now.by)) };
    canvas.text_in(fonts, Face::Bold, 21.0, (x + 18) as f32, (y + 36) as f32, room, WHITE, &title);
    canvas.text_in(fonts, Face::Regular, 17.0, (x + 18) as f32, (y + 62) as f32, room, QUIET, &by);
    bars(canvas, x + w - 44, y + 58, now.paused || idle, [128, 128, 128, 255]);
}

fn paint_cloud(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, service: &Service, now: &Now, lately: &[Entry]) {
    let [x, y, w, _] = cloud::HEAD;
    canvas.round(cloud::HEAD, 6.0, cloud::CARD);
    let idle = now.uri.is_empty();
    let (left, room) = ((x + 32) as f32, (w - 32 - if idle { 32 } else { 210 }) as f32);
    let [title, by] = if idle { waits(service, now) } else { [cues::clean(&now.title), cues::clean(&now.by)] };
    let size = if fonts.width(Face::Bold, 38.0, &title) <= room { 38.0 } else { 28.0 };
    canvas.text_in(fonts, Face::Bold, size, left, (y + 62) as f32, room, WHITE, &title);
    canvas.text_in(fonts, Face::Regular, 21.0, left, (y + 98) as f32, room, [190, 190, 190, 255], &by);
    if !idle {
        let (at, middle) = ((x + w - 168) as f32, (y + 66) as f32);
        if now.paused {
            canvas.play_sign(at, middle - 11.0, 22.0, WHITE);
        } else {
            canvas.pause_sign(at, middle - 11.0, 22.0, WHITE);
        }
        canvas.text(fonts, Face::Bold, 24.0, at + 38.0, middle + 8.0, WHITE, if now.paused { "Play" } else { "Pause" });
    }
    let playing = Entry { title: now.title.clone(), by: now.by.clone(), image: now.cover.clone(), ..Entry::default() };
    let songs: Vec<&Entry> = std::iter::once(&playing).filter(|_| !idle).chain(lately).take(cloud::ROWS_SHOWN).collect();
    for (slot, song) in songs.iter().enumerate() {
        let (top, tall, small) = (cloud::ROWS + slot as i32 * cloud::ROW_STEP, cloud::ROW_STEP - 4, cloud::SMALL as i32);
        let plays = slot == 0 && !idle;
        if plays {
            canvas.round([x, top, w, tall], 6.0, cloud::ROW_GROUND);
        }
        cover(canvas, covers, &Entry { image: song.image.clone(), ..Entry::default() }, x + 18, top + (tall - small) / 2, cloud::SMALL, 6.0);
        let (left, room) = ((x + 96) as f32, (w - 96 - 180) as f32);
        canvas.text_in(fonts, Face::Bold, 21.0, left, (top + 36) as f32, room, WHITE, &cues::clean(&song.title));
        canvas.text_in(fonts, Face::Regular, 18.0, left, (top + 62) as f32, room, QUIET, &cues::clean(&song.by));
        if plays {
            bars(canvas, x + w - 46, top + 54, now.paused, service.accent);
        } else {
            let words = "Played before";
            canvas.text(fonts, Face::Regular, 17.0, (x + w - 18) as f32 - fonts.width(Face::Regular, 17.0, words), (top + 46) as f32, [128, 128, 128, 255], words);
        }
    }
    let foot = cloud::ROWS + cloud::ROWS_SHOWN as i32 * cloud::ROW_STEP + 36;
    canvas.text_mid(fonts, Face::Regular, 17.0, (x + w / 2) as f32, foot as f32, QUIET, &picked_in(service));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_pages_keep_over_the_foot_and_their_parts_do_not_meet() {
        let rows = 2 + crate::prefs::ROWS;
        for last in [apple_setting(rows - 1), cloud_setting(rows - 1)] {
            assert!(last[1] + last[3] <= HINTS_TOP as f32 && last[0] + last[2] <= RIGHT as f32, "{last:?}");
        }
        assert!(apple::COVER[1] + apple::COVER_SIDE as i32 + 24 <= apple::LATELY && apple::LATELY + 10 + apple::SMALL as i32 <= HINTS_TOP);
        assert!(apple::TITLE - 36 > apple::BAR && apple::TITLE + 12 < apple::COVER[1]);
        assert!(cloud::PLAYER[1] + cloud::PLAYER[3] + 6 <= HINTS_TOP && cloud::COVER_TOP + (cloud::SIDE as i32) < cloud::BUTTONS - 20 && cloud::VOLUME + 30 < cloud::PLAYER[1]);
        assert!(cloud::ROWS + cloud::ROWS_SHOWN as i32 * cloud::ROW_STEP + 40 <= HINTS_TOP && cloud::HEAD[1] + cloud::HEAD[3] < cloud::ROWS);
        let fonts = Fonts::load().expect("a font");
        let keyboard = Hints::keyboard("P".into(), ["PgUp".into(), "PgDn".into()], ["[".into(), "]".into()]);
        for keys in [controls_view::keys(true, &Hints::pad()), controls_view::keys(false, &keyboard)] {
            let wide = controls_view::volume_width(&fonts, &keys, 110);
            assert!(apple::VOLUME + wide <= apple::R as f32 && wide <= cloud::SIDE as f32 && ((apple::FIELD[0] + apple::FIELD[2]) as f32) < apple::VOLUME);
        }
        let chip = check_view::chip_rect(&fonts);
        assert!(((apple::FIELD[0] + apple::FIELD[2]) as f32) + 10.0 < chip[0] && chip[1] + chip[3] < apple::SETTINGS_TOP.min(cloud::SETTINGS_TOP) as f32);
    }
}
