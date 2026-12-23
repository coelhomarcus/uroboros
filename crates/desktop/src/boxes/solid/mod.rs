//! A case seen in perspective, under the light of a room. Each articulated piece
//! is solid and round outside, so that no part of a piece
//! hides another, and the edge of its whole is the only one to soften. Where pieces cover each other,
//! each pixel puts them one over the other from the nearest, each as much as it covers the pixel: what
//! a buffer of depth would do, but with edges as soft as those of a single piece.

use std::{
    f32::consts::TAU,
    ops::{Add, Mul, Sub},
    thread,
};

use super::{
    case::{Case, Inside, JEWEL_SPINE, Kind, Spine},
    parts::{self, Look, Part, Placed},
    texture::Reading,
};

mod compose;
mod geometry;
mod shading;

pub use compose::{Hits, frame};
// What the parts of the renderer share.
use geometry::*;
use shading::*;

/// How far the eye is from the middle of the case, in heights of it. Closer, the sides would lean too
/// much to be read.
const DISTANCE: f32 = 3.4;
/// Seen from higher or lower than this, a case shows little but its top or its bottom.
pub const MAX_PITCH: f32 = 1.2;
/// Of the picture, what the case takes at most however it goes around.
const FILL: f32 = 0.96;
/// Where the light comes from: over the left shoulder of whoever looks.
const LIGHT: Vec3 = Vec3(-0.34, 0.44, 0.83);
/// What every point has of light, and what the light adds to one that faces it.
const AMBIENT: f32 = 0.58;
const DIRECT: f32 = 0.46;
/// What a box of cardboard shows where its print wore off: the grey of the board under it.
const PULP: [f32; 3] = [188., 199., 208.];
/// Pixels out of its triangle where a point of the edge is still looked for.
const REACH: f32 = 0.8;
const MAX_THREADS: usize = 8;
/// What lets light through, seen through it: the clear plastic of a lid and of the middle of a disc.
const CLEAR: [f32; 3] = [214., 218., 222.];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec3(pub f32, pub f32, pub f32);

impl Vec3 {
    pub fn dot(self, other: Self) -> f32 {
        self.0 * other.0 + self.1 * other.1 + self.2 * other.2
    }

    fn unit(self) -> Self {
        self * (1. / self.dot(self).sqrt().max(f32::EPSILON))
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0, self.1 + other.1, self.2 + other.2)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        self + other * -1.
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;

    fn mul(self, by: f32) -> Self {
        Self(self.0 * by, self.1 * by, self.2 * by)
    }
}

/// How the case is turned, in radians. At zero, its front faces the eye.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pose {
    /// Positive shows the spine.
    pub yaw: f32,
    /// Positive shows the top.
    pub pitch: f32,
}

pub type Rotation = euclid::default::Rotation3D<f32>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inspection {
    /// Zero on the seat, one in the hand. Reversing follows the same path.
    pub out: f32,
    pub rotation: Rotation,
}

impl Default for Inspection {
    fn default() -> Self {
        Self {
            out: 0.,
            rotation: Rotation::identity(),
        }
    }
}

impl Pose {
    pub fn rotation(self) -> Rotation {
        Rotation::around_y(euclid::Angle::radians(self.yaw))
            .then(&Rotation::around_x(euclid::Angle::radians(self.pitch)))
    }

    /// `yaw` within half a turn of zero, the same pose.
    pub fn wound(self) -> Self {
        Self {
            yaw: (self.yaw + TAU / 2.).rem_euclid(TAU) - TAU / 2.,
            ..self
        }
    }
}

/// A pose with its angles worked out, since every point goes through them.
#[derive(Clone, Copy)]
struct Turn {
    yaw: (f32, f32),
    pitch: (f32, f32),
}

impl Turn {
    fn new(pose: Pose) -> Self {
        Self {
            yaw: pose.yaw.sin_cos(),
            pitch: pose.pitch.sin_cos(),
        }
    }

    fn apply(&self, point: Vec3) -> Vec3 {
        let (sin, cos) = self.yaw;
        let point = Vec3(
            point.0 * cos + point.2 * sin,
            point.1,
            point.2 * cos - point.0 * sin,
        );
        let (sin, cos) = self.pitch;
        Vec3(
            point.0,
            point.1 * cos - point.2 * sin,
            point.1 * sin + point.2 * cos,
        )
    }
}

/// The picture to draw, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    pub width: u32,
    pub height: u32,
}

/// What of the picture is seen: how many times closer, and how far the middle of the case is from that
/// of the picture, in heights of it, to the right and down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lens {
    pub zoom: f32,
    pub across: f32,
    pub down: f32,
}

impl Default for Lens {
    fn default() -> Self {
        Self {
            zoom: 1.,
            across: 0.,
            down: 0.,
        }
    }
}

/// Where the eye looks from, and how much a unit takes on the picture.
#[derive(Clone, Copy)]
struct Eye {
    focal: f32,
    centre: (f32, f32),
}

impl Eye {
    /// For pieces that reach this far from the upright line through the middle, seen from above, and
    /// this far up or down. A corner that goes around comes closer to the eye too, and closer still
    /// the more the case leans.
    fn new(reach: f32, tall: f32, pitch: f32, view: View, lens: Lens) -> Self {
        let (sin, cos) = pitch.abs().sin_cos();
        let near = DISTANCE - tall * sin;
        let across = reach / (near * near - reach * reach).sqrt();
        let up = (tall * cos + reach * sin) / (near - reach * cos);
        let fits = |side: u32, taken: f32| side as f32 / 2. * FILL / taken;
        Self {
            focal: fits(view.width, across).min(fits(view.height, up)) * lens.zoom,
            centre: (
                view.width as f32 / 2. + lens.across * view.height as f32,
                view.height as f32 * (0.5 + lens.down),
            ),
        }
    }

    /// The place on the picture, and how near it is.
    fn project(&self, point: Vec3) -> (f32, f32, f32) {
        let near = 1. / (DISTANCE - point.2);
        let scale = self.focal * near;
        (
            self.centre.0 + point.0 * scale,
            self.centre.1 - point.1 * scale,
            near,
        )
    }
}

/// What a point is made of.
struct Matter {
    colour: [f32; 3],
    /// How smooth it is: 1 for plastic, less for paper that nothing covers.
    gloss: f32,
    facing: Vec3,
    /// How much light it stops: less for clear plastic, nothing in the hole of a disc.
    solid: f32,
    /// The way the tracks of a disc run there, which spread what they mirror into colours, and how
    /// much they show.
    tracks: Option<(Vec3, f32)>,
}

impl Matter {
    fn of(colour: [f32; 3], gloss: f32, facing: Vec3) -> Self {
        Self {
            colour,
            gloss,
            facing,
            solid: 1.,
            tracks: None,
        }
    }
}

/// What every point needs to know to be coloured.
struct Scene<'a> {
    case: &'a Case,
    turn: Turn,
    front: Reading<'a>,
    spine: Reading<'a>,
    back: Reading<'a>,
    /// Of what came in the box, as photographed.
    label: Option<Reading<'a>>,
    label_back: Option<Reading<'a>>,
    /// How open the box is, from 0 to 1.
    open: f32,
    /// Heights of the case that a pixel takes.
    pixel: f32,
    media_pixel: f32,
}

impl<'a> Scene<'a> {
    fn new(
        case: &'a Case,
        pose: Pose,
        open: f32,
        eye: &Eye,
        media_eye: &Eye,
        parts: &[Part],
    ) -> Self {
        let turn = Turn::new(pose);
        let shape = &case.shape;
        let (x, z) = (shape.width / 2., shape.depth / 2.);
        let span = |a: Vec3, b: Vec3| {
            let (a, b) = (eye.project(turn.apply(a)), eye.project(turn.apply(b)));
            (a.0 - b.0).hypot(a.1 - b.1)
        };
        let side = |from: Vec3, to: Vec3| {
            let middle = (from + to) * 0.5;
            let up = Vec3(0., 0.5, 0.);
            (span(from, to), span(middle - up, middle + up))
        };
        let placed = |look, point| {
            parts
                .iter()
                .find(|p| p.look == look)
                .map_or(point, |p| p.placed.point(point))
        };
        let front = side(
            placed(Look::Lid, Vec3(-x, 0., z)),
            placed(Look::Lid, Vec3(x, 0., z)),
        );
        let back = side(
            placed(Look::Base, Vec3(-x, 0., -z)),
            placed(Look::Base, Vec3(x, 0., -z)),
        );
        let spine = match shape.spine {
            Spine::Left if shape.kind == Kind::Keep => side(
                placed(Look::Spine, Vec3(-z, 0., 0.)),
                placed(Look::Spine, Vec3(z, 0., 0.)),
            ),
            Spine::Left => side(
                placed(Look::Base, Vec3(-x, 0., -z)),
                placed(Look::Base, Vec3(-x, 0., z)),
            ),
            // Read across from the front to the back, and along from the left to the right.
            Spine::Top => (
                span(Vec3(0., 0.5, -z), Vec3(0., 0.5, z)),
                span(Vec3(-x, 0.5, 0.), Vec3(x, 0.5, 0.)),
            ),
        };
        // The label can now be edge-on while the cover is facing us, or vice versa.
        let (wide, tall, _) = parts::inside_size(case);
        let media = parts.iter().find(|p| p.look.is_media());
        let size = |axis| {
            media.map_or(1., |p| {
                span(p.placed.point(axis * -0.5), p.placed.point(axis * 0.5)) * media_eye.focal
                    / eye.focal
            })
        };
        let shown = (size(Vec3(wide, 0., 0.)), size(Vec3(0., tall, 0.)));
        let labelled = |label: &'a Option<super::texture::Texture>| {
            label.as_ref().map(|label| label.reading(shown.0, shown.1))
        };
        Self {
            case,
            turn,
            front: case.front.reading(front.0, front.1),
            spine: case.spine.reading(spine.0, spine.1),
            back: case.back.reading(back.0, back.1),
            label: labelled(&case.label),
            label_back: labelled(&case.label_back),
            open,
            pixel: DISTANCE / eye.focal,
            media_pixel: DISTANCE / media_eye.focal,
        }
    }

    /// What a point of a piece is made of, where it is on the piece.
    fn shade(&self, look: Look, place: Vec3, facing: Vec3) -> Matter {
        let shape = &self.case.shape;
        let mm = self.mm();
        let meet = parts::tray(shape);
        let lid = parts::lid_inside(shape);
        match look {
            Look::Sleeve => self.cardboard(place, facing),
            // Its edge too, which is round, and would take the seam of the sides.
            Look::Base if facing.2 > 0.2 && place.2 > meet - mm => self.inner(place, facing, true),
            Look::Lid if facing.2 < -0.2 && place.2 < lid + mm => self.inner(place, facing, false),
            Look::Lid if shape.kind == Kind::Jewel => self.clear_lid(place, facing),
            Look::Spine => self.strip(place, facing),
            Look::Clip | Look::Tooth | Look::Pin | Look::Rib => {
                let glow = match look {
                    Look::Clip | Look::Pin if shape.kind == Kind::Jewel => 0.42,
                    Look::Rib => 0.06,
                    _ => 0.13,
                };
                Matter::of(self.blend(self.case.plastic, CLEAR, glow), 1., facing)
            }
            Look::Base | Look::Lid if shape.kind == Kind::Keep && facing.0 < -0.7 => {
                self.plastic(place, facing, mm)
            }
            Look::Base | Look::Lid => self.matter(place, facing),
            Look::Rim if shape.kind == Kind::Jewel => {
                let spine = facing.0.abs() > 0.7 && place.0.abs() > shape.width / 2. - mm;
                let bridge = facing.2 > 0.7 && place.0 < shape.hinge - shape.width / 2.;
                if spine || bridge || facing.1.abs() > 0.7 {
                    self.jewel(place, facing)
                } else {
                    Matter::of(self.case.plastic, 0.88, facing)
                }
            }
            Look::Rim => self.plastic(place, facing, mm),
            Look::Rail => Matter::of(self.case.inside_plastic, 0.62, facing),
            Look::Board => self.contacts(place, facing),
            Look::Disc => self.disc(place, facing),
            Look::Card => self.card(place, facing),
        }
    }

    /// What is printed on the spine, from its middle, in parts of its place. A scan of another shape is
    /// not stretched: the colours of its edges go on where it ends.
    fn spine_at(&self, across: f32, along: f32) -> [f32; 3] {
        let fit = self.case.spine_fit;
        let (across, along) = match fit > 1. {
            true => (across * fit, along),
            false => (across, along / fit),
        };
        self.spine.at(0.5 + across, 0.5 + along)
    }

    /// The strip is modelled flat, from the back fold to the front fold. Neither
    /// coordinate of the scan depends on the angle between the covers.
    fn strip(&self, place: Vec3, facing: Vec3) -> Matter {
        let shape = &self.case.shape;
        let edge = shape.depth / 2. - place.0.abs();
        let mm = self.mm();
        if facing.2 < 0.4 {
            let shade = 0.8 - 0.3 * self.line(edge - 1.6 * mm, 0.45 * mm);
            return Matter::of(self.case.plastic.map(|c| c * shade), 0.85, facing);
        }
        let tall = 0.5 - shape.margin;
        let paper = self.spine_at(place.0 / shape.depth, -place.1 / (2. * tall));
        let covered = self.past(tall - place.1.abs());
        Matter::of(
            self.blend(self.case.plastic, paper, covered),
            1.,
            ripple(place, facing, covered),
        )
    }

    /// The inside of a half of a case: its plastic with a rim around it, and the hub of the disc or
    /// the holder of the card in the half that stays, or the clips of the booklet in the other.
    fn inner(&self, place: Vec3, facing: Vec3, is_base: bool) -> Matter {
        let shape = &self.case.shape;
        let mm = self.mm();
        let x = shape.width / 2.;
        if shape.kind == Kind::Jewel && !is_base {
            // The back of the booklet, seen through the lid, and the lid around it.
            let from = place.0 + x - shape.hinge;
            let wide = shape.width - shape.hinge - shape.lip;
            let inside = (from.min(wide - from)).min(0.5 - shape.margin - place.1.abs());
            let part = self.past(inside);
            return Matter {
                solid: part + 0.25 * (1. - part),
                ..Matter::of(self.blend(CLEAR, self.case.paper, part), 1., facing)
            };
        }
        let mut shade = 0.88 + 0.16 * place.1 - 0.1 * place.0;
        let from_edge = (x - place.0.abs()).min(0.5 - place.1.abs());
        // The rim stands around it, lit on its top, with a little shade inside of it.
        shade *= 1. + 0.14 * self.past(2.2 * mm - from_edge);
        shade *= 1. - 0.25 * self.line(from_edge - 2.5 * mm, 0.6 * mm);
        shade *= 1. - 0.39 * (1. - from_edge / (9. * mm)).clamp(0., 1.).powi(2);
        let (across, up) = parts::seat(self.case);
        let (dx, dy) = (place.0 - across, place.1 - up);
        if is_base != parts::left_tray(self.case) {
            match self.case.inside {
                Inside::Disc { .. } => {
                    let away = dx.hypot(dy);
                    shade *= 1. - 0.55 * self.past(7.5 * mm - away);
                    shade *= 1. + 0.22 * self.line(away - 19. * mm, 0.8 * mm);
                    // Interrupted guide around the perimeter and two finger wells.
                    let radius = parts::inside_size(self.case).0 / 2.;
                    let edge = away - radius;
                    let gap = if self.case.system == "GC" {
                        (dx.abs() - dy.abs()).abs()
                    } else {
                        dy.abs()
                    };
                    let rim = self.past(gap - 11. * mm);
                    shade *= 1. - 0.28 * self.past(1.3 * mm - edge);
                    shade *= 1.
                        + rim
                            * (0.38 * self.line(edge - 1.6 * mm, 1.4 * mm)
                                - 0.39 * self.line(edge - 2.9 * mm, 1. * mm));
                    let outer = if self.case.system == "GC" { 8. } else { 3.7 };
                    shade *= 1. - rim * 0.38 * self.line(edge - outer * mm, 1.6 * mm);
                    shade *= 1. + rim * 0.45 * self.line(edge - (outer - 1.35) * mm, 1.1 * mm);
                    let well = 1. - self.past(gap - 10. * mm);
                    shade *=
                        1. - well * 0.22 * self.past(4. * mm - edge) * self.past(edge + 11. * mm);
                }
                Inside::Card { .. } | Inside::Umd { .. } => {
                    let (wide, tall, _) = parts::inside_size(self.case);
                    let room = if matches!(self.case.inside, Inside::Umd { .. }) {
                        let arc = if dy > 0. {
                            dx.hypot(dy)
                        } else {
                            dx.hypot(dy - wide * 0.75) - wide * 0.75
                        };
                        wide / 2. + mm - arc.max(dx.abs())
                    } else {
                        (wide / 2. + mm - dx.abs()).min(tall / 2. + mm - dy.abs())
                    };
                    shade *= 1. - 0.29 * self.line(room + 2.6 * mm, 1.7 * mm);
                    shade *= 1. + 0.19 * self.line(room + 1.5 * mm, 1. * mm);
                    shade *= 1. - 0.3 * self.past(room);
                    shade *= 1. + 0.2 * self.line(room, 0.5 * mm);
                }
            }
            if shape.kind == Kind::Jewel {
                // The ribs of the hinge, beside the tray.
                let from = place.0 + x - shape.hinge;
                let is_rib = from < -2.5 * mm && from > -(shape.hinge - 4. * mm);
                let rib = ((from / mm * 2.2).sin() * 0.5 + 0.5) * f32::from(u8::from(is_rib));
                shade *= 1. + 0.2 * rib;
            }
        } else {
            // The little shadow under the free end of each raised clip.
            let dx = (place.0 + x - shape.hinge - 10. * mm).abs();
            let dy = (0.5 - place.1.abs() - 16.7 * mm).abs();
            shade *= 1. - 0.38 * self.past((7. * mm - dx).min(3.2 * mm - dy));
        }
        let glow = (0.53 + 0.44 * place.1 - 0.24 * place.0).max(0.);
        let plastic = self
            .case
            .plastic
            .map(|part| (part + glow * (12. + self.case.clear * 14.)) * shade);
        Matter::of(plastic, 0.84, facing)
    }

    /// The clear lid of a jewel case, when it opens: the booklet in it, and clear plastic elsewhere.
    fn clear_lid(&self, place: Vec3, facing: Vec3) -> Matter {
        let matter = self.jewel(place, facing);
        let shape = &self.case.shape;
        let x = shape.width / 2.;
        let from = place.0 + x - shape.hinge;
        let wide = shape.width - shape.hinge - shape.lip;
        let inside = (from.min(wide - from)).min(0.5 - shape.margin - place.1.abs());
        let part = match facing.2 > 0.7 {
            true => self.past(inside),
            false => 0.,
        };
        Matter {
            colour: self.blend(CLEAR, matter.colour, part),
            solid: part + 0.16 * (1. - part),
            ..matter
        }
    }

    /// A disc, its label up: a hole, clear plastic around it, the label on one side and the tracks of
    /// its data on the other, which spread the light into colours.
    fn disc(&self, place: Vec3, facing: Vec3) -> Matter {
        let mm = self.mm();
        let past = |distance: f32| (distance / self.media_pixel + 0.5).clamp(0., 1.);
        let line = |distance: f32, width: f32| {
            let shown = width.max(self.media_pixel);
            past(shown / 2. - distance.abs()) * width / shown
        };
        let black = matches!(self.case.inside, Inside::Disc { black: true, .. });
        let (wide, ..) = parts::inside_size(self.case);
        let away = place.0.hypot(place.1);
        let metal = if black {
            [34., 34., 38.]
        } else {
            [176., 179., 184.]
        };
        if facing.2.abs() < 0.6 {
            return Matter::of(metal, 1., facing);
        }
        let hole = past(away - 7.5 * mm);
        // The clear plastic in the middle, with the ring it is stacked on.
        let clear = 1. - past(away - 16.5 * mm);
        let ring = line(away - 11.5 * mm, 0.8 * mm);
        let clear_solid = 0.25 + 0.35 * ring;
        let mut matter = match facing.2 > 0. {
            true => {
                let plain = [190., 192., 197.];
                let [b, g, r, a] = match &self.label {
                    Some(label) => {
                        let (u, v) = (0.5 + place.0 / wide, 0.5 - place.1 / wide);
                        label.solid_at(u, v)
                    }
                    None => [0.; 4],
                };
                // A scan may include an opaque background through the hub. Its
                // premultiplied colour and alpha must be masked together.
                let ink = past(away - 12.5 * mm);
                let printed = a / 255. * ink;
                let under = self.blend(plain, CLEAR, clear);
                let colour = [b, g, r].map(|c| c * ink);
                let colour = std::array::from_fn(|i| colour[i] + under[i] * (1. - printed));
                let solid = printed + (1. - printed) * (clear_solid * clear + (1. - clear));
                Matter {
                    solid,
                    ..Matter::of(colour, 0.5 + 0.4 * (1. - printed), facing)
                }
            }
            false => {
                let tangent = Vec3(-place.1, place.0, 0.) * (1. / away.max(f32::EPSILON));
                let dark = if black {
                    [16., 16., 19.]
                } else {
                    [74., 76., 82.]
                };
                let rim = past(away - wide / 2. + 0.9 * mm);
                let strength = if black { 0.055 } else { 1. } * (1. - clear) * (1. - rim);
                let substrate = self.blend(dark, metal, rim);
                Matter {
                    solid: clear_solid * clear + (1. - clear),
                    tracks: Some((tangent, strength)),
                    ..Matter::of(self.blend(substrate, CLEAR, clear), 1., facing)
                }
            }
        };
        let edge = line(away - 7.8 * mm, 0.55 * mm);
        matter.colour = self.blend(matter.colour, CLEAR, edge * 0.7);
        matter.solid = (matter.solid + edge * 0.5).min(1.) * hole;
        matter
    }

    /// Gold fingers share one board. Keep the pad gaps in physical space
    /// instead of stretching them over the protective ribs or the end lips.
    fn contacts(&self, place: Vec3, facing: Vec3) -> Matter {
        let (w, h, _) = parts::inside_size(self.case);
        let (x, y) = (0.5 + place.0 / w, 0.5 - place.1 / h);
        let system = self.case.system.as_str();
        let (margin, count, top, bottom) = match system {
            "PSVITA" => (0.174, 10., 0.802, 0.951),
            "DS" | "3DS" => (0.11, 17., 0.724, 0.92),
            "NS" | "NS2" => (0.08, 16., 0.515, 0.919),
            "NES" => (0.11, 36., 0.904, 0.971),
            "SNES" => (0.124, 31., 0.877, 0.968),
            "N64" => (0.135, 25., 0.866, 0.971),
            "MD" => (0.103, 32., 0.863, 0.971),
            _ => (
                0.058,
                32.,
                if system == "GBA" { 0.835 } else { 0.905 },
                0.973,
            ),
        };
        let handheld = matches!(system, "PSVITA" | "DS" | "3DS" | "NS" | "NS2");
        let mut base = if handheld {
            [30., 33., 32.]
        } else {
            [43., 77., 35.]
        };
        let width = match system {
            "3DS" => 0.76,
            "DS" => 0.83,
            _ => 1. - 2. * margin,
        };
        let mut pitch = width / count;
        let mut u = (x - margin) / pitch;
        let mut top = top;
        let mut bottom = bottom;
        let mut split = false;
        if matches!(system, "NS" | "NS2") {
            // Each window exposes both long and split pads on the PCB.
            let (left, span, n) = if x < 0.295 {
                (0.093, 0.186, 3.)
            } else {
                (0.311 + ((x - 0.295) / 0.154).floor() * 0.154, 0.122, 2.)
            };
            pitch = span / n;
            u = (x - left) / pitch;
            split = u.floor() == 0.;
            if u.floor() == 1. {
                top -= 0.026;
            } else {
                bottom -= 0.035;
            }
        }
        let finger = if system == "SNES" && !(4. ..27.).contains(&u) {
            0.
        } else {
            1.
        };
        let edge = (0.42 - (u.fract() - 0.5).abs()) * pitch * w;
        let mut end = (y - top).min(bottom - y) * h;
        if split {
            end = end.min(((y - 0.69).abs() - 0.028) * h);
        }
        let mut pad = (edge.min(end) / self.media_pixel + 0.5).clamp(0., 1.) * finger;
        if facing.2.abs() < 0.7
            || (handheld && facing.2 > 0.)
            || (matches!(system, "GB" | "GBC" | "GBA") && facing.2 < 0.)
        {
            pad = 0.;
            base = base.map(|c| c * 0.67);
        }
        let shine = (u * 12.).sin() * 6. + (y * 18. + x * 4.).cos() * 17. + 5.;
        Matter::of(
            self.blend(base, [83. + shine, 171. + shine, 206. + shine], pad),
            0.3 + pad,
            facing,
        )
    }

    /// A cartridge or a card: its photographs on its front and its back, as large as they fit
    /// without being stretched, and its plastic around them.
    fn card(&self, place: Vec3, facing: Vec3) -> Matter {
        let (wide, tall, depth) = parts::inside_size(self.case);
        let plastic = self.case.inside_plastic;
        let (x, y) = (0.5 + place.0 / wide, 0.5 - place.1 / tall);
        // The inside of an open socket is unprinted.
        if facing.2.abs() > 0.7 && place.2 * facing.2.signum() < 0.405 * depth {
            return Matter::of(plastic.map(|c| c * 0.43), 0.22, facing);
        }
        if matches!(self.case.inside, Inside::Umd { .. })
            && facing.2 < -0.7
            && self.label_back.is_none()
        {
            let radius = place.0.hypot(place.1);
            let ring = radius / wide;
            let port = x > 0.61 && (y - 0.5).abs() < 0.102;
            let inner = if ring < 0.093 {
                [121., 124., 129.]
            } else {
                [192., 194., 197.]
            };
            let colour = if ring < 0.117 || (port && ring < 0.463) {
                inner
            } else if ring < 0.445 {
                [205., 208., 211.]
            } else {
                plastic
            };
            let rim = self
                .line_media((ring - 0.117) * wide, 0.014 * wide)
                .max(self.line_media((ring - 0.441) * wide, 0.007 * wide));
            return Matter {
                tracks: Some((
                    Vec3(-place.1, place.0, 0.) * (1. / radius.max(f32::EPSILON)),
                    if port { 0.66 } else { 0.14 },
                )),
                ..Matter::of(colour.map(|c| c * (1. - 0.35 * rim)), 0.88, facing)
            };
        }
        let printed =
            |reading: &Option<Reading>, texture: &Option<super::texture::Texture>, u: f32| {
                let (Some(reading), Some(texture)) = (reading, texture) else {
                    return plastic;
                };
                let aspect = texture.width as f32 / texture.height as f32;
                let scale = (wide / aspect).min(tall);
                let (shown_wide, shown_tall) = (aspect * scale, scale);
                let (u, v) = (0.5 + u / shown_wide, 0.5 - place.1 / shown_tall);
                if !(0. ..=1.).contains(&u) || !(0. ..=1.).contains(&v) {
                    return plastic;
                }
                let [b, g, r, a] = reading.solid_at(u, v);
                let left = 1. - a / 255.;
                [
                    b + plastic[0] * left,
                    g + plastic[1] * left,
                    r + plastic[2] * left,
                ]
            };
        let colour = if facing.2 > 0.7 {
            printed(&self.label, &self.case.label, place.0)
        } else if facing.2 < -0.7 {
            // Seen from behind, its left is on the right of the front.
            printed(&self.label_back, &self.case.label_back, -place.0)
        } else {
            plastic.map(|part| part * 0.9)
        };
        let mut colour = colour;
        if facing.2.abs() < 0.7 {
            let seam = self.line_media(place.2, depth * 0.043);
            colour = colour.map(|c| c * (1. - 0.53 * seam));
        } else if matches!(self.case.inside, Inside::Card { .. })
            && (if facing.2 > 0. {
                self.label.is_none()
            } else {
                self.label_back.is_none()
            })
        {
            let shade = self.moulding(x, y, wide, tall, facing.2 > 0.);
            let light = 0.86 + 0.18 * (1. - y) + 0.09 * (1. - x);
            let grain = (noise(place * (310. / wide)) - 0.5) * 7.;
            colour = colour.map(|c| (c * light + 12. * (1. - y) + grain) * shade);
        }
        Matter::of(colour, 0.55, facing)
    }

    fn line_media(&self, delta: f32, width: f32) -> f32 {
        ((width * 0.5 - delta.abs()) / self.media_pixel + 0.5).clamp(0., 1.)
    }

    /// Unlabelled plastic retains the moulded label well, grips and fasteners.
    fn moulding(&self, x: f32, y: f32, w: f32, h: f32, front: bool) -> f32 {
        let system = self.case.system.as_str();
        let mut shade = 1.;
        let rect =
            |l: f32, t: f32, r: f32, b: f32| ((x - l).min(r - x) * w).min((y - t).min(b - y) * h);
        let line = |distance| self.line_media(distance, w * 0.005);
        let inset = |distance| 1. - 0.28 * line(distance) + 0.15 * line(distance + w * 0.006);
        let side = x.min(1. - x);
        if front {
            let well = match system {
                "GB" | "GBC" => rect(0.1, 0.264, 0.90, 0.883),
                "GBA" => rect(0.129, 0.22, 0.871, 0.87),
                "SNES" => rect(0.2, 0., 0.8, 0.45),
                "NES" => rect(0.37, 0., 0.89, 0.68),
                "MD" => rect(0.14, 0., 0.86, 0.88),
                "N64" => rect(0.26, 0.085, 0.74, 0.913),
                _ => rect(0.07, 0.09, 0.93, 0.87),
            };
            shade *= inset(well);
            if well > 0. {
                shade *= 0.87;
            }
            if system == "SNES" && side < 0.16 {
                shade *= inset((y % 0.16 - 0.08) * h);
            }
            if matches!(system, "GB" | "GBC" | "GBA") {
                let r = if system == "GBA" { 0.064 } else { 0.073 };
                let groove = r - ((x - 0.5).abs() - 0.244).max(0.).hypot((y - 0.139) * h / w);
                shade *= inset(groove * w);
                if groove > 0. {
                    shade *= 0.82 + groove;
                }
            }
            if system == "SNES" {
                shade *= inset(rect(0.206, 0.6, 0.794, 1.1));
            }
            if matches!(
                system,
                "NS" | "NS2" | "DS" | "3DS" | "PSVITA" | "GBA" | "GB" | "GBC"
            ) && y > 0.884
                && y < 0.95 - 0.6 * (x - 0.5).abs()
            {
                shade *= 0.58;
            }
        } else {
            let (sx, sy) = match system {
                "N64" => (0.18, 0.19),
                "NES" => (0.055, 0.765),
                "MD" => (0.22, 0.513),
                "GBA" | "GB" | "GBC" => (0.5, 0.617),
                _ => (-1., 0.),
            };
            if sx >= 0. {
                let r = ((side - sx) * w).hypot((y - sy) * h);
                let bolt = if sx == 0.5 { 0.044 * w } else { 0.021 * w };
                shade *= inset(r - bolt);
                if r < bolt {
                    shade *= if r < bolt * 0.57 { 0.67 } else { 0.25 };
                }
            }
            if matches!(system, "N64" | "SNES" | "NES" | "MD") {
                let well = match system {
                    "NES" => rect(0.204, 0.557, 0.796, 0.788),
                    "MD" => rect(0.186, 0.60, 0.814, 0.932),
                    "SNES" => rect(0.212, 0.171, 0.788, 0.495),
                    _ => rect(0.149, 0.315, 0.851, 0.845),
                };
                shade *= inset(well);
                if well > 0. {
                    shade *= 0.93;
                }
            }
            if system == "SNES" && (side < 0.21 || y > 0.5) {
                shade *= inset((y % 0.155 - 0.13) * h);
            }
            if system == "NES" {
                let grip = rect(0.154, -0.03, 0.349, 0.148);
                shade *= inset(grip);
                if grip > 0. {
                    shade *= 0.58 + 0.11 * (y * 291.).sin();
                }
            }
            if matches!(system, "GB" | "GBC" | "GBA") {
                let edge = side * w;
                shade *= inset(edge - w * 0.065);
                shade *= inset((y - 0.17) * h);
                if side < 0.065 {
                    shade *= 0.86;
                }
            }
            if system == "MD" && (0.13..0.87).contains(&x) {
                shade *= 1. - 0.36 * self.line_media((y - 0.27) * h, 0.086 * h);
            }
        }
        shade
    }

    /// Part of the way from one colour to another.
    fn blend(&self, from: [f32; 3], to: [f32; 3], part: f32) -> [f32; 3] {
        std::array::from_fn(|i| from[i] + (to[i] - from[i]) * part)
    }

    /// How much of a pixel is on the far side of a line this far away.
    fn past(&self, distance: f32) -> f32 {
        (distance / self.pixel + 0.5).clamp(0., 1.)
    }

    /// A line of this width, and how much of it is at this distance from its middle.
    fn line(&self, away: f32, width: f32) -> f32 {
        // Thinner than a pixel, it fades and does not break.
        let shown = width.max(self.pixel);
        self.past(shown / 2. - away.abs()) * width / shown
    }

    fn matter(&self, place: Vec3, facing: Vec3) -> Matter {
        match self.case.shape.kind {
            Kind::Keep => self.keep(place, facing),
            Kind::Jewel => self.jewel(place, facing),
            Kind::Cardboard => self.cardboard(place, facing),
        }
    }

    /// The plastic where nothing is printed, with what is cut in its sides.
    fn plastic(&self, place: Vec3, facing: Vec3, mm: f32) -> Matter {
        let shape = &self.case.shape;
        let flat = facing.2.abs();
        // Seen through its edges, plastic that lets light through is brighter.
        let glow = 1. + self.case.clear * (1. - flat) * 0.35;
        let mut shade = glow;
        let side = (1. - flat * 2.).clamp(0., 1.);
        // Where the two halves meet, all around but by the hinge.
        let by_hinge = self.past(-place.0 - shape.width / 2. + 7. * mm);
        let seam = self.line(place.2, 0.5 * mm) * (1. - by_hinge) * side;
        let lip = self.line(place.2 - 0.6 * mm, 0.5 * mm) * (1. - by_hinge) * side;
        shade *= 1. - 0.6 * seam;
        shade += 0.25 * lip;
        // The notch for the thumb, in the middle of the side that opens.
        let opens = (facing.0 * 2. - 1.).clamp(0., 1.);
        let (across, along) = (place.2 / (2.6 * mm), place.1 / (9. * mm));
        let notch = 1. - (across * across + along.powi(4)).sqrt();
        shade *= 1. - 0.4 * opens * self.past(notch * 2.6 * mm);
        Matter::of(self.case.plastic.map(|part| part * shade), 0.75, facing)
    }

    fn keep(&self, place: Vec3, facing: Vec3) -> Matter {
        let shape = &self.case.shape;
        let mm = self.mm();
        let x = shape.width / 2.;
        let (bend, flat) = (shape.half_fold(), shape.fold);
        // Map the paper from the middle of the fold to the free edge.
        let on_fold = place.0 < -x + flat && facing.0 < -1e-3;
        let from_fold = match on_fold {
            // Half of a right angle is the middle.
            true => {
                let turned = facing.2.abs().atan2(-facing.0) / std::f32::consts::FRAC_PI_4 - 1.;
                turned * bend
            }
            false => place.0 + x - flat + bend,
        };
        let length = shape.width - flat - shape.lip + bend;
        let tall = 0.5 - shape.margin;
        // How far inside the paper, from its three free sides.
        let inside = (tall - place.1.abs()).min(length - from_fold);
        let is_side = facing.0 > 0.4 || facing.1.abs() > 0.6;
        let plastic = self.plastic(place, facing, mm);
        if is_side || inside < -1.2 * mm - self.pixel {
            return plastic;
        }
        let v = 0.5 - place.1 / (2. * tall);
        let is_front = place.2 > 0.;
        let u = from_fold.max(0.) / length;
        let paper = if is_front {
            self.front.at(u, v)
        } else {
            self.back.at(1. - u, v)
        };
        let part = self.past(inside);
        // The plastic stands a little over the paper, which is in its shade along the edge.
        let shade = 1. - 0.3 * (1. - (inside / (0.9 * mm)).clamp(0., 1.));
        // The weld of the film, around the paper.
        let weld = self.line(inside + 0.6 * mm, 0.45 * mm);
        let colour = std::array::from_fn(|channel| {
            let around = plastic.colour[channel] * (1. - 0.25 * weld) + 40. * weld;
            paper[channel] * shade * part + around * (1. - part)
        });
        Matter::of(
            colour,
            plastic.gloss + (1. - plastic.gloss) * part,
            ripple(place, facing, part),
        )
    }

    fn jewel(&self, place: Vec3, facing: Vec3) -> Matter {
        let shape = &self.case.shape;
        let mm = self.mm();
        let x = shape.width / 2.;
        let v = |margin: f32| 0.5 - place.1 / (1. - 2. * margin);
        let mut colour = self.case.plastic;
        if facing.2 > 0.7 {
            let from = place.0 + x - shape.hinge;
            let wide = shape.width - shape.hinge - shape.lip;
            let inside = (from.min(wide - from)).min(0.5 - shape.margin - place.1.abs());
            let paper = self.front.at(from / wide, v(shape.margin));
            // The ribs of the hinge, beside the booklet.
            let is_rib = from < -2.5 * mm && from > -(shape.hinge - 4. * mm);
            let rib = ((from / mm * 2.2).sin() * 0.5 + 0.5) * f32::from(u8::from(is_rib));
            let around = colour.map(|part| part + 16. * rib);
            let part = self.past(inside);
            colour = std::array::from_fn(|i| paper[i] * part + around[i] * (1. - part));
        } else if facing.2 < -0.7 {
            let inside = (x - 2. * mm - place.0.abs()).min(0.5 - 2. * mm - place.1.abs());
            let paper = self
                .back
                .at(0.5 - place.0 / (shape.width - 4. * mm), v(2. * mm));
            let part = self.past(inside);
            colour = std::array::from_fn(|i| paper[i] * part + colour[i] * (1. - part));
        } else if facing.0.abs() > 0.7 {
            // The paper of the back folds into a spine on each side, under the lid. In a case of many
            // discs, the one of the front does too, on the other end.
            let is_double = shape.has_two_spines(self.case.spine.aspect());
            let thick = if is_double {
                6.45 * mm
            } else {
                shape.depth * JEWEL_SPINE
            };
            let middle = match is_double {
                true if place.2 > 0. => shape.depth / 2. - 2.2 * mm - thick / 2.,
                true => 0.5 * mm + thick / 2. - shape.depth / 2.,
                false => -shape.depth * 0.14,
            };
            let across = place.2 - middle;
            let inside = (thick / 2. - across.abs()).min(0.5 - 2. * mm - place.1.abs());
            let part = self.past(inside);
            let paper = self.spine_at(-across / thick * facing.0.signum(), v(2. * mm) - 0.5);
            colour = std::array::from_fn(|i| paper[i] * part + (colour[i] + 24.) * (1. - part));
        } else {
            let gap = self.line(place.2 - shape.depth * 0.2, 0.4 * mm);
            colour = colour.map(|part| (part + 26.) * (1. - 0.6 * gap));
        }
        Matter::of(colour, 1., facing)
    }

    fn cardboard(&self, place: Vec3, facing: Vec3) -> Matter {
        let shape = &self.case.shape;
        let mm = self.mm();
        let half = Vec3(shape.width / 2., 0.5, shape.depth / 2.);
        let (u, v) = (place.0 / shape.width, 0.5 - place.1);
        let on_top = shape.spine == Spine::Top;
        let mut colour = if facing.2 > 0.7 {
            self.front.at(0.5 + u, v)
        } else if facing.2 < -0.7 {
            self.back.at(0.5 - u, v)
        } else if facing.0 < -0.7 && !on_top {
            self.spine_at(place.2 / shape.depth, v - 0.5)
        } else if facing.1 > 0.7 && on_top {
            self.spine_at(-place.2 / shape.depth, u)
        } else {
            // A left without its spine has the colour of the left of the front, as `plastic`.
            let [top, bottom, right] = self.case.rims;
            match (facing.0, facing.1) {
                (x, _) if x > 0.7 => right,
                (x, _) if x < -0.7 => self.case.plastic,
                (_, y) if y > 0. => top,
                _ => bottom,
            }
        };
        // Both ends have folded seams. Only the right or top end opens,
        // following the direction of the cartridge in parts::slid.
        let (end, from_end) = match shape.spine {
            Spine::Left => (facing.1, place.0.abs() - half.0),
            Spine::Top => (facing.0, place.1.abs() - half.1),
        };
        if end.abs() > 0.7 {
            let (from_front, from_back) = (half.2 - place.2, half.2 + place.2);
            let tuck = self.line(from_front - 1.1 * mm, 0.35 * mm);
            let crease = self.line(from_back - 0.9 * mm, 0.6 * mm);
            let seams = self.line(from_end + 1.2 * mm, 0.3 * mm) * self.past(from_front - 1.4 * mm);
            let shade = (1. - 0.5 * tuck) * (1. - 0.22 * seams) * (1. + 0.08 * crease);
            colour = colour.map(|part| part * shade);
            if end > 0. && self.open > 0. {
                let (wide, tall, thick) = parts::inside_size(self.case);
                let across = match on_top {
                    false => wide / 2. - place.0.abs(),
                    true => tall / 2. - place.1.abs(),
                };
                let room = (across + 0.8 * mm).min(thick / 2. + 0.8 * mm - place.2.abs());
                let dark = 0.85 * self.past(room) * (self.open * 6.).min(1.);
                colour = colour.map(|part| part * (1. - dark));
            }
        }
        // How close it is to an edge, and closer still to a corner, where hands wore the print off.
        let mut gaps = [
            half.0 - place.0.abs(),
            half.1 - place.1.abs(),
            half.2 - place.2.abs(),
        ];
        gaps.sort_by(f32::total_cmp);
        let [_, edge, corner] = gaps;
        if edge < 2.5 * mm {
            let grain = noise(place * (1. / (0.7 * mm)));
            let reach = (0.15 + 0.7 * grain * grain) * mm + (2.5 * mm - corner).max(0.) * 0.35;
            // Seen almost from its edge, a side has less than a pixel for what is worn: it fades
            // there, or it would break into dots.
            let seen = self.turn.apply(facing).2.abs();
            let shown = (seen * mm / self.pixel).min(1.);
            let worn = 0.6 * shown * self.past(reach - edge);
            colour = std::array::from_fn(|i| colour[i] * (1. - worn) + PULP[i] * worn);
        }
        // Printed paper, with no film over it: a faint sheen.
        Matter::of(colour, 0.2, ripple(place, facing, 0.3))
    }

    /// A millimetre, in heights of the case.
    fn mm(&self) -> f32 {
        // The edges of every plastic case are this many millimetres round.
        match self.case.shape.kind {
            Kind::Jewel => self.case.shape.edge / 0.5,
            Kind::Cardboard => self.case.shape.edge / 0.6,
            Kind::Keep => self.case.shape.edge / 1.1,
        }
    }

    /// The colour of a point of a piece put where `placed` says, as the light of the room falls on it.
    fn lit(&self, matter: &Matter, place: Vec3, placed: &Placed) -> [f32; 3] {
        let facing = self.turn.apply(placed.way(matter.facing));
        let place = self.turn.apply(placed.point(place));
        let to_eye = (Vec3(0., 0., DISTANCE) - place).unit();
        let toward = facing.dot(to_eye).max(0.);
        let bounced = facing * (2. * toward) - to_eye;
        // Any smooth surface is a mirror when seen from its side.
        let mirror = 0.065 + 0.6 * (1. - toward).powi(5);
        let shine = room(bounced) * mirror * matter.gloss * 255.;
        let light = AMBIENT + DIRECT * facing.dot(LIGHT).max(0.);
        let mut colour = matter.colour.map(|part| part * light + shine);
        if let Some((tracks, strength)) = matter.tracks {
            // Along the tracks, the light is spread by its colours, at an angle that turns with the
            // way from the light to the eye: the rainbow that runs around a disc as it turns.
            let along = self.turn.apply(placed.way(tracks));
            let between = (to_eye + LIGHT).unit().dot(along);
            // The strongest diffracted light lies in two narrow sectors. Away
            // from them the reflective metal and the room are still visible.
            let bright = (1. - between.abs()).powi(4) * strength * 155.;
            let rainbow = spectrum(between * 4.2 + 0.15);
            for (part, tint) in colour.iter_mut().zip(rainbow) {
                *part += tint * bright;
            }
        }
        colour
    }
}

#[cfg(test)]
mod tests;
