//! A frame: the pieces as they stand at a moment of the motion, drawn row by row on several threads.

use std::sync::{Mutex, PoisonError};

use super::*;

/// A piece ready to be drawn.
pub(super) struct Drawn<'a> {
    pub(super) part: &'a Part<'a>,
    pub(super) triangles: Vec<Triangle>,
    pub(super) outline: Vec<Plane>,
    pub(super) top: f32,
    pub(super) bottom: f32,
    /// The columns of the picture it can be in.
    pub(super) columns: std::ops::Range<usize>,
    pub(super) light: f32,
    pub(super) sight: Sight,
    pub(super) foreground: bool,
    /// Whether nothing is seen through it, wherever it is.
    pub(super) is_opaque: bool,
}

/// The pixel selected belongs to the picture actually displayed, even while the
/// next one is being drawn. The clear hub is selectable but its empty hole isn't.
pub struct Hits {
    pub(super) width: u32,
    pub(super) pieces: Vec<Option<Look>>,
}

impl Hits {
    pub fn media_at(&self, u: f32, v: f32) -> bool {
        if !(0. ..1.).contains(&u) || !(0. ..1.).contains(&v) {
            return false;
        }
        let width = self.width as usize;
        let height = self.pieces.len() / width;
        let index = (v * height as f32) as usize * width + (u * width as f32) as usize;
        self.pieces
            .get(index)
            .copied()
            .flatten()
            .is_some_and(Look::is_media)
    }
}

pub struct Picture {
    pub pixels: Vec<u8>,
    pub hits: Hits,
}

pub(super) struct Composition<'a> {
    pub(super) parts: Vec<Part<'a>>,
    pub(super) case_eye: Eye,
    pub(super) media_eye: Eye,
    pub(super) light: f32,
}

/// Keep a disc parallel to its tray until the case has passed behind the
/// entire volume it can sweep while turning, including on its return.
pub(super) const UNSEATED: f32 = 0.23;

pub(super) const CLEAR_OF_CASE: f32 = 0.48;

pub(super) fn disc_tray(case: &Case) -> bool {
    case.shape.kind != Kind::Cardboard
        && matches!(case.inside, Inside::Disc { .. } | Inside::Umd { .. })
}

pub(super) fn smooth(out: f32, start: f32, end: f32) -> f32 {
    let t = ((out - start) / (end - start)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// A reset can turn the case past edge-on with a disc still in flight.
/// Turn the whole assembly together while lifting so the tray cannot
/// move through the disc when the case starts travelling away from us.
pub(super) fn tray_pose(case: &Case, mut pose: Pose, open: f32, out: f32) -> Pose {
    if out > 0. && disc_tray(case) {
        let yaw = Pose {
            yaw: pose.yaw + parts::media_yaw(case, open),
            ..pose
        }
        .wound()
        .yaw;
        let edge = TAU / 4.;
        pose.yaw += (yaw.clamp(-edge, edge) - yaw) * smooth(out, 0., UNSEATED);
    }
    pose
}

pub(super) fn disc_clearance(parts: &[Part], turn: &Turn, mut release: Vec3) -> (Vec3, f32) {
    let Some(disc) = parts.iter().find(|p| p.look.is_media()) else {
        return (release, 0.95);
    };
    let normal = disc.placed.way(Vec3(0., 0., 1.));
    let mut case_top = f32::NEG_INFINITY;
    let mut disc_bottom = f32::INFINITY;
    let mut nearest = f32::NEG_INFINITY;
    let mut radius_squared = 0_f32;

    for part in parts {
        if part.look.is_media() {
            for &(point, _) in part.rings.iter().flatten() {
                radius_squared = radius_squared.max(point.dot(point));
                disc_bottom = disc_bottom.min(point.2);
            }
        } else {
            for &(point, _) in part.rings.iter().flatten() {
                let position = part.placed.point(point);
                case_top = case_top.max(normal.dot(position - disc.placed.shift));
                nearest = nearest.max(turn.apply(position).2);
            }
        }
    }
    // First clear the raised hinge and the far edge of the open lid along
    // the tray normal. Then reserve the disc's swept radius in camera space.
    release.2 = release.2.max(case_top - disc_bottom + 0.01);
    let farthest_centre = turn.apply(disc.placed.point(release)).2.min(0.);
    (
        release,
        (nearest - farthest_centre + radius_squared.sqrt() + 0.02).max(0.95),
    )
}

/// A short lift, then the case recedes into the shade. Only the foreground
/// follows the zoom so the box keeps its scale behind even a tiny Switch card.
pub(super) fn compose(
    case: &Case,
    pose: Pose,
    open: f32,
    view: View,
    lens: Lens,
    inspection: Inspection,
) -> Composition<'_> {
    let out = inspection.out;
    let mut parts = parts::assemble(case, open);
    let (reach, tall) = parts::extent(&parts);
    let mut eye = Eye::new(reach, tall, pose.pitch, view, lens);
    if out <= 0. {
        if open <= 0.
            && let Some(shell) = parts::closed(case)
        {
            parts = vec![shell];
        }
        return Composition {
            parts,
            case_eye: eye,
            media_eye: eye,
            light: 1.,
        };
    }
    let turn = Turn::new(pose);
    let inverse = pose.rotation().inverse();
    let camera = Placed::rotated(inverse, Vec3(0., 0., 0.));
    let release = parts::release(case);
    let (release, lift, centre, retreat) = if disc_tray(case) {
        let lift = smooth(out, 0., UNSEATED);
        let back = smooth(out, UNSEATED, CLEAR_OF_CASE);
        let centre = smooth(out, CLEAR_OF_CASE, 0.92);
        let (release, distance) = disc_clearance(&parts, &turn, release);
        // No sideways movement while the disc is still over the spindle.
        (
            release,
            lift,
            centre,
            Vec3(-0.06 * centre, -0.22 * centre, -distance * back),
        )
    } else {
        (
            release,
            smooth(out, 0., 0.35),
            smooth(out, 0.32, 0.86),
            Vec3(-0.06, -0.22, -0.95) * smooth(out, 0.24, 0.84),
        )
    };
    let retreat = camera.way(retreat);
    let zoom = smooth(out, 0.51, 1.);
    let away = smooth(out, 0.24, 0.84);
    let case_eye = Eye::new(
        reach,
        tall,
        pose.pitch,
        view,
        Lens {
            zoom: lens.zoom + (1. - lens.zoom) * away,
            across: lens.across * (1. - away),
            down: lens.down * (1. - away),
        },
    );
    let (w, h, _) = parts::inside_size(case);
    let mut focal = DISTANCE * view.width.min(view.height) as f32 / w.max(h);
    let start = Rotation::around_y(euclid::Angle::radians(parts::media_yaw(case, open)));
    let mut goal = inspection.rotation.then(&inverse).normalize();
    // q and -q are the same rotation. Keep the shortest arc well-defined
    // even after dragging all the way around to negative identity.
    if start.r * goal.r + start.j * goal.j < 0. {
        goal = Rotation::quaternion(-goal.i, -goal.j, -goal.k, -goal.r);
    }
    let rotation = start.slerp(&goal, centre);
    for part in &mut parts {
        if !part.look.is_media() {
            part.placed.shift = part.placed.shift + retreat;
            continue;
        }
        let released = part.placed.shift + part.placed.way(release) * lift;
        let shift = released * (1. - centre);
        part.placed = Placed::rotated(rotation, shift);
        if zoom > 0. {
            // Fit the projected outline in both dimensions. Limit magnification
            // edge-on so turning a thin card doesn't turn into an unintended zoom.
            for &(point, _) in part.rings.iter().flatten() {
                let Vec3(x, y, z) = turn.apply(part.placed.point(point));
                let scale = (DISTANCE - z) * 0.45;
                focal = focal
                    .min(scale * view.width as f32 / x.abs())
                    .min(scale * view.height as f32 / y.abs());
            }
        }
    }
    // Every moulding, including the recessed board, uses one projection.
    eye.focal += (focal * lens.zoom - eye.focal) * zoom;
    Composition {
        parts,
        case_eye,
        media_eye: eye,
        light: 1. - 0.67 * away,
    }
}

#[cfg(test)]
pub(super) fn draw(case: &Case, pose: Pose, open: f32, view: View, lens: Lens) -> Vec<u8> {
    frame(case, pose, open, view, lens, Inspection::default()).pixels
}

/// BGRA and the visible piece at each pixel, produced in the same pass.
pub fn frame(
    case: &Case,
    pose: Pose,
    open: f32,
    view: View,
    lens: Lens,
    inspection: Inspection,
) -> Picture {
    let pose = tray_pose(case, pose, open, inspection.out);
    let Composition {
        parts,
        case_eye,
        media_eye,
        light,
    } = compose(case, pose, open, view, lens, inspection);
    let scene = Scene::new(case, pose, open, &case_eye, &media_eye, &parts);
    let mut drawn: Vec<_> = (parts.iter())
        .map(|part| {
            let media = part.look.is_media();
            let eye = if media { &media_eye } else { &case_eye };
            let (corners, triangles) = surface(part, &scene.turn, eye);
            Drawn {
                part,
                sight: scene.sight(&part.placed),
                light: if media { 1. } else { light },
                foreground: media && inspection.out == 1.,
                is_opaque: match part.look {
                    Look::Disc => false,
                    Look::Lid => case.shape.kind != Kind::Jewel,
                    _ => true,
                },
                top: triangles
                    .iter()
                    .map(|t| t.top)
                    .fold(f32::INFINITY, f32::min),
                bottom: triangles
                    .iter()
                    .map(|t| t.bottom)
                    .fold(f32::NEG_INFINITY, f32::max),
                columns: {
                    let across = || corners.iter().map(|corner| corner.at.0);
                    let start = across().fold(f32::INFINITY, f32::min) - 1.;
                    let end = across().fold(f32::NEG_INFINITY, f32::max) + 1.;
                    let wide = view.width as usize;
                    let start = (start.max(0.) as usize).min(wide);
                    start..(end.max(0.).ceil() as usize).clamp(start, wide)
                },
                triangles,
                outline: outline(&corners),
            }
        })
        .collect();
    // In the hand the two projections are independent. The case can only
    // show through the hole, clear hub and softened edge, even when tilted.
    if inspection.out == 1. {
        drawn.sort_by_key(|piece| !piece.foreground);
    }
    let stride = view.width as usize * 4;
    let mut picture = vec![0; stride * view.height as usize];
    let threads = thread::available_parallelism().map_or(1, |count| count.get().min(MAX_THREADS));
    let (scene, drawn) = (&scene, &drawn);
    let mut hits = Hits {
        width: view.width,
        pieces: vec![None; picture.len() / 4],
    };
    // Each thread takes the next row when it is done with its last: some rows are empty, others cross
    // everything there is in a case, and not every core is as fast.
    let rows = picture
        .chunks_exact_mut(stride)
        .zip(hits.pieces.chunks_exact_mut(view.width as usize))
        .enumerate();
    let rows = Mutex::new(rows);
    let next = || (rows.lock().unwrap_or_else(PoisonError::into_inner)).next();
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut found: Vec<_> = (drawn.iter())
                    .map(|piece| vec![Found::NOTHING; piece.columns.len()])
                    .collect();
                while let Some((y, (row, hits))) = next() {
                    draw_row(scene, drawn, y as f32 + 0.5, &mut found, row, hits);
                }
            });
        }
    });
    Picture {
        pixels: picture,
        hits,
    }
}

/// Points spread evenly over a pixel, from its middle. Two pieces side by side share those of a pixel
/// that both cross, and leave none between them; were each only as opaque as it covers the pixel,
/// what is behind would show through every joint of a case.
const SAMPLES: [(f32, f32); 32] = {
    let mut points = [(0., 0.); 32];
    let mut at = 0;
    while at < points.len() {
        // The bits of the row in reverse order, so that no two are near in both directions.
        let across = (at as u32).reverse_bits() >> 27;
        points[at] = (
            (across as f32 + 0.5) / 32. - 0.5,
            (at as f32 + 0.5) / 32. - 0.5,
        );
        at += 1;
    }
    points
};

/// How much of a pixel is inside an outline, and which of its points are.
fn coverage(outline: &[Plane], x: f32, y: f32) -> (f32, u32) {
    let mut nearest = 1_f32;
    let mut mask = u32::MAX;
    for line in outline {
        let inside = on(line, x, y);
        nearest = nearest.min(inside);
        // From the middle of a pixel to its corner.
        if inside < 0.71 {
            for (at, (dx, dy)) in SAMPLES.iter().enumerate() {
                let is_out = inside + line[0] * dx + line[1] * dy < 0.;
                mask &= !(u32::from(is_out) << at);
            }
        }
    }
    ((nearest + 0.5).clamp(0., 1.), mask)
}

/// What of a piece a pixel shows, before it is put over or under the others.
#[derive(Clone, Copy)]
pub(super) struct Layer<'a> {
    pub(super) near: f32,
    pub(super) covered: f32,
    /// Which of the points of [`SAMPLES`] it covers, when it does not cover the whole pixel.
    pub(super) mask: u32,
    pub(super) part: usize,
    pub(super) triangle: &'a Triangle,
    /// What is on the other side of an edge that crosses the pixel, and how much of it is of this one.
    pub(super) beyond: Option<(&'a Triangle, f32)>,
}

pub(super) fn draw_row(
    scene: &Scene,
    drawn: &[Drawn],
    y: f32,
    found: &mut [Vec<Found>],
    row: &mut [u8],
    hits: &mut [Option<Look>],
) {
    let wide = row.len() as f32 / 4.;
    // Most rows miss the small mouldings entirely. Only their own rows pay for them.
    let mut active = Vec::with_capacity(drawn.len());
    for (index, (piece, found)) in drawn.iter().zip(found.iter_mut()).enumerate() {
        if !(piece.top..=piece.bottom).contains(&y) {
            continue;
        }
        // Intersect the half-planes once per row. Only the softened boundary
        // needs the exact distance to every edge.
        let (mut left, mut right) = (0_f32, wide);
        let (mut start, mut end) = (0_f32, wide);
        for &[a, b, c] in &piece.outline {
            let offset = 0.5 - b * y - c;
            if a > 0. {
                left = left.max(offset / a);
                start = start.max((offset - 1.) / a);
            } else if a < 0. {
                right = right.min(offset / a);
                end = end.min((offset - 1.) / a);
            } else if offset > 0. {
                right = -1.;
            }
        }
        if end >= start {
            // Only the columns it takes: most pieces are far narrower than the picture.
            let own = &piece.columns;
            let start = (start as usize).clamp(own.start, own.end);
            let columns = start..(end.ceil() as usize).clamp(start, own.end);
            let found = &mut found[start - own.start..columns.end - own.start];
            found.fill(Found::NOTHING);
            for (index, triangle) in piece.triangles.iter().enumerate() {
                if (triangle.top..=triangle.bottom).contains(&y) {
                    triangle.claim(index as u16, y, columns.clone(), found);
                }
            }
            active.push((index, piece, left..=right, columns));
        }
    }
    if active.is_empty() {
        return;
    }
    // A narrow rail or contact only needs a few columns. Cull in small
    // runs, preserving depth order and the half pixel of antialiasing.
    const RUN: usize = 32;
    let mut nearby = Vec::with_capacity(active.len());
    let mut layers = Vec::<Layer>::with_capacity(active.len());
    'pixel: for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x_at = x as f32 + 0.5;
        layers.clear();
        if x % RUN == 0 {
            nearby.clear();
            for (index, piece, full, span) in &active {
                if span.start < x + RUN && span.end > x {
                    nearby.push((*index, *piece, full, span));
                }
            }
        }
        // How near what hides all that is behind it is.
        let mut hidden = f32::NEG_INFINITY;
        for &(index, piece, full, span) in &nearby {
            if !span.contains(&x) {
                continue;
            }
            let found = &found[index][x - piece.columns.start];
            if !piece.foreground
                && layers.first().is_some_and(|layer| {
                    let front = &drawn[layer.part];
                    front.foreground && front.part.look != Look::Disc && layer.covered == 1.
                })
            {
                break;
            }
            let Some(triangle) = piece.triangles.get(usize::from(found.first.1)) else {
                continue;
            };
            let (covered, mask) = if full.contains(&x_at) {
                (1., u32::MAX)
            } else {
                coverage(&piece.outline, x_at, y)
            };
            if covered <= 0. {
                continue;
            }
            // Two sides that meet in an edge share its pixels, and one thinner than a pixel is there as
            // much as it shows: read at one point only, it would come and go along the edge.
            let beyond = (piece.triangles.get(usize::from(found.second.1)))
                .map(|other| (other, found.split()))
                .filter(|(_, split)| *split < 1.);
            // The side a piece was cut at only shows once the joint is open: its colour in the pixels
            // of the edge would draw a joint that is still closed.
            let (triangle, inside, beyond) = match beyond {
                Some((other, _)) if triangle.is_cut => (other, found.second.0, None),
                Some((other, _)) if other.is_cut => (triangle, found.first.0, None),
                beyond => (triangle, found.first.0, beyond),
            };
            if piece.foreground
                && covered == 1.
                && piece.part.look == Look::Disc
                && beyond.is_none()
            {
                // Skip both sorting and sampling the hidden pieces on the opaque part of a label, which
                // can fill most of the frame.
                let (place, facing) = triangle.look(x_at, y);
                let matter = scene.shade(piece.part.look, place, facing, piece.sight.eye);
                if matter.solid == 1. {
                    let lit = scene.lit(&matter, place, &piece.sight);
                    let [b, g, r] = lit.map(|value| value.round() as u8);
                    *pixel = [b, g, r, 255];
                    hits[x] = Some(piece.part.look);
                    continue 'pixel;
                }
            }
            // Media always covers the recessed case, but the rails must still occlude contacts when the
            // card turns edge-on.
            let front = if piece.foreground { 1. } else { 0. };
            let mut near = triangle.near(x_at, y, inside);
            // Pieces that touch are as near where they do. The edge of the one that rests on the other
            // is in front, and the side it was cut at behind.
            if triangle.is_cut {
                near -= scene.pixel * near * near;
            } else if covered < 1. {
                near += 0.5 * scene.pixel * near * near;
            }
            let near = front + near;
            if near < hidden {
                continue;
            }
            if covered == 1. && piece.is_opaque {
                hidden = near;
            }
            let layer = Layer {
                near,
                covered,
                mask,
                part: index,
                triangle,
                beyond,
            };
            // Nearest first.
            let at = layers.partition_point(|before| before.near >= near);
            layers.insert(at, layer);
        }
        let (mut colour, mut taken) = ([0.; 3], 0.);
        // Alone, the edge of a piece is as soft as its distance says. With others, what each leaves
        // free of the pixel is told point by point.
        let is_shared = layers.len() > 1 && layers.iter().any(|layer| layer.covered < 1.);
        let mut free = [1_f32; SAMPLES.len()];
        for layer in &layers {
            let Drawn { part, sight, .. } = &drawn[layer.part];
            let look = |(place, facing), triangle: &Triangle| {
                let matter = scene.shade(part.look, place, facing, sight.eye);
                let lit = match triangle.bend {
                    None => scene.lit(&matter, place, sight),
                    Some(bend) => scene.lit_over(&matter, place, sight, bend),
                };
                (lit, matter.solid)
            };
            let at = layer.triangle.look(x_at, y);
            let (mut lit, mut solid) = look(at, layer.triangle);
            let mut beyond = None;
            if let Some((triangle, split)) = layer.beyond
                // Not one of its back, which its edge would let through.
                && triangle.near(x_at, y, -1.) > layer.near - 4. * scene.pixel * layer.near.powi(2)
                && let other = triangle.look(x_at, y)
                && other.1.dot(at.1) < 0.9
            {
                let (other, other_solid) = look(other, triangle);
                if is_shared {
                    beyond = Some((triangle, other, other_solid));
                } else {
                    lit = scene.blend(other, lit, split);
                    solid = other_solid + (solid - other_solid) * split;
                }
            }
            let light = drawn[layer.part].light;
            // Of the pixel, what the piece takes with the side it is read at, and with the one beyond.
            let mut shares = [0.; 2];
            if is_shared {
                for (at, free) in free.iter_mut().enumerate() {
                    if layer.mask >> at & 1 == 0 || *free <= 0. {
                        continue;
                    }
                    let (dx, dy) = SAMPLES[at];
                    let inside = |triangle: &Triangle| triangle.inside(x_at + dx, y + dy);
                    let is_beyond =
                        beyond.is_some_and(|(other, _, _)| inside(other) > inside(layer.triangle));
                    let solid = beyond.filter(|_| is_beyond).map_or(solid, |other| other.2);
                    let stopped = *free * solid;
                    *free -= stopped;
                    shares[usize::from(is_beyond)] += stopped / SAMPLES.len() as f32;
                }
            } else {
                shares[0] = (1. - taken) * solid * layer.covered;
            }
            let share = shares[0] + shares[1];
            if hits[x].is_none() && share > 0.1 {
                hits[x] = Some(part.look);
            }
            let sides = [Some(lit), beyond.map(|other| other.1)];
            for (lit, share) in sides.into_iter().flatten().zip(shares) {
                for (total, part) in colour.iter_mut().zip(lit) {
                    *total += part.clamp(0., 255.) * light * share;
                }
            }
            taken += share;
            if taken > 0.998 {
                break;
            }
        }
        if taken <= 0. {
            continue;
        }
        let [b, g, r] = colour.map(|part| (part / taken).round() as u8);
        *pixel = [b, g, r, (taken * 255.).round() as u8];
    }
}
