//! The car the player got out of, as the game has it with its own stations.
//!
//! The game decides whether the radio of a car that was left plays: it switches it off together with the engine, and
//! leaves it on where the engine runs on. Nothing is switched here. A radio that a script switched on was seen to stay
//! on with the engine off: ours is silent then, for a car that is off plays no music. Ours only keeps its place among the stations the
//! game plays while the driver climbs out, so that no other one takes it. Script thread only, all but `Left::next`.

use std::time::{Duration, Instant};

use std::sync::atomic::{AtomicU32, Ordering};

use super::memory::{read, write};
use super::radio;
use crate::vicehook::{self, native};

const PLAYER: u64 = 0x6471_F11F_F69D_8A77;
const VEHICLE_OF: u64 = 0xE5D1_5782_9F6B_52FE;
const RADIO_OF: u64 = 0x3834_62BD_52AD_0E50;
/// AUDIO::_GET_ENTITY_RADIO_IS_ON(entity, whether it has one at all): with yes it says yes for one that is off.
const IS_ON: u64 = 0x2D6C_7D8A_7350_6B74;
const ENGINE: u64 = 0xD336_13CF_E552_CF8A;
/// Eight stations have a place at a time, that is, are played at all (read in the game at 24270B0 and 50E5900). One that no
/// radio plays loses its place at once, and a radio that is off for the moment its driver climbs out counts as none; the
/// place is then another station's and not given back. A station with this byte set keeps it: the game's own mark, which
/// it sets on some of its stations as it makes them.
const KEEPS_ITS_PLACE: u64 = 0x658;
/// ENTITY::GET_ENTITY_COORDS(entity, yes): x and y are packed into the first cell.
const WHERE: u64 = 0x6C66_0BB2_5792_A0F9;
/// From this far from the car, in metres, the music waits; and it goes on from this near.
const EARSHOT: f32 = 60.0;
const BACK_IN: f32 = 50.0;
/// Climbing out takes no longer than this: a radio off for longer is off.
const CLIMBS_OUT: Duration = Duration::from_secs(3);

type Car = [u64; 2];

/// What a look at the game found.
#[derive(Debug, Clone, Copy)]
struct Seen {
    /// The car the player sits in.
    sits_in: Option<Car>,
    /// The radio of that car, or on foot of the one they left: whether it is on, and one of ours it is on.
    on: bool,
    station: Option<u32>,
    engine: bool,
    /// The player is near enough to the car to hear it.
    heard: bool,
}

#[derive(Debug, Default)]
pub struct Left {
    car: Option<(Car, u32)>,
    /// When its radio was last seen on.
    on_at: Option<Instant>,
    out: bool,
    far: bool,
}

/// The station that keeps its place (0: none).
static KEPT: AtomicU32 = AtomicU32::new(0);

impl Left {
    /// The station the car plays that the player got out of, while they are near enough to hear it.
    pub fn look(&mut self) -> Option<u32> {
        let plays = self.look_at_it();
        keep(self.car.map_or(0, |(_, station)| station));
        plays
    }

    fn look_at_it(&mut self) -> Option<u32> {
        let ped = native(PLAYER, &[]);
        if ped == [0; 2] {
            return None;
        }
        let sits_in = Some(native(VEHICLE_OF, &[ped[0], ped[1], 0])).filter(|car| *car != [0; 2]);
        let car = sits_in.or(self.car.map(|(car, _)| car))?;
        let station = Some(native(RADIO_OF, &car)[0] as u32).filter(|station| radio::is_ours(*station));
        let seen = Seen {
            sits_in,
            on: native(IS_ON, &[car[0], car[1], 0])[0] & 0xFF != 0,
            station,
            engine: engine_runs(car),
            heard: sits_in.is_some() || !self.is_far(ped, car),
        };
        let was_out = self.out;
        let plays = self.next(seen, Instant::now());
        if !was_out && self.out {
            vicehook::log(&format!("radio: the player got out: the car's radio is {}, the engine {}", if seen.on { "on" } else { "off" }, if engine_runs(car) { "runs" } else { "is off" }));
        }
        plays
    }

    fn is_far(&mut self, ped: Car, car: Car) -> bool {
        let at = |who: Car| {
            let xy = native(WHERE, &[who[0], who[1], 1])[0];
            [xy as u32, (xy >> 32) as u32].map(f32::from_bits)
        };
        let (me, it) = (at(ped), at(car));
        self.far = (me[0] - it[0]).hypot(me[1] - it[1]) > if self.far { BACK_IN } else { EARSHOT };
        self.far
    }

    /// The station to play for the car that was left: none while the player sits in one.
    fn next(&mut self, seen: Seen, now: Instant) -> Option<u32> {
        if let Some(car) = seen.sits_in {
            match seen.station {
                Some(station) if seen.on => *self = Left { car: Some((car, station)), on_at: Some(now), ..Left::default() },
                // Off with the engine running: the player's own doing. With it off they are climbing out.
                _ if seen.engine || self.car.is_none_or(|(known, _)| known != car) || self.is_off(now) => *self = Left::default(),
                _ => {}
            }
            return None;
        }
        let (_, station) = self.car?;
        self.out = true;
        let on = seen.on && seen.engine;
        if on {
            self.on_at = Some(now);
        }
        // Switched off, retuned, wrecked or gone.
        if seen.station != Some(station) || self.is_off(now) {
            *self = Left::default();
            return None;
        }
        (on && seen.heard).then_some(station)
    }

    fn is_off(&self, now: Instant) -> bool {
        self.on_at.is_none_or(|at| now.duration_since(at) > CLIMBS_OUT)
    }
}

/// This station of ours (0: none) keeps its place, and the one before it does not any more.
fn keep(station: u32) {
    let before = KEPT.swap(station, Ordering::Relaxed);
    if before != station {
        mark(before, 0);
    }
    mark(station, 1);
}

fn mark(station: u32, kept: u8) {
    // Only ever one of ours: `station_of` knows no other.
    if let Some(at) = radio::station_of(station).filter(|_| station != 0).map(|station| station + KEEPS_ITS_PLACE)
        && read::<u8>(at).is_some_and(|now| now != kept)
    {
        write(at, kept);
    }
}

/// VEHICLE::GET_IS_VEHICLE_ENGINE_RUNNING(vehicle).
fn engine_runs(car: Car) -> bool {
    native(ENGINE, &car)[0] & 0xFF != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAR: Car = [7, 1];
    const OURS: u32 = 5;

    fn seen(sits: bool, on: bool, engine: bool, heard: bool) -> Seen {
        Seen { sits_in: sits.then_some(CAR), on, station: Some(OURS), engine, heard }
    }

    /// Each look half a second after the one before; with what is told whether the station still keeps its place.
    fn run(looks: &[Seen]) -> Vec<(Option<u32>, bool)> {
        let (mut left, start) = (Left::default(), Instant::now());
        looks.iter().enumerate().map(|(at, look)| (left.next(*look, start + Duration::from_millis(500 * at as u64)), left.car.is_some())).collect()
    }

    #[test]
    fn with_the_engine_off_the_radio_stays_off_and_the_place_is_given_back() {
        let mut looks = vec![seen(true, true, true, true), seen(true, false, false, true)];
        looks.extend([seen(false, false, false, true); 10]);
        let told = run(&looks);
        assert!(told.iter().all(|(plays, _)| plays.is_none()));
        assert!(told[2].1 && !told[11].1);
    }

    #[test]
    fn with_the_engine_running_it_plays_on_while_it_is_heard() {
        // Off for a moment as they climb out, as the game may have it.
        let mut looks = vec![seen(true, true, true, true), seen(false, false, true, true), seen(false, true, true, true)];
        looks.extend([seen(false, true, true, false); 20]);
        looks.push(seen(false, true, true, true));
        let told = run(&looks);
        assert_eq!((told[1], told[2], told[10], told[23]), ((None, true), (Some(OURS), true), (None, true), (Some(OURS), true)));
    }

    #[test]
    fn a_radio_left_on_by_a_script_is_silent_with_the_engine_off() {
        let mut looks = vec![seen(true, true, true, true)];
        looks.extend([seen(false, true, false, true); 10]);
        let told = run(&looks);
        assert!(told.iter().all(|(plays, _)| plays.is_none()) && !told[10].1);
    }

    #[test]
    fn a_radio_the_player_switched_off_and_a_car_on_another_station_are_nothing_to_us() {
        assert_eq!(run(&[seen(true, true, true, true), seen(true, false, true, true), seen(false, false, true, true)])[2], (None, false));
        let other = Seen { station: None, ..seen(false, true, true, true) };
        assert_eq!(run(&[seen(true, true, true, true), other])[1], (None, false));
    }
}
