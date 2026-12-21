//! The triangles a piece is drawn with, as the eye sees them, and the edges of a whole.

use super::*;

/// A number that changes evenly over the picture.
pub(super) type Plane = [f32; 3];

pub(super) fn on(plane: &Plane, x: f32, y: f32) -> f32 {
    plane[0] * x + plane[1] * y + plane[2]
}

/// A point of the surface: where it is on the case and the way it faces.
#[derive(Clone, Copy)]
pub(super) struct Corner {
    pub(super) place: Vec3,
    pub(super) facing: Vec3,
    /// On the picture.
    pub(super) at: (f32, f32, f32),
}

/// A piece of the surface that faces the eye.
pub(super) struct Triangle {
    /// How far inside of each edge a pixel is.
    pub(super) edges: [Plane; 3],
    pub(super) top: f32,
    pub(super) bottom: f32,
    /// How much of each corner there is at a pixel.
    pub(super) shares: [Plane; 3],
    pub(super) corners: [Corner; 3],
}

impl Triangle {
    fn new(corners: [Corner; 3]) -> Option<Self> {
        let [a, b, c] = corners.map(|corner| corner.at);
        // Twice the area. The corners go as a clock does when seen from outside.
        let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        if area < 1e-3 {
            return None;
        }
        let shares = [(b, c), (c, a), (a, b)].map(|(from, to)| {
            let (dx, dy) = ((to.0 - from.0) / area, (to.1 - from.1) / area);
            [-dy, dx, dy * from.0 - dx * from.1]
        });
        let edges = shares.map(|share| {
            let length = share[0].hypot(share[1]).max(f32::EPSILON);
            share.map(|part| part / length)
        });
        let heights = [a.1, b.1, c.1];
        Some(Self {
            edges,
            top: heights.into_iter().fold(f32::INFINITY, f32::min) - REACH,
            bottom: heights.into_iter().fold(f32::NEG_INFINITY, f32::max) + REACH,
            shares,
            corners,
        })
    }

    /// Says in `found` which pixels of a row are its own: those deeper inside it than in any other.
    pub(super) fn claim(&self, index: u16, y: f32, found: &mut [(f32, u16)]) {
        let (mut start, mut end) = (0., found.len() as f32);
        for [a, b, c] in self.edges {
            let rest = b * y + c + REACH;
            if a.abs() < 1e-6 {
                if rest <= 0. {
                    return;
                }
            } else if a > 0. {
                start = f32::max(start, -rest / a - 1.);
            } else {
                end = f32::min(end, -rest / a + 1.);
            }
        }
        if end <= start {
            return;
        }
        let range = start as usize..(end.ceil() as usize).min(found.len());
        for (x, best) in range.clone().zip(&mut found[range]) {
            let x = x as f32 + 0.5;
            let inside = (self.edges.iter())
                .map(|edge| on(edge, x, y))
                .fold(f32::INFINITY, f32::min);
            if inside > best.0 {
                // Beyond a corner the extended edge lines can pass close to
                // the pixel while the triangle itself is several pixels away.
                let distance = if inside < 0. {
                    -self.closest(x, y).0.sqrt()
                } else {
                    inside
                };
                if distance > best.0 {
                    *best = (distance, index);
                }
            }
        }
    }

    /// Squared distance and barycentric weights of the nearest boundary point.
    fn closest(&self, x: f32, y: f32) -> (f32, [f32; 3]) {
        let mut best = f32::INFINITY;
        let mut weights = [0.; 3];
        for i in 0..3 {
            let j = (i + 1) % 3;
            let (a, b) = (self.corners[i].at, self.corners[j].at);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(f32::EPSILON))
                .clamp(0., 1.);
            let d = (a.0 + t * dx - x).powi(2) + (a.1 + t * dy - y).powi(2);
            if d < best {
                best = d;
                weights = [0.; 3];
                weights[i] = 1. - t;
                weights[j] = t;
            }
        }
        (best, weights)
    }

    pub(super) fn look(&self, x: f32, y: f32) -> (Vec3, Vec3) {
        // Sample the nearest point at the softened edge, then correct for perspective.
        let mut weights: [f32; 3] = std::array::from_fn(|i| on(&self.shares[i], x, y));
        if weights.iter().any(|&w| w < 0.) {
            weights = self.closest(x, y).1;
        }
        let shares: [f32; 3] = std::array::from_fn(|i| weights[i] * self.corners[i].at.2);
        let whole = 1. / (shares[0] + shares[1] + shares[2]).max(f32::EPSILON);
        let mix = |read: fn(&Corner) -> Vec3| {
            let [a, b, c] = std::array::from_fn(|i| read(&self.corners[i]) * shares[i]);
            (a + b + c) * whole
        };
        (
            mix(|corner| corner.place),
            mix(|corner| corner.facing).unit(),
        )
    }
}

/// The edge of the whole case on the picture: how far inside of each line a pixel is.
pub(super) fn outline(corners: &[Corner]) -> Vec<Plane> {
    let mut points: Vec<_> = (corners.iter())
        .map(|corner| (corner.at.0, corner.at.1))
        .collect();
    points.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let cross = |o: (f32, f32), a: (f32, f32), b: (f32, f32)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let half = |points: &mut dyn Iterator<Item = (f32, f32)>| {
        let mut line: Vec<(f32, f32)> = Vec::new();
        for point in points {
            while let [.., before, last] = line[..]
                && cross(before, last, point) <= 0.
            {
                line.pop();
            }
            line.push(point);
        }
        line.pop();
        line
    };
    let mut around = half(&mut points.iter().copied());
    around.extend(half(&mut points.iter().rev().copied()));
    (0..around.len())
        .filter_map(|index| {
            let (from, to) = (around[index], around[(index + 1) % around.len()]);
            let (dx, dy) = (to.0 - from.0, to.1 - from.1);
            let length = dx.hypot(dy);
            let (dx, dy) = (dx / length, dy / length);
            (length > 1e-4).then_some([-dy, dx, dy * from.0 - dx * from.1])
        })
        .collect()
}

/// A piece as it stands on the picture: its points, and the triangles of them that face the eye.
pub(super) fn surface(part: &Part, turn: &Turn, eye: &Eye) -> (Vec<Corner>, Vec<Triangle>) {
    let rings: Vec<Vec<Corner>> = (part.rings.iter())
        .map(|ring| {
            (ring.iter())
                .map(|&(place, facing)| Corner {
                    place,
                    facing,
                    at: eye.project(turn.apply(part.placed.point(place))),
                })
                .collect()
        })
        .collect();
    let mut triangles = Vec::new();
    let around = rings.first().map_or(0, Vec::len);
    for pair in rings.windows(2) {
        for index in 0..around {
            let next = (index + 1) % around;
            let (a, b) = (pair[0][index], pair[0][next]);
            let (c, d) = (pair[1][next], pair[1][index]);
            triangles.extend(Triangle::new([a, d, b]));
            triangles.extend(Triangle::new([b, d, c]));
        }
    }
    // The flat of the front and of the back, from its middle: triangles fanned out of one corner
    // would be long and thin, and a pixel along one could take a point far from it.
    for (ring, is_front) in rings
        .first()
        .zip(Some(true))
        .into_iter()
        .chain(rings.last().zip(Some(false)))
    {
        let sum = (ring.iter()).fold(Vec3(0., 0., 0.), |sum, corner| sum + corner.place);
        let place = sum * (1. / around.max(1) as f32);
        let facing = Vec3(0., 0., if is_front { 1. } else { -1. });
        let middle = Corner {
            place,
            facing,
            at: eye.project(turn.apply(part.placed.point(place))),
        };
        for index in 0..around {
            let (a, b) = (ring[index], ring[(index + 1) % around]);
            triangles.extend(match is_front {
                true => Triangle::new([middle, a, b]),
                false => Triangle::new([middle, b, a]),
            });
        }
    }
    (rings.into_iter().flatten().collect(), triangles)
}
