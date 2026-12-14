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
    let original = game::clouds::SUPPORT.replace([[0.; 4], [1.; 4], [0.; 4], [1.; 4], [0.; 4]]);
    court.draw(device, queue, &target, size, &mirrored);
    let full = save("gallery-full");
    game::clouds::SUPPORT.set(original);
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
