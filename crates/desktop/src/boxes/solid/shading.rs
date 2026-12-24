//! What a surface adds of its own: the colours of a disc, the grain of paper and the room it mirrors.

use super::*;

/// The colours of light in order, from 0 to 1 and on around again, in BGR.
pub(super) fn spectrum(at: f32) -> [f32; 3] {
    let wave = |shift: f32| 0.5 + 0.5 * ((at - shift) * TAU).cos();
    [wave(0.66), wave(0.33), wave(0.)]
}

/// How much of a pixel this wide is on the far side of a line this far away.
pub(super) fn past(distance: f32, pixel: f32) -> f32 {
    (distance / pixel + 0.5).clamp(0., 1.)
}

/// How much of a pixel a line of this width takes, this far from its middle.
pub(super) fn line(away: f32, width: f32, pixel: f32) -> f32 {
    // Thinner than a pixel, it fades and does not break.
    let shown = width.max(pixel);
    past(shown / 2. - away.abs(), pixel) * width / shown
}

/// A film is never quite flat, and what it mirrors wavers.
pub(super) fn ripple(place: Vec3, facing: Vec3, by: f32) -> Vec3 {
    const SIZE: f32 = 0.012;
    let (x, y) = (place.0 + place.2, place.1);
    let across = (x * 9. + y * 14. + 0.7).sin() + 0.5 * (y * 31. - x * 17.).sin();
    let along = (y * 11. - x * 13. + 2.1).sin();
    facing + Vec3(across, along, 0.) * (SIZE * by)
}

/// A smooth noise between 0 and 1 that changes about once a unit, the same every time.
pub(super) fn noise(at: Vec3) -> f32 {
    let hash = |x: i32, y: i32, z: i32| {
        let mut h = (x as u32).wrapping_mul(0x8da6_b343)
            ^ (y as u32).wrapping_mul(0xd816_3841)
            ^ (z as u32).wrapping_mul(0xcb1a_b31f);
        h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
        (h ^ (h >> 12)) as f32 / u32::MAX as f32
    };
    let (fx, fy, fz) = (at.0.floor(), at.1.floor(), at.2.floor());
    let (x, y, z) = (fx as i32, fy as i32, fz as i32);
    let ease = |part: f32| part * part * (3. - 2. * part);
    let (dx, dy, dz) = (ease(at.0 - fx), ease(at.1 - fy), ease(at.2 - fz));
    let mix = |a: f32, b: f32, by: f32| a + (b - a) * by;
    let plane = |z: i32| {
        let top = mix(hash(x, y, z), hash(x + 1, y, z), dx);
        let bottom = mix(hash(x, y + 1, z), hash(x + 1, y + 1, z), dx);
        mix(top, bottom, dy)
    };
    mix(plane(z), plane(z + 1), dz)
}

/// How bright the room is this way: a large window up on the left, a thin lamp on the right, and a
/// ceiling that is lighter than the floor.
pub(super) fn room(way: Vec3) -> f32 {
    let within = |at: f32, middle: f32, half: f32, soft: f32| {
        let part = ((half - (at - middle).abs()) / soft + 0.5).clamp(0., 1.);
        part * part * (3. - 2. * part)
    };
    // What is behind the case lights nothing that the eye sees.
    let ahead = (way.2 * 2. + 1.).clamp(0., 1.);
    let window = within(way.0, -0.52, 0.26, 0.16) * within(way.1, 0.36, 0.34, 0.2);
    // Leaning, so that its light crosses a side at an angle.
    let lamp = within(way.0 + way.1 * 0.45, 0.74, 0.06, 0.1);
    let ceiling = (way.1 * 0.5 + 0.5).clamp(0., 1.);
    (window * 3.4 + lamp * 3.2) * ahead + ceiling * 0.5
}
