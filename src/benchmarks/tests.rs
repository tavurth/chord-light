use crate::reference::cornell as reference;
use crate::scene::cornell::{camera, Room, Surface};
use glam::{Vec2, Vec3};
use std::path::Path;

#[test]
fn opening_and_emitter_are_bounded() {
    let room = Room::default();
    let p = Vec3::new(0., 1.5, 0.);
    assert!(room.trace(p, Vec3::Z).is_none());
    let (eye, outside) = camera(Vec2::ZERO);
    assert!(room.trace(eye, outside).is_none());
    let hit = room.trace(p, Vec3::Y).unwrap();
    assert!(matches!(hit.surface, Surface::Emitter));
    assert_eq!(hit.distance, 0.5);
    assert_eq!(hit.normal, Vec3::NEG_Y);
    let side = p + Vec3::X * (room.light_half.x + 0.01);
    assert!(matches!(room.trace(side, Vec3::Y).unwrap().surface, Surface::Diffuse(_)));
}

#[test]
fn mirror_reflects_the_ceiling_light() {
    let room = Room::default();
    let lamp = room.light_point(Vec2::splat(0.5));
    let dir = (room.sphere - lamp).normalize();
    let p = lamp + dir * 0.1;
    let hit = room.trace(p, dir).unwrap();
    assert!(matches!(hit.surface, Surface::Mirror(_)));
    let reflected = dir.reflect(hit.normal);
    let q = p + dir * hit.distance + hit.normal * 0.00001;
    assert!(matches!(room.trace(q, reflected).unwrap().surface, Surface::Emitter));
}

#[test]
fn rotated_block_occludes_only_beyond_its_face() {
    let room = Room::default();
    let block = &room.blocks[0];
    let n = block.rotation * Vec3::Z;
    let p = block.centre + n * (block.half.z + 0.1);
    assert!(room.contents(p, -n, 0.09).is_none());
    let hit = room.contents(p, -n, 0.11).unwrap();
    assert!((hit.distance - 0.1).abs() < 1e-5);
    assert!((hit.normal - n).length() < 1e-5);
}

#[test]
fn ceiling_receives_only_bounced_light_and_picks_up_both_wall_colours() {
    let room = Room::default();
    let image = reference::render(&room, 48, 128);
    let mut sides = [Vec3::ZERO; 2];
    for y in 3..7 {
        for x in 8..14 {
            for (index, column) in [x, 47 - x].into_iter().enumerate() {
                let pixel = image[y * 48 + column];
                assert_eq!(pixel.direct, Vec3::ZERO);
                sides[index] += pixel.indirect;
            }
        }
    }
    assert!(sides[0].x > sides[0].y && sides[1].y > sides[1].x, "{sides:?}");
}

#[test]
fn linear_light_scales_with_the_emitter() {
    let mut room = Room::default();
    let a = reference::render(&room, 16, 16);
    room.emission *= 2.;
    let b = reference::render(&room, 16, 16);
    for (p, q) in a.iter().zip(b) {
        assert_eq!(p.direct * 2., q.direct);
        assert_eq!(p.indirect * 2., q.indirect);
    }
}

#[test]
#[ignore = "writes the full reference pair for visual review"]
fn render_reference() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    super::render(&out, 768, 2048).unwrap();
}

#[test]
fn inherited_visibility_matches_individual_segments() {
    use crate::cpu::{field::Directory, shadow};
    let mut room = Room::default();
    for pose in 0..3 {
        if pose == 1 {
            room.light_centre = Vec2::new(0.38, -0.22);
        }
        if pose == 2 {
            room.blocks[1].centre += Vec3::new(0.17, 0., -0.03);
        }
        let grid = Directory::build(&room, 64);
        let lamp = shadow::panel(&room);
        let (masks, stats) = shadow::build(&room, &lamp, &grid.positions);
        let mut count = 0;
        for (&p, mask) in grid.positions.iter().zip(masks) {
            if room.in_solid(p) {
                assert_eq!(mask, 0);
                continue;
            }
            for (j, &q) in lamp.iter().enumerate() {
                let d = q - p;
                let clear = room.contents(p, d / d.length(), d.length()).is_none();
                assert_eq!((mask >> j) & 1 != 0, clear, "pose {pose}, {p:?} to {q:?}");
                count += 1;
            }
        }
        assert!(stats.settled > 0 && stats.rays > 0);
        assert_eq!(stats.settled + stats.rays, count);
    }
}

#[test]
fn relighting_and_moving_geometry_match_fresh_bakes() {
    use crate::cpu::transport::Field;
    let mut room = Room::default();
    let mut field = Field::bake(room, 16, 64);
    let original = field.values.clone();
    let (eye, dir) = camera(Vec2::new(0.65, 0.34));
    let lit = field.radiance(eye, dir);
    assert!(lit.min_element() > 0.);
    room.emission *= 2.;
    field.update(room);
    assert_eq!(field.values, original);
    assert_eq!(field.radiance(eye, dir), 2. * lit);
    room.light_centre = Vec2::new(-0.3, 0.15);
    field.update(room);
    assert_ne!(field.values, original);
    let fresh = Field::bake(room, 16, 64);
    assert_eq!(field.values, fresh.values);
    assert_eq!(field.reflected, fresh.reflected);
    room.blocks[1].centre.x += 0.1;
    field.update(room);
    let moved = Field::bake(room, 16, 64);
    assert_ne!(field.values, fresh.values);
    assert_eq!(field.values, moved.values);
    assert_eq!(field.reflected, moved.reflected);
}

#[test]
fn surface_addresses_keep_their_own_faces() {
    let room = Room::default();
    let grid = crate::cpu::field::Directory::build(&room, 32);
    for (i, &p) in grid.positions.iter().enumerate() {
        let face = grid.face(i);
        assert_eq!(face.nearest(p), i);
        if room.in_solid(p) {
            continue;
        }
        let h = room.trace(p, -face.n).unwrap();
        assert_eq!(grid.hit(&room, h).start, face.start);
        let a = face.address(p);
        for j in [a.base, a.base + 1, a.base + a.stride, a.base + a.stride + 1] {
            assert_eq!(grid.tags[j], grid.tags[i]);
        }
    }
}

#[test]
fn camera_tiles_preserve_the_closest_surface() {
    use crate::scene::cornell::{camera, Room};
    use glam::Vec2;
    let mut scene = Room::default();
    for x in [-0.47, 0.12] {
        scene.blocks[1].centre.x = x;
        let side = 137;
        let tiles = scene.tiles(side);
        for y in 0..side {
            for x in 0..side {
                let mask = tiles.mask(x, y);
                for offset in [0.001, 0.999] {
                    let (eye, d) = camera((Vec2::new(x as f32, y as f32) + offset) / side as f32);
                    let nearest = |mask| scene.trace_masked(eye, d, mask).map(|h| (h.object, h.normal, h.distance));
                    assert_eq!(nearest(mask), nearest(u32::MAX));
                }
            }
        }
    }
}
