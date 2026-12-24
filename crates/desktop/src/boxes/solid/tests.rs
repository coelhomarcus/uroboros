use super::{
    super::{case::Shape, texture::Texture},
    compose::*,
    *,
};

const FRONT: [u8; 4] = [200, 0, 0, 255];
const BACK: [u8; 4] = [0, 200, 0, 255];
const SPINE: [u8; 4] = [0, 0, 200, 255];
const VIEW: View = View {
    width: 120,
    height: 120,
};

fn plain(colour: [u8; 4]) -> Texture {
    Texture::from_pixels(1, 1, vec![colour])
}

fn case(kind: Kind) -> Case {
    let is_boxed = kind == Kind::Cardboard;
    let round = |by: f32| if is_boxed { 0.003 } else { by };
    Case {
        model: Default::default(),
        system: String::new(),
        shape: Shape {
            kind,
            width: 0.7,
            height: 1.,
            depth: 0.1,
            margin: 0.02,
            lip: 0.02,
            corner: round(0.02),
            heel: round(0.012),
            edge: round(0.006),
            fold: round(0.012),
            hinge: 0.1,
            spine: Spine::Left,
        },
        plastic: [0.; 3],
        clear: 0.,
        front: plain(FRONT),
        spine: plain(SPINE),
        spine_fit: 1.,
        back: plain(BACK),
        rims: [[0.; 3]; 3],
        paper: [0.; 3],
        inside: Inside::Disc {
            diameter: 0.6,
            black: false,
        },
        label: None,
        label_back: None,
        inside_plastic: [0.; 3],
    }
}

fn at(degrees: f32, pitch: f32) -> Pose {
    Pose {
        yaw: degrees.to_radians(),
        pitch,
    }
}

fn pixel(picture: &[u8], x: u32, y: u32) -> [u8; 4] {
    let start = ((y * VIEW.width + x) * 4) as usize;
    std::array::from_fn(|channel| picture[start + channel])
}

/// Which colour leads, leaving out how lit it is and what it mirrors.
fn side(pixel: [u8; 4]) -> Option<usize> {
    (0..3).find(|&channel| {
        (0..3).all(|other| other == channel || pixel[channel] > pixel[other].saturating_add(40))
    })
}

#[test]
fn shows_the_side_that_faces_the_eye() {
    for kind in [Kind::Keep, Kind::Jewel, Kind::Cardboard] {
        let case = case(kind);
        for (degrees, expected) in [(0., 0), (180., 1), (90., 2), (360., 0)] {
            let picture = draw(&case, at(degrees, 0.), 0., VIEW, Lens::default());
            let middle = pixel(&picture, 60, 60);
            assert_eq!(side(middle), Some(expected), "{kind:?} {degrees}");
            assert_eq!(middle[3], 255);
            assert_eq!(pixel(&picture, 2, 2), [0; 4], "{kind:?} {degrees}");
        }
    }
}

#[test]
fn has_the_spine_on_the_left_of_the_front() {
    let picture = draw(&case(Kind::Keep), at(35., 0.), 0., VIEW, Lens::default());
    let row: Vec<_> = (0..VIEW.width)
        .filter_map(|x| side(pixel(&picture, x, 60)))
        .collect();
    assert_eq!(row.first(), Some(&2));
    assert_eq!(row.last(), Some(&0));
}

/// No hole between two of its triangles, where the page would show through.
#[test]
fn is_whole() {
    for degrees in (0..360).step_by(15) {
        let picture = draw(
            &case(Kind::Keep),
            at(degrees as f32, 0.2),
            0.,
            VIEW,
            Lens::default(),
        );
        for y in 0..VIEW.height {
            let row: Vec<_> = (0..VIEW.width).map(|x| pixel(&picture, x, y)[3]).collect();
            let first = row.iter().position(|alpha| *alpha > 0);
            let last = row.iter().rposition(|alpha| *alpha > 0);
            if let (Some(first), Some(last)) = (first, last)
                && last > first + 4
            {
                // Along the top and the bottom, a whole row may be the soft edge.
                let inner = &row[first + 2..last - 1];
                let solid = inner.iter().filter(|alpha| **alpha > 0).count();
                assert_eq!(solid, inner.len(), "{degrees} {y}");
            }
        }
        assert_eq!(pixel(&picture, 60, 60)[3], 255);
    }
}

#[test]
fn prints_a_side_the_right_way_around() {
    let mut case = case(Kind::Cardboard);
    // Blue on the left of the front, green on the right; dark under both.
    case.front = Texture::from_pixels(2, 2, vec![FRONT, BACK, [0; 4], [0; 4]]);
    let picture = draw(&case, Pose::default(), 0., VIEW, Lens::default());
    assert_eq!(side(pixel(&picture, 40, 25)), Some(0));
    assert_eq!(side(pixel(&picture, 80, 25)), Some(1));
    assert_eq!(side(pixel(&picture, 40, 100)), None);
}

#[test]
fn has_plastic_around_the_paper() {
    let picture = draw(
        &case(Kind::Keep),
        Pose::default(),
        0.,
        VIEW,
        Lens::default(),
    );
    let column: Vec<_> = (0..VIEW.height)
        .map(|y| pixel(&picture, 60, y))
        .filter(|pixel| pixel[3] == 255)
        .collect();
    assert_eq!(side(column[0]), None);
    assert_eq!(side(column[column.len() / 2]), Some(0));
}

#[test]
fn stays_within_the_picture_however_it_is_turned() {
    let mut case = case(Kind::Cardboard);
    case.shape.width = 1.4;
    for step in 0..24 {
        let picture = draw(
            &case,
            at(step as f32 * 15., MAX_PITCH),
            0.,
            VIEW,
            Lens::default(),
        );
        for at in 0..120 {
            for (x, y) in [(at, 0), (at, 119), (0, at), (119, at)] {
                assert_eq!(pixel(&picture, x, y)[3], 0, "{step}");
            }
        }
    }
}

#[test]
fn comes_closer_to_where_it_is_told() {
    let lens = Lens {
        zoom: 4.,
        across: 1.,
        down: 0.,
    };
    // Past the edges of the picture on every side but the left, where the case ends.
    let picture = draw(&case(Kind::Keep), Pose::default(), 0., VIEW, lens);
    assert_eq!(side(pixel(&picture, 119, 60)), Some(0));
    assert_eq!(pixel(&picture, 119, 0)[3], 255);
    let far = Lens { across: 3., ..lens };
    let picture = draw(&case(Kind::Keep), Pose::default(), 0., VIEW, far);
    assert!(picture.iter().all(|part| *part == 0));
}

/// Seen from above, a box lying down shows its spine on its top, and its left is plain.
#[test]
fn prints_a_spine_on_the_top_of_a_box_lying_down() {
    let mut case = case(Kind::Cardboard);
    case.shape.width = 1.4;
    case.shape.depth = 0.24;
    case.shape.spine = Spine::Top;
    case.rims = [[90.; 3]; 3];
    let picture = draw(&case, at(0., MAX_PITCH), 0., VIEW, Lens::default());
    let column: Vec<_> = (0..VIEW.height)
        .map(|y| pixel(&picture, 60, y))
        .filter(|pixel| pixel[3] == 255)
        .collect();
    // The top is above the front on the picture.
    assert_eq!(side(column[column.len() / 6]), Some(2));
    let picture = draw(&case, at(90., 0.), 0., VIEW, Lens::default());
    assert_eq!(side(pixel(&picture, 60, 60)), None);
}

/// The print wears off along the edges of a box, and not in the middle of its sides.
#[test]
fn wears_the_edges_of_cardboard() {
    let mut case = case(Kind::Cardboard);
    case.front = plain([0, 0, 0, 255]);
    // A millimetre of a few pixels, as in the window.
    case.shape.edge = 0.03;
    let picture = draw(&case, Pose::default(), 0., VIEW, Lens::default());
    let row: Vec<_> = (0..VIEW.width)
        .map(|x| pixel(&picture, x, 60))
        .filter(|pixel| pixel[3] == 255)
        .collect();
    let middle = row[row.len() / 2];
    let edge = row[0].max(row[row.len() - 1]);
    assert!(edge[1] > middle[1] + 10, "{edge:?} {middle:?}");
}

#[test]
fn noise_stays_between_zero_and_one() {
    for step in 0..500 {
        let at = step as f32 * 0.37;
        let value = noise(Vec3(at, -at * 0.5, at * 1.3));
        assert!((0. ..=1.).contains(&value));
    }
    assert_eq!(noise(Vec3(1.5, 2.5, 3.5)), noise(Vec3(1.5, 2.5, 3.5)));
}

#[test]
fn the_first_motion_keeps_the_closed_case_and_its_art() {
    for system in ["PS1", "PS4", "NS", "MD", "XONE", "SNES"] {
        let game = sample(system);
        for yaw in [0., 38., 90., -75., 160.] {
            let pose = at(yaw, 0.2);
            let draw_at = |open| {
                frame(
                    &game,
                    pose,
                    open,
                    VIEW,
                    Lens::default(),
                    Inspection::default(),
                )
            };
            let closed = draw_at(0.);
            assert!(
                !closed
                    .hits
                    .pieces
                    .iter()
                    .flatten()
                    .any(|look| look.is_media()),
                "{system} {yaw}"
            );
            let first = draw_at(0.000001);
            let change: u64 = closed
                .pixels
                .iter()
                .zip(&first.pixels)
                .map(|(a, b)| u64::from(a.abs_diff(*b)))
                .sum();
            assert!(
                change < closed.pixels.len() as u64 / 10,
                "{system} {yaw} {change}"
            );
        }
    }
}

/// What an edge round in less than a few pixels mirrors is thinner than one: it must be as bright all
/// along it, not a row of dashes where the edge crosses from a row of the picture to the next.
#[test]
fn the_light_along_a_thin_edge_is_even() {
    let view = View {
        width: 900,
        height: 900,
    };
    let picture = draw(&case(Kind::Keep), at(-40., 0.3), 0., view, Lens::default());
    // Of each column, all the light of the top and of the edge under it, up to the black of the front.
    let light = |x: u32| -> f32 {
        let column = (0..view.height).map(|y| ((y * view.width + x) * 4) as usize);
        let edge = column.skip_while(|&at| picture[at + 3] < 255).take(18);
        edge.map(|at| f32::from(picture[at])).sum()
    };
    let lights: Vec<_> = (380..480).map(light).collect();
    let mean = lights.iter().sum::<f32>() / lights.len() as f32;
    let apart = lights
        .iter()
        .map(|light| (light - mean).abs())
        .fold(0., f32::max);
    assert!(apart < mean * 0.05, "{apart} {mean} {lights:?}");
}

#[test]
fn no_daylight_between_covers_throughout_the_turn() {
    for kind in [Kind::Keep, Kind::Jewel] {
        let case = case(kind);
        for step in 0..=100 {
            let open = step as f32 / 100.;
            for pose in [at(0., 0.), at(32., 0.21), at(-48., -0.17), at(166., 0.13)] {
                let picture = draw(&case, pose, open, VIEW, Lens::default());
                // Each row crossing both full-height hinges must stay connected.
                // A clear CD lid transmits light but never leaves a hole.
                for y in [51, 60, 69] {
                    let row: Vec<_> = (0..VIEW.width).map(|x| pixel(&picture, x, y)[3]).collect();
                    let first = row.iter().position(|&a| a > 0).unwrap();
                    let last = row.iter().rposition(|&a| a > 0).unwrap();
                    assert!(
                        !row[first..=last].contains(&0),
                        "{kind:?} {step} {pose:?} {y} {row:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn reads_the_whole_spine_once_from_back_to_front() {
    let mut case = case(Kind::Keep);
    case.spine = Texture::from_pixels(128, 1, (0..128).map(|u| [u * 2, 0, 0, 255]).collect());
    let shape = case.shape;
    let (flat, wrap) = (shape.depth / 2. - shape.fold, shape.wrap());
    for open in [0., 0.01, 0.4, 0.7, 1.] {
        let pieces = parts::assemble(&case, open);
        let strip = pieces.iter().find(|p| p.look == Look::Spine).unwrap();
        let pose = Pose {
            yaw: {
                let axis = strip.placed.way(Vec3(0., 0., 1.));
                axis.2.atan2(axis.0)
            },
            pitch: 0.,
        };
        let eye = Eye::new(
            0.5,
            0.5,
            0.,
            View {
                width: 1800,
                height: 1800,
            },
            Lens::default(),
        );
        let scene = Scene::new(&case, pose, open, &eye, &eye, &pieces);
        for u in 0..=100 {
            // As the paper goes: over the flat of the spine, and half of the way around each fold.
            let along = wrap * (u as f32 / 100. - 0.5) * 0.99;
            let turned = (along.abs() - flat).max(0.) / shape.fold;
            let (sin, cos) = turned.sin_cos();
            let facing = Vec3(-cos, 0., sin * along.signum());
            let deep = flat.min(along.abs()) + shape.fold * sin;
            let place = Vec3(shape.cut() - shape.fold * cos, 0., deep * along.signum());
            let eye = strip.placed.way(Vec3(-1., 0., 0.)) * DISTANCE;
            let ink = scene.shade(Look::Spine, place, facing, eye).colour[0];
            // The plastic is over its edges, and there is a part of a pixel of the front.
            assert!((ink - 2.54 * u as f32).abs() < 3., "{open} {u} {ink}");
        }
    }
}

fn sample(system: &str) -> Case {
    let (shape, inside) = super::super::case::sample(system);
    Case {
        system: system.into(),
        shape,
        inside,
        ..case(shape.kind)
    }
}

#[test]
fn discs_clear_the_tray_before_turning_even_edge_on() {
    for system in ["PS1", "DC", "PS2", "PS4", "GC", "PSP", "XONE"] {
        let game = sample(system);
        for (yaw, pitch) in [
            (77., 0.18),
            (-76., 0.18),
            (90., 0.),
            (-90., 0.),
            (36., -1.1),
            (125., 0.7),
        ] {
            // Check both directions, including putting back a disc that was flipped.
            for step in 0..=40 {
                let out = 1. - (step as f32 / 20. - 1.).abs();
                let rotation = if step <= 20 {
                    Rotation::identity()
                } else {
                    at(172., 0.6).rotation()
                };
                let pose = tray_pose(&game, at(yaw, pitch), 1., out);
                let turn = Turn::new(pose);
                let scene = compose(
                    &game,
                    pose,
                    1.,
                    VIEW,
                    Lens::default(),
                    Inspection { out, rotation },
                );
                let disc = scene
                    .parts
                    .iter()
                    .find(|part| part.look.is_media())
                    .unwrap();
                let normal = disc.placed.way(Vec3(0., 0., 1.));
                if out <= CLEAR_OF_CASE {
                    let tray = at(parts::media_yaw(&game, 1.).to_degrees(), 0.);
                    assert!(normal.dot(Turn::new(tray).apply(Vec3(0., 0., 1.))) > 0.9999);
                }
                if out < UNSEATED {
                    continue;
                }
                // Once lifted, first the tray plane, then the camera depth
                // separates every point of the disc from the entire case.
                let depth = |point: Vec3| {
                    if out < CLEAR_OF_CASE {
                        normal.dot(point)
                    } else {
                        turn.apply(point).2
                    }
                };
                let mut front = f32::NEG_INFINITY;
                let mut back = f32::INFINITY;
                for part in &scene.parts {
                    for &(point, _) in part.rings.iter().flatten() {
                        let z = depth(part.placed.point(point));
                        if part.look.is_media() {
                            back = back.min(z);
                        } else {
                            front = front.max(z);
                        }
                    }
                }
                assert!(
                    back > front,
                    "{system} {yaw} {pitch} {out} gap {}",
                    back - front
                );
            }
        }
    }
}

#[test]
fn picks_only_visible_media_in_the_displayed_frame() {
    let game = sample("PS4");
    let picture = |pose, open, out| {
        frame(
            &game,
            pose,
            open,
            VIEW,
            Lens::default(),
            Inspection {
                out,
                ..Inspection::default()
            },
        )
    };
    let closed = picture(Pose::default(), 0., 0.);
    assert!(!closed.hits.media_at(0.75, 0.5));
    let open = picture(Pose::default(), 1., 0.);
    assert!(open.hits.media_at(0.76, 0.38));
    assert!(!open.hits.media_at(0.24, 0.38));
    let behind = picture(at(180., 0.), 1., 0.);
    assert!(!behind.hits.pieces.contains(&Some(Look::Disc)));
    let held = picture(at(37., -0.3), 1., 1.);
    for (u, v) in [(-0.01, 0.3), (0.5, 0.5), (1., 0.5), (0., 0.)] {
        assert!(!held.hits.media_at(u, v));
    }
    assert!(held.hits.media_at(0.75, 0.5));
    // The box is still visible through the empty hole.
    assert!(held.hits.pieces[60 * 120 + 60].is_some());
    assert!(held.hits.pieces.contains(&Some(Look::Lid)));
}

#[test]
fn only_the_flap_in_the_direction_of_travel_opens() {
    for system in ["SNES", "NES", "N64", "GB"] {
        let mut game = sample(system);
        game.plastic = [120.; 3];
        game.rims = [game.plastic; 3];
        let exit = parts::slid(&game, 1.).unit();
        let eye = Eye::new(1., 0.5, 0., VIEW, Lens::default());
        let shade = |open, facing: Vec3| {
            let parts = parts::assemble(&game, open);
            let scene = Scene::new(&game, Pose::default(), open, &eye, &eye, &parts);
            let centre = Vec3(facing.0 * game.shape.width / 2., facing.1 / 2., 0.);
            let eye = facing * DISTANCE;
            scene.shade(Look::Sleeve, centre, facing, eye).colour[0]
        };
        let opposite = exit * -1.;
        for open in [0.1, 0.5, 1.] {
            assert_eq!(shade(open, opposite), shade(0., opposite), "{system}");
            assert!(shade(open, exit) < shade(0., exit), "{system}");
        }
    }
}

#[test]
fn cardboard_only_releases_the_exposed_end() {
    for system in ["NES", "SNES", "N64", "GB"] {
        let game = sample(system);
        let shot = frame(
            &game,
            Pose::default(),
            1.,
            VIEW,
            Lens::default(),
            Inspection::default(),
        );
        let layout = compose(
            &game,
            Pose::default(),
            1.,
            VIEW,
            Lens::default(),
            Inspection::default(),
        );
        let offset = parts::slid(&game, 1.);
        let hit = |along| {
            let (x, y, _) = layout.media_eye.project(offset * along);
            shot.hits
                .media_at(x / VIEW.width as f32, y / VIEW.height as f32)
        };
        assert!(hit(0.5), "{system}");
        assert!(!hit(0.1), "{system}");
    }
}

#[test]
fn centres_and_fits_the_held_piece_in_landscape_and_portrait() {
    for system in [
        "PS4", "PS2", "PS1", "NS", "NS2", "MD", "N64", "SNES", "PSP", "GC", "DS", "3DS", "PSVITA",
        "GB", "GBC", "GBA", "NES", "XONE", "XSX", "XBOX", "X360", "PS3", "PS5", "WII", "WIIU",
        "DC", "SAT", "PC",
    ] {
        let game = sample(system);
        let pose = at(43., -0.35);
        for view in [
            View {
                width: 900,
                height: 500,
            },
            View {
                width: 450,
                height: 800,
            },
        ] {
            for tilt in [0., 0.8, 1.57, 2.7, 3.5] {
                let rotation = at(tilt * 60., tilt)
                    .rotation()
                    .then(&Rotation::around_z(euclid::Angle::radians(tilt)));
                let layout = compose(
                    &game,
                    pose,
                    1.,
                    view,
                    Lens::default(),
                    Inspection { out: 1., rotation },
                );
                let part = layout
                    .parts
                    .iter()
                    .find(|part| part.look.is_media())
                    .unwrap();
                let project = |p| {
                    layout
                        .media_eye
                        .project(Turn::new(pose).apply(part.placed.point(p)))
                };
                let (x, y, _) = project(Vec3(0., 0., 0.));
                assert!(
                    (x - view.width as f32 / 2.).abs() < 0.01
                        && (y - view.height as f32 / 2.).abs() < 0.01
                );
                let media = layout.parts.iter().filter(|p| p.look.is_media());
                for piece in media {
                    assert_eq!(piece.placed, part.placed, "{system}");
                    for &(point, _) in piece.rings.iter().flatten() {
                        let (x, y, _) = project(point);
                        assert!(
                            (1. ..view.width as f32 - 1.).contains(&x)
                                && (1. ..view.height as f32 - 1.).contains(&y),
                            "{system} {x} {y}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn disc_and_hub_share_the_tray_axis_throughout_opening() {
    for system in [
        "GC", "PS2", "PS1", "PS3", "PS4", "PS5", "XONE", "XBOX", "X360", "XSX", "SAT", "DC", "WII",
        "WIIU", "PC",
    ] {
        let game = sample(system);
        let mm = game.shape.edge
            / if game.shape.kind == Kind::Jewel {
                0.5
            } else {
                1.1
            };
        let (x, y) = parts::seat(&game);
        if game.shape.kind == Kind::Keep {
            assert_eq!(x, 0., "{system}");
        }
        if system == "GC" {
            assert!((y / mm + 17.).abs() < 0.01);
            let (diameter, _, depth) = parts::inside_size(&game);
            assert!((diameter / mm - 80.).abs() < 0.01 && (depth / mm - 1.2).abs() < 0.01);
        }
        for opening in [0.01, 0.25, 0.5, 0.75, 1.] {
            let pieces = parts::assemble(&game, opening);
            let disc = pieces.iter().find(|p| p.look == Look::Disc).unwrap();
            let axis = disc.placed.way(Vec3(0., 0., 1.));
            let panel = if system == "XONE" {
                Look::Lid
            } else {
                Look::Base
            };
            let tray = pieces.iter().find(|p| p.look == panel).unwrap();
            let offset = disc.placed.shift - tray.placed.point(Vec3(x, y, 0.));
            let lateral = offset - axis * offset.dot(axis);
            assert!(lateral.dot(lateral) < 1e-10, "{system} {opening}");
            for tooth in pieces.iter().filter(|p| p.look == Look::Tooth) {
                assert_eq!(tooth.placed, tray.placed);
                for &(point, _) in tooth.rings.iter().flatten() {
                    let radius = (point.0 - x).hypot(point.1 - y) / mm;
                    assert!(radius < 7.51, "{system} {radius}");
                }
            }
        }
    }
}

#[test]
fn keep_cases_have_enough_space_between_the_panels_for_the_entire_shell() {
    for system in ["MD", "PSVITA", "DS", "3DS", "NS", "NS2", "PSP"] {
        let case = sample(system);
        let pieces = parts::assemble(&case, 1.);
        let base = pieces.iter().find(|part| part.look == Look::Base).unwrap();
        let floor = parts::tray(&case.shape);
        for piece in pieces.iter().filter(|p| p.look.is_media()) {
            for &(point, _) in piece.rings.iter().flatten() {
                let Vec3(x, y, z) = piece.placed.point(point) - base.placed.shift;
                assert!(
                    z > floor
                        && z < -floor
                        && x.abs() < case.shape.width / 2. - case.shape.lip
                        && y.abs() < 0.48,
                    "{system} {x} {y} {z}"
                );
            }
        }
    }
}

#[test]
fn connector_boards_are_recessed_visible_and_pickable() {
    for system in [
        "NES", "SNES", "MD", "GB", "GBC", "GBA", "N64", "NS", "NS2", "DS", "3DS", "PSVITA",
    ] {
        let game = sample(system);
        let portable = matches!(system, "NS" | "NS2" | "DS" | "3DS" | "PSVITA");
        let rotation = if portable {
            at(180., 0.)
        } else {
            at(0., -1.23)
        };
        let shot = |rotation: Pose| {
            frame(
                &game,
                at(15., 0.11),
                1.,
                VIEW,
                Lens::default(),
                Inspection {
                    out: 1.,
                    rotation: rotation.rotation(),
                },
            )
        };
        let front = shot(at(0., 0.));
        assert!(!front.hits.pieces.contains(&Some(Look::Board)), "{system}");
        let tilted = shot(rotation);
        let board = tilted
            .hits
            .pieces
            .iter()
            .position(|p| *p == Some(Look::Board))
            .unwrap_or_else(|| panic!("{system}"));
        let x = (board % VIEW.width as usize) as f32;
        let y = (board / VIEW.width as usize) as f32;
        assert!(
            tilted.hits.media_at(
                (x + 0.5) / VIEW.width as f32,
                (y + 0.5) / VIEW.height as f32
            ),
            "{system}"
        );
    }
}

#[test]
fn vita_notch_and_3ds_tab_are_part_of_the_silhouette() {
    let held = |system| {
        frame(
            &sample(system),
            at(0., 0.),
            1.,
            VIEW,
            Lens::default(),
            Inspection {
                out: 1.,
                rotation: Rotation::identity(),
            },
        )
    };
    let vita = held("PSVITA");
    let across = |y| {
        (0..VIEW.width)
            .filter(|x| vita.hits.media_at(*x as f32 / VIEW.width as f32, y))
            .count()
    };
    assert!(across(0.575) < across(0.46));
    assert!(across(0.94) < across(0.78));
    let three = held("3DS");
    assert!(three.hits.media_at(0.93, 0.12));
    assert!(!three.hits.media_at(0.93, 0.43));
}

#[test]
fn turns_a_card_over_without_reversing_its_print() {
    let mut game = sample("NS");
    game.label = Some(plain(FRONT));
    game.label_back = Some(Texture::from_pixels(2, 2, vec![BACK, SPINE, BACK, SPINE]));
    let shot = |angle| {
        frame(
            &game,
            at(28., 0.2),
            1.,
            VIEW,
            Lens::default(),
            Inspection {
                out: 1.,
                rotation: at(angle, 0.).rotation(),
            },
        )
    };
    let front = shot(0.);
    assert!(front.hits.media_at(0.5, 0.5));
    assert_eq!(side(pixel(&front.pixels, 60, 60)), Some(0));
    let back = shot(180.);
    // Read the unbroken plastic above the Switch connector windows.
    assert_eq!(side(pixel(&back.pixels, 42, 39)), Some(1));
    assert_eq!(side(pixel(&back.pixels, 78, 39)), Some(2));
}

#[test]
fn opens_to_show_its_inside() {
    for kind in [Kind::Keep, Kind::Jewel] {
        let mut case = case(kind);
        case.plastic = [0., 0., 160.];
        case.paper = [0., 0., 160.];
        let picture = draw(&case, Pose::default(), 1., VIEW, Lens::default());
        let row: Vec<_> = (0..VIEW.width)
            .map(|x| pixel(&picture, x, 60))
            .filter(|pixel| pixel[3] == 255)
            .collect();
        // Both halves side by side, and no more of the front, which faces away.
        assert!(row.len() > 80, "{kind:?} {}", row.len());
        assert!(row.iter().all(|pixel| side(*pixel) != Some(0)), "{kind:?}");
        assert_eq!(side(row[row.len() / 4]), Some(2), "{kind:?}");
    }
}

#[test]
fn stays_within_the_picture_however_open_and_turned() {
    for kind in [Kind::Keep, Kind::Jewel, Kind::Cardboard] {
        let case = case(kind);
        for open in [0.3, 0.7, 1.] {
            for step in 0..12 {
                let pose = at(step as f32 * 30., MAX_PITCH * (step % 3) as f32 / 2.);
                let picture = draw(&case, pose, open, VIEW, Lens::default());
                for at in 0..120 {
                    for (x, y) in [(at, 0), (at, 119), (0, at), (119, at)] {
                        assert_eq!(pixel(&picture, x, y)[3], 0, "{kind:?} {open} {step}");
                    }
                }
            }
        }
    }
}

/// Out of a box of cardboard, what came in it shows above it.
#[test]
fn slides_what_came_in_out_of_a_box_of_cardboard() {
    let mut case = case(Kind::Cardboard);
    case.inside = Inside::Card {
        width: 0.5,
        height: 0.6,
        depth: 0.05,
        plastic: 0,
    };
    case.inside_plastic = [0., 160., 0.];
    let top = |picture: &[u8]| (0..VIEW.height).find(|&y| pixel(picture, 60, y)[3] > 0);
    let closed = draw(&case, Pose::default(), 0., VIEW, Lens::default());
    let open = draw(&case, Pose::default(), 1., VIEW, Lens::default());
    let (closed_top, open_top) = (top(&closed).unwrap(), top(&open).unwrap());
    assert_eq!(side(pixel(&closed, 60, closed_top + 2)), Some(0));
    assert_eq!(side(pixel(&open, 60, open_top + 2)), Some(1));
}

/// The tracks of a disc spread the light into colours that change as it turns, and only where
/// it has them.
#[test]
fn mirrors_a_rainbow_that_turns_with_the_disc() {
    let case = case(Kind::Keep);
    let view = View {
        width: 100,
        height: 100,
    };
    let colour_at = |yaw: f32, tracks: bool| {
        let pose = Pose { yaw, pitch: 0.2 };
        let eye = Eye::new(0.5, 0.5, pose.pitch, view, Lens::default());
        let scene = Scene::new(&case, pose, 0., &eye, &eye, &[]);
        let facing = Vec3(0., 0., 1.);
        let matter = Matter {
            tracks: tracks.then_some((Vec3(0., 1., 0.), 1.)),
            ..Matter::of([60.; 3], 1., facing)
        };
        scene.lit(&matter, Vec3(0.1, 0., 0.), &scene.sight(&Placed::STILL))
    };
    let plain = colour_at(0.3, false);
    let (one, other) = (colour_at(0.3, true), colour_at(-0.6, true));
    let spread = |colour: [f32; 3]| {
        colour.iter().fold(0., |most: f32, part| most.max(*part))
            - colour
                .iter()
                .fold(f32::MAX, |least: f32, part| least.min(*part))
    };
    assert!(spread(plain) < 1., "{plain:?}");
    assert!(spread(one) > 10., "{one:?}");
    let apart: f32 = (0..3).map(|i| (one[i] - other[i]).abs()).sum();
    assert!(apart > 10., "{one:?} {other:?}");
}

#[test]
fn spreads_the_colours_in_order() {
    let [b, _, r] = spectrum(0.);
    assert!(r > 0.99 && b < 0.6);
    let [b, _, r] = spectrum(0.66);
    assert!(b > 0.99 && r < 0.6);
    let (once, again) = (spectrum(0.25), spectrum(1.25));
    assert!((0..3).all(|i| (once[i] - again[i]).abs() < 1e-5));
}

#[test]
fn winds_to_the_same_pose() {
    let wound = |yaw| Pose { yaw, pitch: 0. }.wound().yaw;
    assert!((wound(TAU + 0.5) - 0.5).abs() < 1e-5);
    assert!((wound(-TAU - 0.5) + 0.5).abs() < 1e-5);
    assert_eq!(wound(0.5), 0.5);
}
