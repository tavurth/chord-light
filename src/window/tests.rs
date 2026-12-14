//! Exercise the same sRGB presentation shaders on a headless device.
use super::{super::gpu::Timer, *};

#[test]
#[ignore = "requires a GPU"]
fn viewer_frames() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    std::fs::create_dir_all(&out).unwrap();
    let timer = Timer::new().unwrap();
    let (device, queue) = (&timer.device, &timer.queue);
    let size = 768u32;
    let format = TextureFormat::Rgba8UnormSrgb;
    let extent = Extent3d { width: size, height: size, depth_or_array_layers: 1 };
    let texture = device.create_texture(&TextureDescriptor {
        label: None,
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::COPY_SRC | TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target = texture.create_view(&Default::default());
    let buffer = device.create_buffer(&BufferDescriptor {
        label: None,
        size: 4 * u64::from(size).pow(2),
        usage: BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let save = |name: &str| {
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size * 4), rows_per_image: None },
            },
            extent,
        );
        queue.submit([encoder.finish()]);
        let rgba = timer.read::<[u8; 4]>(&buffer);
        let rgb: Vec<_> = rgba.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect();
        assert!(rgb.iter().any(|&c| c > 96));
        crate::benchmarks::write_png(&out.join(format!("viewer-{name}.png")), size, size, &rgb).unwrap();
        rgba
    };
    let court = game::Court::new(device, queue, format);
    let mut game = game::Game::default();
    court.draw(device, queue, &target, size, &game);
    let opening = save("game");
    court.draw_shadow_control(device, queue, &target, size, &game, false);
    let unshadowed = save("no-ball-shadows");
    let changed = opening.iter().zip(&unshadowed).filter(|(a, b)| a != b).count();
    println!("Moving-light shadows changed {changed} pixels");
    assert!(changed > 0);
    court.draw_shadow_control(device, queue, &target, size, &game, true);
    assert!(opening == save("all-blockers"));
    let mut crowded = game::Game::with_balls(256);
    crowded.kick();
    for _ in 0..5 {
        crowded.advance(0.1);
    }
    court.draw(device, queue, &target, size, &crowded);
    let moving_shadows = save("moving-shadows");
    court.draw_shadow_control(device, queue, &target, size, &crowded, true);
    assert!(moving_shadows == save("moving-all-blockers"));
    let mut walk = game::Game::with_balls(3);
    walk.key(KeyCode::KeyD, true);
    for _ in 0..7 {
        walk.advance(0.1);
    }
    walk.release();
    walk.key(KeyCode::KeyW, true);
    for _ in 0..19 {
        walk.advance(0.1);
    }
    court.draw(device, queue, &target, size, &walk);
    assert!(opening != save("cloud-inside"));
    for _ in 0..6 {
        walk.advance(0.1);
    }
    court.draw(device, queue, &target, size, &walk);
    assert!(opening != save("cloud-beyond"));
    let mut moving = game::Game::default();
    for _ in 0..30 {
        moving.advance(0.1);
    }
    court.draw(device, queue, &target, size, &moving);
    assert!(opening != save("lights"), "the lights should move with the clock");
    // The published comparison always uses the original 24-ball scene.
    let mut mirrored = game::Game::with_balls(24);
    mirrored.key(KeyCode::KeyM, true);
    court.draw(device, queue, &target, size, &mirrored);
    assert_ne!(opening, save("mirrored-court"));
    mirrored.key(KeyCode::KeyM, true);
    mirrored.look((std::f64::consts::PI / 0.0025, -60.));
    court.draw(device, queue, &target, size, &mirrored);
    let door = save("door");
    mirrored.key(KeyCode::KeyW, true);
    for _ in 0..12 {
        mirrored.advance(0.1);
    }
    court.draw(device, queue, &target, size, &mirrored);
    let six = save("mirrors");
    assert_ne!(door, six);
    mirrored.panel.open = true;
    mirrored.cursor(560., 540., size);
    mirrored.click(true);
    mirrored.click(false);
    mirrored.panel.open = false;
    court.draw(device, queue, &target, size, &mirrored);
    let deep = save("mirrors-64");
    assert!(deep != six, "changing the bounce limit should change reflections");
    mirrored.key(KeyCode::KeyJ, true);
    court.draw(device, queue, &target, size, &mirrored);
    let painted = save("painted");
    mirrored.key(KeyCode::KeyV, true);
    court.draw(device, queue, &target, size, &mirrored);
    let painted_roman = save("painted-roman");
    assert_ne!(painted, painted_roman);
    mirrored.key(KeyCode::KeyT, true);
    court.draw(device, queue, &target, size, &mirrored);
    assert_ne!(painted_roman, save("roman"));
    mirrored.key(KeyCode::KeyT, true);
    mirrored.key(KeyCode::KeyV, true);
    court.draw(device, queue, &target, size, &mirrored);
    assert_ne!(painted, save("painted-bust"));
    mirrored.key(KeyCode::KeyT, true);
    court.draw(device, queue, &target, size, &mirrored);
    let bust = save("bust");
    mirrored.key(KeyCode::KeyV, true);
    court.draw(device, queue, &target, size, &mirrored);
    let gallery = save("gallery");
    // Compare the occupied bounds with a full-box march, using the
    // same shader for both to isolate coverage from compiler rounding.
    court.draw_full_volume(device, queue, &target, size, &mirrored);
    let full = save("gallery-full");
    assert!(gallery == full, "bounds skipped a nonempty sample");
    assert_ne!(bust, gallery);
    assert_ne!(painted, gallery);
    assert_ne!(six, gallery);
    mirrored.key(KeyCode::KeyW, true);
    for _ in 0..7 {
        mirrored.advance(0.1);
    }
    mirrored.release();
    mirrored.look((-525., 0.));
    court.draw(device, queue, &target, size, &mirrored);
    assert_ne!(gallery, save("glass-rabbit"));
    game.kick();
    game.advance(0.1);
    court.draw(device, queue, &target, size, &game);
    assert_ne!(opening, save("kick"));
    game.look((470., -125.));
    court.draw(device, queue, &target, size, &game);
    assert_ne!(opening, save("look"));
    game.panel.open = true;
    game.cursor(560., 634., size);
    game.click(true);
    game.click(false);
    court.draw(device, queue, &target, size, &game);
    let menu = save("slider");
    game.cursor(292., 698., size);
    game.click(true);
    court.draw(device, queue, &target, size, &game);
    assert_ne!(menu, save("shuffle"));
    // Two disconnected sheets, one voxel thick, straddle band edges.
    // Include corners, byte boundaries and a completely empty band.
    let side = game::gallery::SIZE;
    let mut packed = vec![0u8; side.pow(3) / 8];
    for z in 0..side {
        for y in 0..side {
            for x in 0..side {
                if (x == z && y < side / 2) || (z == side - 1 && y >= 3 * side / 4) {
                    let i = x + side * (y + side * z);
                    packed[i / 8] |= 1 << (i % 8);
                    for v in [0.15, 0.01, 0.02, 0.6] {
                        packed.extend(half::f16::from_f32(v).to_le_bytes());
                    }
                }
            }
        }
    }
    let sheets = game::Court::with_volume(device, queue, format, &packed);
    let pose = game::Game::default();
    sheets.draw(device, queue, &target, size, &pose);
    let clipped = save("sheets");
    sheets.draw_full_volume(device, queue, &target, size, &pose);
    assert!(clipped == save("sheets-full"));
    assert!(clipped != opening);
    // Loading another volume must leave the first one's bounds intact.
    court.draw(device, queue, &target, size, &pose);
    assert!(opening == save("game-revisited"));
    // Replace the packaged scans after the bounds cache has been used.
    // Exercise displaced, disconnected and thin surfaces near cube edges.
    use game::gallery::{self, BYTES, SIZE};
    let mut fields = vec![255; gallery::MODELS * BYTES];
    for (i, texel) in fields.iter_mut().enumerate() {
        let p = glam::Vec3::new((i % SIZE) as f32, (i / SIZE % SIZE) as f32, (i / SIZE / SIZE % SIZE) as f32) - 63.5;
        let distance = match i / BYTES {
            0 => (p.abs() - glam::Vec3::new(53., 29., 48.)).max_element(),
            1 => (p - glam::Vec3::splat(40.)).length().min((p + glam::Vec3::splat(40.)).length()) - 19.,
            _ => (p.abs() - glam::Vec3::new(2., 58., 45.)).max_element(),
        };
        *texel = (127.5 + distance * 8.).round() as u8;
    }
    let original = gallery::replace_fields(fields);
    let custom = game::Court::new(device, queue, format);
    let mut test = game::Game::with_balls(3);
    test.key(KeyCode::KeyJ, true);
    let mut last = None;
    for id in 0..gallery::MODELS {
        custom.draw(device, queue, &target, size, &test);
        let accelerated = save(&format!("generated-{id}"));
        custom.draw_shadow_control(device, queue, &target, size, &test, true);
        assert!(accelerated == save(&format!("generated-{id}-full")), "generated field {id}");
        assert!(last.as_ref() != Some(&accelerated));
        last = Some(accelerated);
        test.key(KeyCode::KeyV, true);
    }
    gallery::replace_fields(original);
    let pipeline = screen::pipeline(device, format, include_str!("still.wgsl"));
    let mut image = still::Still::new(device, &pipeline, size);
    let scenes = scenes::load(None, 32).unwrap();
    for scene in &scenes {
        let gpu = Preview::new(device, queue, &scene.triangles, &scene.field, &scene.bench.field, size, format);
        gpu.draw(device, queue, &target, 0.);
        save(&scene.name);
    }
    for mode in [Mode::Cpu, Mode::Reference] {
        let job = worker::Job::start(scenes[0].clone(), mode, 0., size as usize, 0, false);
        let mut expected = Vec::new();
        for band in job.receiver.iter() {
            if band.samples == 32 {
                expected.extend_from_slice(&band.pixels);
            }
            image.update(queue, band, 32);
        }
        assert_eq!(image.finished, size as usize);
        image.draw(device, queue, &pipeline, &target);
        let result = save(&format!("{mode:?}"));
        assert_eq!(expected.len(), result.len());
        for (p, q) in expected.iter().zip(result) {
            assert!(p.iter().zip(q).all(|(a, b)| a.abs_diff(b) <= 1));
        }
    }
}
