//! What a game was sold in: the plastic case of its system, the jewel case of a CD or a box of
//! cardboard, and the scans of what is printed on it.

use std::{f32::consts::FRAC_PI_2, sync::Arc};

use gpui_kit::RenderImage;

use super::{solid::Vec3, texture::Texture};

/// The scans of a box, and the photographs of what came in it.
#[derive(Clone)]
pub struct Recipe {
    pub front: Arc<RenderImage>,
    pub spine: Option<Arc<RenderImage>>,
    pub back: Option<Arc<RenderImage>>,
    pub disc: Option<Arc<RenderImage>>,
    pub cart_front: Option<Arc<RenderImage>>,
    pub cart_back: Option<Arc<RenderImage>>,
    /// What it was sold for. A code of `systems::SYSTEMS`.
    pub system: Option<String>,
}

impl PartialEq for Recipe {
    fn eq(&self, other: &Self) -> bool {
        let images = |recipe: &Self| {
            let others = [
                &recipe.spine,
                &recipe.back,
                &recipe.disc,
                &recipe.cart_front,
                &recipe.cart_back,
            ];
            let others = others.map(|side| side.as_ref().map(|image| image.id));
            (recipe.front.id, others)
        };
        images(self) == images(other) && self.system == other.system
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Two shells of plastic with a hinge, and one sheet of paper around them under a film.
    Keep,
    /// The clear case of a CD: the booklet shows beside the hinge, and the back folds into two spines.
    Jewel,
    /// Printed on the box itself, up to its edges.
    Cardboard,
}

/// Where the spine is printed: on the left of the front, as on a shelf of books, or on its top, as
/// on the boxes of the Super Nintendo, which lie down and are read from above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spine {
    Left,
    Top,
}

/// The size and the make of a case, in millimetres until [`build`] turns them into heights of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub kind: Kind,
    pub width: f32,
    pub height: f32,
    pub depth: f32,
    /// Plastic around the paper: over and under it, and on the side that opens.
    pub margin: f32,
    pub lip: f32,
    /// Of the corners as seen from the front: those that open, and those by the spine.
    pub corner: f32,
    pub heel: f32,
    /// Of the edges all around, and of the two where the paper folds into the spine.
    pub edge: f32,
    pub fold: f32,
    /// Between the spine and the booklet of a jewel case.
    pub hinge: f32,
    pub spine: Spine,
}

/// What came in a box, in millimetres until [`build`] turns them into heights of the case.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Inside {
    /// A disc this wide, and whether the side of its data is black, as that of the PlayStation.
    Disc { diameter: f32, black: bool },
    /// A PSP disc stays in its curved plastic shell.
    Umd { mm: f32 },
    /// A cartridge or a card, lying as the box does, and the colour of its plastic.
    Card {
        width: f32,
        height: f32,
        depth: f32,
        plastic: u32,
    },
}

impl Inside {
    /// As wide, tall and thick as it is, lying in the box.
    pub fn size(&self) -> (f32, f32, f32) {
        match *self {
            Self::Umd { mm } => (64. * mm, 65. * mm, 4.2 * mm),
            Self::Disc { diameter, .. } => (diameter, diameter, diameter / 100.),
            Self::Card {
                width,
                height,
                depth,
                ..
            } => (width, height, depth),
        }
    }

    fn scaled(self, by: f32) -> Self {
        match self {
            Self::Umd { mm } => Self::Umd { mm: mm * by },
            Self::Disc { diameter, black } => Self::Disc {
                diameter: diameter * by,
                black,
            },
            Self::Card {
                width,
                height,
                depth,
                plastic,
            } => Self::Card {
                width: width * by,
                height: height * by,
                depth: depth * by,
                plastic,
            },
        }
    }
}

/// What the games of a system came on. The sizes are those of the real ones; the colour of a cartridge
/// is that of most of them, for one nobody photographed.
fn inside_of(system: Option<&str>) -> Inside {
    let card = |width, height, depth, plastic| Inside::Card {
        width,
        height,
        depth,
        plastic,
    };
    let system = system.map(|system| system.trim().to_uppercase());
    match system.as_deref() {
        Some("PS1") => Inside::Disc {
            diameter: 120.,
            black: true,
        },
        // The small disc of the GameCube.
        Some("GC") => Inside::Disc {
            diameter: 80.,
            black: false,
        },
        Some("NES") => card(120., 133., 19., 0x8d9094),
        // Lying down, as their boxes.
        Some("SNES") => card(120., 86., 20., 0xb9bbbd),
        Some("N64") => card(116., 75., 19., 0x95969b),
        Some("GB") => card(57., 65., 8., 0x9ea1a4),
        Some("GBC") => card(57., 65., 8., 0x626567),
        Some("GBA") => card(57., 35., 8., 0x55595f),
        Some("MD") => card(108., 70., 21., 0x16171a),
        Some("NS") => card(21., 31., 3.3, 0x2c2e31),
        Some("NS2") => card(21., 31., 3.3, 0xc6372d),
        Some("DS") => card(33., 35., 3.8, 0x535157),
        Some("3DS") => card(35., 35., 3.8, 0xd3d6d9),
        Some("PSVITA") => card(22., 30., 2.3, 0x1e1f22),
        // The shell of a UMD, with its disc inside.
        Some("PSP") => Inside::Umd { mm: 1. },
        _ => Inside::Disc {
            diameter: 120.,
            black: false,
        },
    }
}

/// A colour of `0xRRGGBB` in the BGR of the textures.
fn bgr(colour: u32) -> [f32; 3] {
    let [_, r, g, b] = colour.to_be_bytes();
    [b, g, r].map(f32::from)
}

/// A case with what is printed on it, one unit tall.
pub struct Case {
    pub(super) model: std::sync::OnceLock<super::parts::Model>,
    /// The mould and tray layout are independent of the format of the cover scan.
    pub system: String,
    pub shape: Shape,
    pub plastic: [f32; 3],
    /// How much light goes through the plastic: 0 for one that is black.
    pub clear: f32,
    pub front: Texture,
    /// On the left of the front.
    pub spine: Texture,
    /// How much wider its place is than the spine as scanned, 1 when it fills it: what is left takes the
    /// colours of its edges, for what is written on it is not to be stretched.
    pub spine_fit: f32,
    pub back: Texture,
    /// What covers the top, the bottom and the right of a box of cardboard: the colours of those
    /// edges of its front.
    pub rims: [[f32; 3]; 3],
    /// The colour of the front, for paper that has nothing printed on it, as the back of a booklet.
    pub paper: [f32; 3],
    pub inside: Inside,
    /// The photographs of what came in it, cut out of what was around them: the label of a disc, or
    /// the front and the back of a cartridge. None for one nobody photographed, which is left plain.
    pub label: Option<Texture>,
    pub label_back: Option<Texture>,
    /// Of a cartridge: that of its photograph, else that of most.
    pub inside_plastic: [f32; 3],
}

const KEEP: Shape = Shape {
    kind: Kind::Keep,
    width: 135.,
    height: 190.,
    depth: 14.5,
    margin: 3.2,
    lip: 2.6,
    corner: 3.,
    // As round as the fold, or the flat of the front would be set in past it there.
    heel: 2.2,
    edge: 1.1,
    fold: 2.2,
    hinge: 0.,
    spine: Spine::Left,
};
const BLU_RAY: Shape = Shape {
    height: 171.5,
    depth: 13.8,
    margin: 5.2,
    lip: 3.4,
    corner: 5.,
    ..KEEP
};
const SWITCH: Shape = Shape {
    width: 105.,
    height: 170.,
    depth: 11.,
    margin: 4.2,
    lip: 2.6,
    corner: 4.,
    ..KEEP
};
const PSP: Shape = Shape {
    width: 104.5,
    height: 177.5,
    ..BLU_RAY
};
const VITA: Shape = Shape {
    width: 105.,
    height: 135.5,
    margin: 4.,
    ..BLU_RAY
};
/// Of the DS and of the 3DS, wider than tall, with room for the booklet beside the card.
const DS: Shape = Shape {
    width: 136.,
    height: 124.,
    depth: 14.,
    margin: 3.,
    ..BLU_RAY
};
/// The case of the Mega Drive and the Genesis: black plastic with the paper under a clear sleeve, as
/// tall as a box of the NES and twice as deep as a DVD.
const MEGA_DRIVE: Shape = Shape {
    width: 133.,
    height: 188.,
    depth: 27.,
    margin: 3.,
    corner: 2.5,
    ..KEEP
};
/// The tall case of the Saturn in America and in Europe, opened as a book, its size from the
/// proportions of its scans.
const SATURN: Shape = Shape {
    width: 142.,
    height: 245.,
    depth: 19.,
    margin: 3.,
    corner: 2.5,
    ..KEEP
};
/// How much of the depth of a jewel case its spine takes.
pub(super) const JEWEL_SPINE: f32 = 0.62;
const JEWEL: Shape = Shape {
    kind: Kind::Jewel,
    width: 142.,
    height: 125.,
    depth: 10.4,
    margin: 2.2,
    lip: 2.,
    corner: 1.,
    heel: 1.,
    edge: 0.5,
    fold: 0.5,
    hinge: 19.5,
    spine: Spine::Left,
};
/// The same case scanned whole, its hinge with the booklet.
const JEWEL_WHOLE: Shape = Shape {
    margin: 1.,
    lip: 1.,
    hinge: 2.,
    ..JEWEL
};
/// The case of a game of two discs or more, as deep as two, with its booklet beside the hinge or with a
/// sheet that takes all of its front.
const JEWEL_OF_MANY: Shape = Shape {
    depth: 24.,
    ..JEWEL
};
const JEWEL_OF_MANY_WHOLE: Shape = Shape {
    margin: 3.5,
    hinge: 4.,
    ..JEWEL_OF_MANY
};
/// As tall as a DVD, and as wide and deep as its scans say: for a box of a system without a size of
/// its own, or that does not have it.
const CARDBOARD: Shape = Shape {
    kind: Kind::Cardboard,
    width: 135.,
    height: 190.,
    depth: 30.,
    margin: 0.,
    lip: 0.,
    corner: 0.6,
    heel: 0.6,
    edge: 0.6,
    fold: 0.6,
    hinge: 0.,
    spine: Spine::Left,
};
// The boxes of cardboard as they were sold in America and in Europe, measured from the sleeves that
// collectors keep them in and checked against the proportions of their scans.
const NES: Shape = Shape {
    width: 127.,
    height: 177.,
    depth: 25.,
    ..CARDBOARD
};
/// Lying down, with its spine along the top.
const SNES: Shape = Shape {
    width: 184.,
    height: 129.,
    depth: 30.,
    spine: Spine::Top,
    ..CARDBOARD
};
/// Lying down as that of the Super Nintendo, but with its spine on the short side.
const N64: Shape = Shape {
    width: 184.,
    height: 134.,
    depth: 33.,
    ..CARDBOARD
};
/// The same box with its spine read along the top, as many of its scans have it.
const N64_ON_TOP: Shape = Shape {
    spine: Spine::Top,
    ..N64
};
/// Standing, as it was sold in Japan.
const N64_OF_JAPAN: Shape = Shape {
    width: 134.,
    height: 184.,
    depth: 27.,
    ..CARDBOARD
};
/// The box of the Super Famicom: as wide as that of the Super Nintendo, and much lower.
const SUPER_FAMICOM: Shape = Shape {
    width: 190.,
    height: 103.,
    depth: 29.,
    ..SNES
};
/// The large box of the games of the PC until about 2001, before the one of the height of a DVD.
const LARGE: Shape = Shape {
    width: 190.,
    height: 240.,
    depth: 40.,
    ..CARDBOARD
};
/// Of the Game Boy, the Game Boy Color and the Game Boy Advance, all three square.
const GAME_BOY: Shape = Shape {
    width: 125.,
    height: 125.,
    depth: 23.,
    ..CARDBOARD
};

/// The cases the games of a system came in, with their colour and how clear they are, the most
/// common first: a box takes the one its scans fit best. A box of cardboard takes the colour of its
/// front instead. None for a system whose boxes had no one size.
fn cases_of(system: Option<&str>) -> &'static [(Shape, u32, f32)] {
    let system = system.map(|system| system.trim().to_uppercase());
    match system.as_deref() {
        Some("NES") => &[(NES, 0, 0.)],
        Some("SNES") => &[(SNES, 0, 0.), (SUPER_FAMICOM, 0, 0.)],
        Some("N64") => &[(N64, 0, 0.), (N64_ON_TOP, 0, 0.), (N64_OF_JAPAN, 0, 0.)],
        Some("GB" | "GBC" | "GBA") => &[(GAME_BOY, 0, 0.)],
        Some("MD") => &[(MEGA_DRIVE, 0x141517, 0.)],
        Some("XBOX") => &[(KEEP, 0x468939, 0.35)],
        Some("PC") => &[(KEEP, 0x232529, 0.), (JEWEL, 0x1d1e21, 0.), (LARGE, 0, 0.)],
        None | Some("PS2" | "GC") => &[(KEEP, 0x232529, 0.)],
        Some("X360") => &[(KEEP, 0x6fae2e, 0.5)],
        Some("WII") => &[(KEEP, 0xeceef0, 0.1)],
        Some("WIIU") => &[(KEEP, 0x2aa5dc, 0.5)],
        Some("PS5") => &[(BLU_RAY, 0x2f62c4, 0.6)],
        Some("PS4") => &[(BLU_RAY, 0x0d4bb0, 0.6)],
        Some("PS3") => &[(BLU_RAY, 0xb4bdc6, 0.8)],
        Some("XONE" | "XSX") => &[(BLU_RAY, 0x1a8a1a, 0.5)],
        // Clear shell on the original, translucent red on its successor.
        Some("NS") => &[(SWITCH, 0xbfc4c9, 0.8)],
        Some("NS2") => &[(SWITCH, 0xc7141f, 0.5)],
        Some("PSP") => &[(PSP, 0xc9ced4, 0.8)],
        Some("PSVITA") => &[(VITA, 0x2a5fb4, 0.6)],
        Some("DS") => &[(DS, 0x232529, 0.)],
        Some("3DS") => &[(DS, 0xe8eaec, 0.15)],
        Some("PS1" | "DC") => &[
            (JEWEL, 0x1d1e21, 0.),
            (JEWEL_WHOLE, 0x1d1e21, 0.),
            (JEWEL_OF_MANY, 0x1d1e21, 0.),
            (JEWEL_OF_MANY_WHOLE, 0x1d1e21, 0.),
        ],
        // In Japan, the case of a CD; in America and in Europe, a tall one of black plastic.
        Some("SAT") => &[(JEWEL, 0x1d1e21, 0.), (SATURN, 0x141517, 0.)],
        _ => &[],
    }
}

impl Shape {
    /// What half of a fold adds to each side of the paper, for it goes around and not across.
    pub fn half_fold(&self) -> f32 {
        self.fold * FRAC_PI_2 / 2.
    }

    /// How long the spine is: as tall as the case, or as wide when it is on the top.
    fn spine_length(&self) -> f32 {
        match self.spine {
            Spine::Left => self.height,
            Spine::Top => self.width,
        }
    }

    /// The room for what is printed on the spine, as thick for its length.
    fn spine(&self) -> f32 {
        match self.kind {
            Kind::Keep => self.depth / (self.height - 2. * self.margin),
            // The paper of the back folds into it, under the lid.
            Kind::Jewel => self.depth * JEWEL_SPINE / (self.height - 4.),
            Kind::Cardboard => self.depth / self.spine_length(),
        }
    }

    /// The room for the front, as wide and tall.
    fn front(&self) -> (f32, f32) {
        let width = match self.kind {
            Kind::Keep => self.width - self.fold - self.lip + self.half_fold(),
            Kind::Jewel => self.width - self.hinge - self.lip,
            Kind::Cardboard => self.width,
        };
        (width, self.height - 2. * self.margin)
    }

    fn scaled(self, by: f32) -> Self {
        Self {
            kind: self.kind,
            width: self.width * by,
            height: self.height * by,
            depth: self.depth * by,
            margin: self.margin * by,
            lip: self.lip * by,
            corner: self.corner * by,
            heel: self.heel * by,
            edge: self.edge * by,
            fold: self.fold * by,
            hinge: self.hinge * by,
            spine: self.spine,
        }
    }

    /// The surface, as rings that go around the case from its front to its back. Each point is a
    /// place and the way it faces, and a ring starts where it ends.
    pub fn rings(&self) -> Vec<Vec<(Vec3, Vec3)>> {
        let z = self.depth / 2.;
        self.slab(-z, z, true, true)
    }

    /// Across, where the fold ends and the flat of the front and of the back starts: the covers of a
    /// case are cut from its spine there, and turn on it.
    pub(super) fn cut(&self) -> f32 {
        self.fold - self.width / 2.
    }

    /// How long the paper is over the spine, up to the middle of each fold.
    pub(super) fn wrap(&self) -> f32 {
        self.depth - 2. * self.fold + 2. * self.half_fold()
    }

    /// The covers or the spine of a surface of the whole, cut in two along [`Shape::cut`]. Put
    /// together they are that surface again, with nothing between them.
    pub(super) fn cut_from(rings: &[Vec<Ring>], is_spine: bool) -> Vec<Vec<Ring>> {
        (rings.iter())
            .map(|ring| {
                // The corners by the spine are the last half of the outline, from the bottom up.
                let (low, high) = (ring.len() / 2, ring.len() - 1);
                let facing = Vec3(if is_spine { 1. } else { -1. }, 0., 0.);
                let (below, above) = ((ring[low].0, facing), (ring[high].0, facing));
                match is_spine {
                    true => [&ring[low..], &[above, below]].concat(),
                    false => [&ring[..=low], &[below, above], &ring[high..]].concat(),
                }
            })
            .collect()
    }

    /// Of the case between two depths, as one of its two halves: a side that is not round is the
    /// inside, where the halves meet, with sharp edges.
    pub fn slab(&self, low: f32, high: f32, round_low: bool, round_high: bool) -> Vec<Vec<Ring>> {
        self.slab_with_steps(low, high, round_low, round_high, 6)
    }

    pub(super) fn outline(&self, steps: usize) -> Vec<Edge> {
        let (x, y) = (self.width / 2., self.height / 2.);
        // From the corner at the top of the side that opens, as a clock goes.
        let corners = [
            (x, y, self.corner, 0.),
            (x, -y, self.corner, 1.),
            (-x, -y, self.heel, 2.),
            (-x, y, self.heel, 3.),
        ];
        (corners.into_iter())
            .flat_map(|(cx, cy, radius, quarter)| {
                let middle = (cx - cx.signum() * radius, cy - cy.signum() * radius);
                (0..=steps).map(move |step| {
                    let turned = (quarter + step as f32 / steps as f32) * FRAC_PI_2;
                    let (out_x, out_y) = turned.sin_cos();
                    let at = (middle.0 + out_x * radius, middle.1 + out_y * radius);
                    (at, (out_x, out_y))
                })
            })
            .collect()
    }

    pub fn slab_with_steps(
        &self,
        low: f32,
        high: f32,
        round_low: bool,
        round_high: bool,
        steps: usize,
    ) -> Vec<Vec<Ring>> {
        let outline = self.outline(steps);
        let radius = |is_round: bool, out_x: f32| {
            // The fold is rounder, and becomes the other edges along the corners by the spine.
            let radius = self.edge + (self.fold - self.edge) * (-out_x).max(0.);
            // Where the halves meet, sharp: round by less than a pixel, it would only shimmer.
            if is_round { radius } else { 0. }
        };
        let mut rings = extrude(&outline, low, high, |side, out_x| match side > 0. {
            true => radius(round_high, out_x),
            false => radius(round_low, out_x),
        });
        // Where the radius changes, the flat of a side would not be convex, and some of its triangles
        // would face the wrong way: it ends straight, where the fold does.
        let last = rings.len() - 1;
        for (index, is_round) in [(0, round_high), (last, round_low)] {
            for (place, _) in rings[index].iter_mut().filter(|_| is_round) {
                place.0 = place.0.max(self.cut());
            }
        }
        rings
    }

    /// Of a slab between two depths, with the edges where another piece rests on it turned in a
    /// little: they look as its sides do. Where the two meet, a pixel of its edge would otherwise show
    /// the inside, which is there but covered.
    pub(super) fn joined(&self, low: f32, high: f32, is_base: bool, lip: f32) -> Vec<Vec<Ring>> {
        let mut rings = self.slab(low, high, is_base, !is_base);
        let outline = self.outline(6);
        let ring = |inset: f32| {
            (outline.iter())
                .map(|&((x, y), (out_x, out_y))| {
                    let z = if is_base { high } else { low };
                    let place = Vec3(x - out_x * inset, y - out_y * inset, z);
                    (place, Vec3(out_x, out_y, 0.))
                })
                .collect()
        };
        // Those of a sharp edge are all in one place.
        let half = rings.len() / 2;
        if is_base {
            rings.splice(..half, [ring(lip), ring(0.)]);
        } else {
            rings.splice(half.., [ring(0.), ring(lip)]);
        }
        rings
    }
}

/// A point of a surface and the way it faces.
pub type Ring = (Vec3, Vec3);

/// A point of an outline, across and up, and the way it faces.
pub type Edge = ((f32, f32), (f32, f32));

/// The surface of a flat solid with this outline, seen from its front as a clock goes, between two
/// depths: rings from its front around its edge to its back. `radius` says how round the edge is,
/// on the front (1) or the back (-1), and how much a point faces the left.
pub fn extrude(
    outline: &[Edge],
    low: f32,
    high: f32,
    radius: impl Fn(f32, f32) -> f32,
) -> Vec<Vec<Ring>> {
    const EDGE_STEPS: usize = 5;
    let ring = |side: f32, step: usize| {
        let (up, out) = (step as f32 / EDGE_STEPS as f32 * FRAC_PI_2).sin_cos();
        let face = match side > 0. {
            true => high,
            false => low,
        };
        (outline.iter())
            .map(|((px, py), (out_x, out_y))| {
                let radius = radius(side, *out_x);
                let inward = radius * (1. - out);
                let place = Vec3(
                    px - out_x * inward,
                    py - out_y * inward,
                    face - side * radius * (1. - up),
                );
                (place, Vec3(out_x * out, out_y * out, side * up))
            })
            .collect()
    };
    let front = (0..=EDGE_STEPS).rev().map(|step| ring(1., step));
    let back = (0..=EDGE_STEPS).map(|step| ring(-1., step));
    front.chain(back).collect()
}

/// Takes a few tens of milliseconds, so never on the main thread.
pub fn build(recipe: &Recipe) -> Case {
    let scan = texture(&recipe.front);
    let back = recipe.back.as_deref().map(texture);
    // Some are kept lying down, as they are read.
    let spine = (recipe.spine.as_deref()).map(|image| texture(image).standing());
    let thick = (spine.as_ref().map(Texture::aspect)).filter(|thick| (0.02..=0.5).contains(thick));
    let cases = cases_of(recipe.system.as_deref());
    // Scanned with what was around it, a front is not of the shape of its case, or is less so.
    let whole = closest(cases, scan.aspect(), thick);
    let cut = scan.trimmed();
    let cut = cut.map(|cut| (closest(cases, cut.aspect(), thick), cut));
    let (found, front) = match cut {
        Some((Some(cut), front)) if whole.is_none_or(|whole| cut.1 + 0.02 < whole.1) => {
            (Some(cut), front)
        }
        _ => (whole, scan),
    };
    let tone = || {
        let [b, g, r] = front.tone().map(|part| part as u32);
        r << 16 | g << 8 | b
    };
    let (shape, plastic, clear) = match found {
        Some(((shape, plastic, clear), _)) => {
            let shape = shape.as_deep_as(thick);
            // Nothing is printed on the top, the bottom and the right of cardboard but the colour of
            // its front.
            let is_cardboard = shape.kind == Kind::Cardboard;
            (shape, if is_cardboard { tone() } else { plastic }, clear)
        }
        None => {
            let height = CARDBOARD.height;
            let shape = Shape {
                width: front.aspect() * height,
                depth: thick.map_or(CARDBOARD.depth, |thick| thick * height),
                ..CARDBOARD
            };
            (shape, tone(), 0.)
        }
    };
    let (wide, tall) = shape.front();
    let back = back.map(|back| back.cropped_to(wide / tall));
    let spine = spine.map(|spine| spine.cropped_to(shape.spine()));
    let spine_fit = spine
        .as_ref()
        .map_or(1., |spine| shape.spine_fit(spine.aspect()));
    let inside = inside_of(recipe.system.as_deref());
    let cut_out = |image: &Option<Arc<RenderImage>>| {
        let image = image.as_deref()?;
        let size = image.size(0);
        let pixels = image.as_bytes(0)?;
        Texture::cut_out(size.width.0 as u32, size.height.0 as u32, pixels)
    };
    let (label, label_back, inside_plastic) = match inside {
        Inside::Disc { .. } => (cut_out(&recipe.disc), None, [0.; 3]),
        Inside::Card { .. } | Inside::Umd { .. } => {
            let (plastic, label) = if let Inside::Card { plastic, .. } = inside {
                (plastic, cut_out(&recipe.cart_front))
            } else {
                // LaunchBox catalogues a UMD in its shell as a disc.
                (
                    0xe2e4e5,
                    cut_out(&recipe.cart_front).or_else(|| cut_out(&recipe.disc)),
                )
            };
            let back = cut_out(&recipe.cart_back);
            let tone = label
                .as_ref()
                .and_then(Texture::edge_tone)
                .or_else(|| back.as_ref().and_then(Texture::edge_tone));
            (label, back, tone.unwrap_or(bgr(plastic)))
        }
    };
    Case {
        model: Default::default(),
        system: recipe
            .system
            .as_deref()
            .unwrap_or_default()
            .trim()
            .to_ascii_uppercase(),
        shape: shape.scaled(1. / shape.height),
        plastic: bgr(plastic),
        clear,
        spine: spine.unwrap_or_else(|| front.margin()),
        spine_fit,
        back: back.unwrap_or_else(|| front.plain()),
        rims: front.rims(),
        paper: front.tone(),
        inside: inside.scaled(1. / shape.height),
        label,
        label_back,
        inside_plastic,
        front,
    }
}

impl Case {
    pub fn is_spine_on_top(&self) -> bool {
        self.shape.spine == Spine::Top
    }
}

type Known = (Shape, u32, f32);

/// The case that scans of these proportions fit best, and how far they are from it.
fn closest(cases: &[Known], wide: f32, thick: Option<f32>) -> Option<(Known, f32)> {
    (cases.iter())
        .filter_map(|known| Some((*known, distance(&known.0, wide, thick)?)))
        // The first of those as close, which is the most common.
        .min_by(|(_, one), (_, other)| one.total_cmp(other))
}

/// How far scans of these proportions are from what goes in a case, or none when they are not of it.
/// Many games of the PC came in large boxes, and some of every system did.
fn distance(shape: &Shape, wide: f32, thick: Option<f32>) -> Option<f32> {
    /// How much a scan may be stretched to fill its place.
    const STRETCH: f32 = 1.1;
    let (width, height) = shape.front();
    let stretched = wide / (width / height);
    if !(1. / STRETCH..=STRETCH).contains(&stretched) {
        return None;
    }
    let deeper = thick.map_or(1., |thick| shape.deeper(thick));
    let is_of_it = match shape.kind {
        // A case for more discs is deeper, up to twice as much. A thin spine is one scanned short.
        Kind::Keep => deeper < 1.95,
        Kind::Jewel => deeper < 1.9,
        Kind::Cardboard => (0.5..1.9).contains(&deeper),
    };
    // The spines are scanned with less care, so they only tell apart what the front does not. What
    // one of a jewel case says is how many discs it holds.
    let weight = if shape.kind == Kind::Keep { 0.05 } else { 0.2 };
    is_of_it.then(|| stretched.ln().abs() + weight * deeper.ln().abs())
}

impl Shape {
    /// How many times deeper than this a case with a spine this thick for its length is.
    fn deeper(&self, thick: f32) -> f32 {
        let place = match self.has_two_spines(thick) {
            true => JEWEL.spine(),
            false => self.spine(),
        };
        thick / place
    }

    /// As deep as its spine says, when that is clearly not how deep they usually are.
    fn as_deep_as(self, thick: Option<f32>) -> Self {
        let deeper = thick.map_or(1., |thick| self.deeper(thick));
        let is_other = match self.kind {
            Kind::Keep => deeper > 1.3,
            Kind::Jewel => false,
            Kind::Cardboard => !(0.75..=1.3).contains(&deeper),
        };
        Self {
            depth: self.depth * if is_other { deeper } else { 1. },
            ..self
        }
    }

    /// See [`Case::spine_fit`].
    fn spine_fit(&self, scanned: f32) -> f32 {
        /// Stretched by less, nobody can tell.
        const UNSEEN: f32 = 1.1;
        // The case of many discs shows one at each of its ends, and not one across.
        if self.has_two_spines(scanned) {
            return 1.;
        }
        let fit = self.spine() / scanned;
        if (1. / UNSEEN..=UNSEEN).contains(&fit) {
            1.
        } else {
            fit.clamp(0.4, 2.5)
        }
    }

    /// Whether a scan this thick is of one of the two spines of a case of many discs, which are as
    /// those of a case of one. Together, they are twice as thick or more.
    pub(super) fn has_two_spines(&self, scanned: f32) -> bool {
        self.kind == Kind::Jewel
            && self.depth > 1.5 * self.edge / JEWEL.edge * JEWEL.depth
            && scanned < 0.09
    }
}

fn texture(image: &RenderImage) -> Texture {
    let size = image.size(0);
    let pixels = image.as_bytes(0).unwrap_or_default();
    Texture::new(size.width.0 as u32, size.height.0 as u32, pixels)
}

#[cfg(test)]
pub(super) fn sample(system: &str) -> (Shape, Inside) {
    let (shape, ..) = cases_of(Some(system))[0];
    let scale = 1. / shape.height;
    (shape.scaled(scale), inside_of(Some(system)).scaled(scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Which case of its system scans of these proportions are shown in.
    fn case_of(system: &str, wide: f32, thick: Option<f32>) -> Option<Shape> {
        let found = closest(cases_of(Some(system)), wide, thick);
        found.map(|((shape, ..), _)| shape.as_deep_as(thick))
    }

    #[test]
    fn chooses_the_case_by_the_scans() {
        // Bloodborne.
        assert_eq!(
            case_of("ps4", 1531. / 1904., Some(55. / 640.)),
            Some(BLU_RAY)
        );
        assert_eq!(case_of("PC", 0.705, None), Some(KEEP));
        // A large box, as tall for its width but much thicker.
        assert_eq!(case_of("PC", 0.705, Some(0.2)), None);
        assert_eq!(case_of("PS1", 1., Some(0.06)), Some(JEWEL));
        assert!(cases_of(Some("VB")).is_empty());
        assert_eq!(cases_of(None)[0].0, KEEP);
    }

    /// Scans of LaunchBox that were once shown in the box of another edition.
    #[test]
    fn tells_apart_the_editions_of_a_system() {
        // Final Fantasy VII, of three discs, in Europe and in Japan, and in America.
        assert_eq!(
            case_of("PS1", 1617. / 1383., Some(75. / 1383.)),
            Some(JEWEL_OF_MANY_WHOLE)
        );
        assert_eq!(case_of("PS1", 907. / 858., Some(60. / 1200.)), Some(JEWEL));
        assert_eq!(case_of("PS1", 1., Some(0.13)), Some(JEWEL_OF_MANY));
        // Chrono Trigger, in Japan and in America.
        assert_eq!(
            case_of("SNES", 2261. / 1229., Some(97. / 640.)),
            Some(SUPER_FAMICOM)
        );
        assert_eq!(
            case_of("SNES", 4020. / 2865., Some(103. / 680.)),
            Some(SNES)
        );
        // Super Mario 64: its spine scanned from its side, from its top, and in Japan.
        assert_eq!(case_of("N64", 2100. / 1536., Some(367. / 1476.)), Some(N64));
        assert_eq!(
            case_of("N64", 1000. / 694., Some(364. / 2109.)),
            Some(N64_ON_TOP)
        );
        assert_eq!(
            case_of("N64", 720. / 1000., Some(97. / 680.)),
            Some(N64_OF_JAPAN)
        );
        // Half-Life, in the first box it had in Britain.
        assert_eq!(case_of("PC", 800. / 1011., Some(0.165)), Some(LARGE));
        assert_eq!(case_of("PC", 1.01, None), Some(JEWEL));
    }

    #[test]
    fn is_as_deep_as_its_spine() {
        // Two DVDs in a case of twice the depth, and a scan cropped short in one of the usual.
        let two = case_of("PS2", 0.71, Some(0.147)).unwrap();
        assert!((two.depth - 27.).abs() < 0.5, "{}", two.depth);
        assert_eq!(case_of("PS2", 0.71, Some(0.06)), Some(KEEP));
        let thin = case_of("GBA", 1., Some(0.11)).unwrap();
        assert!((thin.depth - 13.75).abs() < 0.1, "{}", thin.depth);
        // What is written on a spine keeps its shape, unless nobody can tell.
        assert_eq!(KEEP.spine_fit(0.079), 1.);
        assert!(KEEP.spine_fit(0.06) > 1.2);
    }

    /// The proportions of real scans of each: the front, and the spine as it was scanned standing.
    #[test]
    fn fits_the_scans_of_every_system() {
        for (system, wide, thick) in [
            ("NES", 0.73, 0.137),
            ("SNES", 1.433, 0.151),
            ("SNES", 1.368, 0.151),
            ("N64", 1.367, 0.248),
            ("GB", 1., 0.176),
            ("GBC", 1., 0.181),
            ("GBA", 1., 0.174),
            ("MD", 0.718, 0.172),
            ("DS", 1.118, 0.129),
            ("3DS", 1.121, 0.1),
            ("PSP", 0.583, 0.081),
            ("PSVITA", 0.789, 0.09),
            ("NS", 0.615, 0.061),
            ("PS1", 1.013, 0.046),
            ("DC", 1.007, 0.063),
            ("PS2", 0.708, 0.079),
            ("SAT", 0.593, 0.088),
            ("SAT", 1.01, 0.06),
        ] {
            let found = case_of(system, wide, Some(thick)).expect(system);
            let usual = (cases_of(Some(system)).iter()).any(|(shape, ..)| *shape == found);
            assert!(usual, "{system} {wide} {found:?}");
        }
    }

    #[test]
    fn lies_down_or_stands_as_it_was_sold() {
        let shape = |system| cases_of(Some(system))[0].0;
        for system in ["SNES", "N64", "DS", "3DS"] {
            assert!(shape(system).width > shape(system).height, "{system}");
        }
        for system in ["NES", "MD", "PS2", "PSP", "NS"] {
            assert!(shape(system).width < shape(system).height, "{system}");
        }
        assert_eq!(shape("SNES").spine, Spine::Top);
        assert_eq!(shape("N64").spine, Spine::Left);
        assert_eq!(shape("MD").kind, Kind::Keep);
        for system in ["NES", "SNES", "N64", "GB", "GBC", "GBA"] {
            assert_eq!(shape(system).kind, Kind::Cardboard, "{system}");
        }
    }

    #[test]
    fn keeps_a_box_that_does_not_match_its_system_as_its_scans_say() {
        // A spine of a box of the Super Nintendo much thicker than one.
        assert_eq!(case_of("SNES", 1.43, Some(0.4)), None);
        // A front standing up of one that only lay down.
        assert_eq!(case_of("GB", 0.72, None), None);
    }

    /// Each corner at least as round as the edges that meet in it: else the flat of the front, set
    /// in from the edge, would cross itself, and show its back through the front.
    #[test]
    fn keeps_the_flat_of_its_sides_whole() {
        for shape in [
            KEEP,
            BLU_RAY,
            SWITCH,
            DS,
            MEGA_DRIVE,
            SATURN,
            JEWEL,
            CARDBOARD,
            NES,
            SNES,
            N64,
            GAME_BOY,
            LARGE,
            SUPER_FAMICOM,
            JEWEL_WHOLE,
            JEWEL_OF_MANY,
            JEWEL_OF_MANY_WHOLE,
        ] {
            let z = shape.depth / 2.;
            for rings in [
                shape.rings(),
                shape.slab(-z, 0., true, false),
                shape.slab(0., z, false, true),
            ] {
                for flat in [&rings[0], &rings[rings.len() - 1]] {
                    let points: Vec<_> = flat.iter().map(|(place, _)| (place.0, place.1)).collect();
                    for index in 0..points.len() {
                        let [a, b, c] = [0, 1, 2].map(|step| points[(index + step) % points.len()]);
                        // As a clock goes, it only ever turns right, or goes straight on.
                        let turn = (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0);
                        // Points of a corner as round as its edge are all in one place.
                        let noise = 1e-6 * shape.width * shape.height;
                        assert!(turn <= noise, "{shape:?} {index} {turn}");
                    }
                }
            }
        }
    }

    #[test]
    fn is_round_all_around() {
        for shape in [
            KEEP,
            BLU_RAY,
            SWITCH,
            DS,
            MEGA_DRIVE,
            SATURN,
            JEWEL,
            CARDBOARD,
            NES,
            SNES,
            N64,
            GAME_BOY,
            LARGE,
            SUPER_FAMICOM,
            JEWEL_WHOLE,
            JEWEL_OF_MANY,
            JEWEL_OF_MANY_WHOLE,
        ] {
            let rings = shape.rings();
            let (x, y, z) = (shape.width / 2., shape.height / 2., shape.depth / 2.);
            for (place, facing) in rings.iter().flatten() {
                assert!(place.0.abs() <= x + 1e-3 && place.1.abs() <= y + 1e-3);
                assert!(place.2.abs() <= z + 1e-3);
                assert!((facing.dot(*facing) - 1.).abs() < 1e-3);
                assert!(facing.dot(*place) > 0.);
            }
        }
    }
}
