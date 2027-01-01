//! The car that dances: on each beat it is pushed up a little, one side after the other, and its own springs do the rest.
//! Nothing of the car is changed, so nothing has to be put back.

use crate::vicehook::native;

const PLAYER: u64 = 0x6471_F11F_F69D_8A77;
const VEHICLE_OF: u64 = 0xE5D1_5782_9F6B_52FE;
const SPEED: u64 = 0x5ACC_207E_0494_5AEF;
const ON_ALL_WHEELS: u64 = 0xD69A_B11F_F2A2_EE6A;
/// ENTITY::GET_ENTITY_ROTATION(entity, order, true): how it leans to the front and to the side come first, in radians.
const LEANS: u64 = 0x3CD3_4B70_1F63_5079;
/// ENTITY::APPLY_FORCE_TO_ENTITY, read in its handler at 0x03C05850. Cells: the entity (2), the kind of push, the push
/// (2), where on the entity (2), its bone, and five yes or no.
const PUSH: u64 = 0xCCC0_F63B_0EA1_70A2;
/// A push at once, as a hit is.
const AT_ONCE: u64 = 1;
/// Faster than this, in metres a second, the car is let alone: it is to be steered.
const FASTEST: f32 = 9.0;
/// How far from its middle it is pushed, in metres: to the side, and to the front or back.
const ASIDE: f32 = 0.4;
const ALONG: f32 = 0.8;
/// Leaning further than this (7 degrees) it is not pushed: pushed on, it ends on its roof.
const MOST_LEAN: f32 = 0.12;

/// Which corner is pushed at the beat of this number: right, left, then the front and the back.
fn corner(beat: u32) -> [f32; 2] {
    match beat % 4 {
        0 => [ASIDE, 0.0],
        1 => [-ASIDE, 0.0],
        2 => [0.0, ALONG],
        _ => [0.0, -ALONG],
    }
}

/// Three numbers as a script call takes them: 16 bytes, the last four empty.
fn cells([x, y, z]: [f32; 3]) -> [u64; 2] {
    [u64::from(x.to_bits()) | u64::from(y.to_bits()) << 32, u64::from(z.to_bits())]
}

/// What became of a beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hop {
    Pushed,
    /// On foot.
    NoCar,
    TooFast,
    InTheAir,
    /// On a slope, or still swinging from the last push.
    Leans,
}

/// Pushes the player's car, `up` metres a second at most. Script thread only.
pub fn hop(beat: u32, strength: f32, up: f32) -> Hop {
    let ped = native(PLAYER, &[]);
    let car = if ped == [0; 2] { ped } else { native(VEHICLE_OF, &[ped[0], ped[1], 0]) };
    if car == [0; 2] {
        return Hop::NoCar;
    }
    let speed = f32::from_bits(native(SPEED, &car)[0] as u32);
    if !(0.0..=FASTEST).contains(&speed) {
        return Hop::TooFast;
    }
    if native(ON_ALL_WHEELS, &car)[0] & 0xFF == 0 {
        return Hop::InTheAir;
    }
    let leans = native(LEANS, &[car[0], car[1], 2, 1])[0];
    if [leans as u32, (leans >> 32) as u32].into_iter().any(|lean| !(f32::from_bits(lean).abs() <= MOST_LEAN)) {
        return Hop::Leans;
    }
    let [x, y] = corner(beat);
    let (push, at) = (cells([0.0, 0.0, up.clamp(0.0, 2.0) * strength]), cells([x, y, 0.0]));
    // Bone 0; the push goes up whichever way the car stands; the place turns with the car; by its weight.
    native(PUSH, &[car[0], car[1], AT_ONCE, push[0], push[1], at[0], at[1], 0, 0, 1, 1, 0, 1]);
    Hop::Pushed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pushes_go_round_the_car_and_even_out() {
        let sum = (0..4).map(corner).fold([0.0, 0.0], |sum, at| [sum[0] + at[0], sum[1] + at[1]]);
        assert_eq!(sum, [0.0, 0.0]);
        let [first, second] = cells([1.0, -2.0, 3.0]);
        assert_eq!([first as u32, (first >> 32) as u32, second as u32, (second >> 32) as u32], [1.0f32.to_bits(), (-2.0f32).to_bits(), 3.0f32.to_bits(), 0]);
    }
}
