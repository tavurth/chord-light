use super::*;

#[test]
fn players_can_cross_cloud_centres() {
    for cloud in &clouds::CLOUDS {
        let mut game = Game::with_balls(3);
        let z = cloud.centre.z;
        game.player.eye.x = cloud.centre.x;
        game.player.eye.z = z - cloud.size * 0.5;
        game.key(KeyCode::KeyS, true);
        for _ in 0..120 {
            game.step();
            if game.player.eye.z >= z + 0.5 * cloud.size {
                break;
            }
        }
        assert!(game.player.eye.z >= z + 0.5 * cloud.size, "blocked at {:?}", cloud.centre);
    }
}

#[test]
fn kick_goal_and_reset() {
    let mut game = Game::default();
    game.key(KeyCode::Space, true);
    assert!(game.balls[0].v.y > 0.);
    for _ in 0..120 {
        game.advance(STEP);
    }
    assert_eq!(game.score(), 1);
    game.key(KeyCode::KeyR, true);
    assert_eq!(game.score(), 0);
    game.key(KeyCode::KeyD, true);
    for _ in 0..240 {
        game.advance(STEP);
    }
    assert!((game.player.eye.x - (BOUNDS.x - Player::RADIUS)).abs() < 0.001);
}

#[test]
fn crowded_layouts_leave_the_opening_shot_clear() {
    let mut game = Game::with_balls(arena::MAX);
    for _ in 0..4 {
        game.kick();
        for _ in 0..120 {
            game.advance(STEP);
        }
        assert_eq!(game.score(), 1);
        game.key(KeyCode::KeyN, true);
    }
}

#[test]
fn balls_bounce_off_rails_and_transfer_momentum() {
    let mut g = Game::default();
    let r = g.balls[0].radius;
    g.balls[0].p = Vec3::new(4., r, r - BOUNDS.z);
    g.balls[0].v = Vec3::NEG_Z;
    g.step();
    assert!(g.balls[0].v.z > 0.);
    assert_eq!(g.score(), 0);
    let mut a = Ball::new(0., 0., 0.07, Finish::Gold);
    let mut b = Ball::new(0.13, 0., 0.07, Finish::Gold);
    a.v = Vec3::X;
    a.collide(&mut b);
    assert!(b.v.x > 0.8);
    assert!((a.v.x + b.v.x - 1.).abs() < 0.001);
}

#[test]
fn movement_follows_yaw_and_input_releases() {
    let mut game = Game::default();
    game.look((std::f64::consts::FRAC_PI_2 / 0.0025, -1e5));
    assert!(game.player.forward().y < 1.);
    assert_eq!(game.target(), None);
    game.key(KeyCode::KeyW, true);
    game.advance(0.1);
    assert!(game.player.eye.x > 0.1);
    let pos = game.player.eye;
    game.release();
    game.advance(0.1);
    assert_eq!(game.player.eye, pos);
}

#[test]
fn kick_keeps_the_rest_of_the_court_in_bounds() {
    let mut game = Game::default();
    game.kick();
    for _ in 0..600 {
        game.step();
        for b in game.balls.iter().filter(|b| b.radius > 0.) {
            assert!(b.p.y >= b.radius && inside_room(b));
        }
    }
}

#[test]
fn slider_respects_scale_targets_and_drag_release() {
    let mut g = Game::default();
    g.panel.open = true;
    g.cursor(416., 1268., 1536);
    g.click(true);
    assert_eq!(g.balls.len(), arena::MIN);
    assert!(g.balls.iter().all(|b| matches!(b.finish, Finish::Gold)));
    g.cursor(1490., 1330., 1536);
    assert_eq!(g.balls.len(), arena::MAX);
    g.click(false);
    g.cursor(416., 1268., 1536);
    assert_eq!(g.balls.len(), arena::MAX);
    let original = g.balls[4].p;
    g.key(KeyCode::KeyN, true);
    assert_ne!(g.balls[4].p, original);
    for (i, b) in g.balls.iter().enumerate() {
        assert!(inside_room(b));
        for other in &g.balls[..i] {
            assert!(other.p.distance(b.p) >= other.radius + b.radius);
        }
    }
    let shuffled = g.balls[4].p;
    g.key(KeyCode::KeyR, true);
    assert_eq!(g.balls[4].p, shuffled);
    assert_eq!(g.balls.len(), arena::MAX);
}

fn inside_room(b: &Ball) -> bool {
    let offset = ((b.p.z + BOUNDS.z) / (2. * BOUNDS.z)).floor().clamp(0., 2.) * 2. * BOUNDS.z;
    (b.p - Vec3::Z * offset).abs().cmple(BOUNDS - Vec3::splat(b.radius)).all()
}

#[test]
fn mirror_room_door_passes_players_and_balls_but_the_wall_stops_both() {
    for (x, pass) in [(0., true), (GOAL + 0.2, false)] {
        let mut game = Game::default();
        game.player.eye.x = x;
        game.key(KeyCode::KeyS, true);
        for _ in 0..120 {
            game.step();
        }
        assert_eq!(game.player.eye.z > BOUNDS.z, pass);
        let mut b = Ball::new(x, BOUNDS.z - 0.5, 0.42, Finish::Gold);
        b.v = Vec3::Z * 8.;
        for _ in 0..30 {
            let z = b.p.z;
            b.integrate(STEP);
            b.contain(BOUNDS, STEP, z, &gallery::STATUES);
        }
        assert_eq!(b.p.z > BOUNDS.z, pass);
        assert_eq!(b.v.z > 0., pass);
    }
}

#[test]
fn empty_and_corner_fields_have_conservative_bounds() {
    let n = gallery::SIZE;
    let mut field = vec![255; gallery::BYTES];
    let empty = gallery::Bounds::scan(&field);
    assert!(empty.radius < 0.02);
    for i in [0, n - 1, gallery::BYTES - 1] {
        field[i] = 129;
    }
    let bounds = gallery::Bounds::scan(&field);
    assert!(bounds.radius > 3f32.sqrt() * 0.5);
    assert!(bounds.bands[0][0] < -64. && bounds.bands[1][0] > 64.);
    assert!(bounds.bands[3][3] > 64.);
    assert!(bounds.bands[0][1] > 64. && bounds.bands[0][2] > 64.);
}

#[test]
fn statue_bound_includes_the_trilinear_surface() {
    gallery::FIELD.with_borrow(|bytes| {
        let n = gallery::SIZE;
        for (field, model) in bytes.chunks_exact(gallery::BYTES).zip(gallery::bounds()) {
            let bands = model.bands;
            for (i, &d) in field.iter().enumerate() {
                // The 0.00065 threshold is below R8 code 129. Pad the
                // bands by one code and include the full filter footprint.
                if d <= 129 {
                    let band = (i / n % n) * 4 / n;
                    let x = (i % n) as f32 - (n / 2) as f32;
                    let z = (i / n / n) as f32 - (n / 2) as f32;
                    assert!(bands[0][band] <= x - 1. && bands[1][band] >= x + 2.);
                    assert!(bands[2][band] <= z - 1. && bands[3][band] >= z + 2.);
                }
                if d <= 128 {
                    let v = Vec3::new((i % n) as f32, (i / n % n) as f32, (i / n / n) as f32);
                    let r = (v - Vec3::splat((n - 1) as f32 * 0.5)).length();
                    assert!(r + 3f32.sqrt() < model.radius * n as f32);
                }
            }
        }
    });
}

#[test]
fn gallery_door_and_statues_block_players_and_balls() {
    let mut game = Game::with_balls(3);
    game.player.eye.z = gallery::DOOR - 1.;
    game.key(KeyCode::KeyS, true);
    for _ in 0..60 {
        game.step();
    }
    assert!(game.player.eye.z > gallery::DOOR);
    for (x, passes) in [(0., true), (GOAL + 0.5, false)] {
        let mut ball = Ball::new(x, gallery::DOOR - 0.55, 0.42, Finish::Gold);
        ball.v = Vec3::Z * 8.;
        for _ in 0..24 {
            let old = ball.p.z;
            ball.integrate(STEP);
            ball.contain(BOUNDS, STEP, old, &gallery::STATUES);
        }
        assert_eq!(ball.p.z > gallery::DOOR, passes);
    }
    let mut ball = Ball::new(0., gallery::DOOR + 4., 0.42, Finish::Gold);
    ball.v = Vec3::Z * 16.;
    for _ in 0..60 {
        let old = ball.p.z;
        ball.integrate(STEP);
        ball.contain(BOUNDS, STEP, old, &gallery::STATUES);
    }
    assert!(ball.v.z < 0., "ball should rebound off the centre statue");
    for _ in 0..210 {
        game.step();
    }
    assert!(game.player.eye.z < gallery::DOOR + 10.);
    game.key(KeyCode::KeyJ, true);
    assert_eq!(game.player.eye, Player::default().eye);
    game.key(KeyCode::KeyJ, true);
    assert!(game.player.eye.z > gallery::DOOR);
}

#[test]
fn changing_the_centrepiece_changes_its_collision_surface() {
    let mut game = Game::default();
    let mut profiles = Vec::new();
    for model in 0..gallery::MODELS {
        let statues = game.statues();
        let centre = statues[3];
        assert_eq!(centre.model, model);
        // Probe the first contact from the entrance at several heights.
        let profile: Vec<_> = (1..10)
            .map(|row| {
                (0..100).find(|&step| {
                    let p =
                        centre.centre + Vec3::new(0., row as f32 * 0.1 - 0.5, step as f32 * 0.01 - 0.5) * centre.size;
                    gallery::contact(p, 0.12, false, statues) != Vec3::ZERO
                })
            })
            .collect();
        assert!(profile.iter().any(Option::is_some));
        assert!(!profiles.contains(&profile));
        profiles.push(profile);
        game.key(KeyCode::KeyV, true);
        game.key(KeyCode::KeyV, false);
    }
    assert_eq!(game.statues()[3].model, 0);
}

#[test]
fn mirror_slider_tracks_its_own_drag_and_preserves_the_scene() {
    let mut g = Game::default();
    g.panel.open = true;
    let eye = g.player.eye;
    let positions: Vec<_> = g.balls.iter().map(|b| b.p).collect();
    assert_eq!(g.bounces, 6);
    g.cursor(416., 1080., 1536);
    g.click(true);
    assert_eq!(g.bounces, 1);
    g.cursor(1200., 1268., 1536);
    g.click(false);
    g.cursor(416., 1080., 1536);
    g.key(KeyCode::ArrowRight, true);
    assert_eq!(g.bounces, MAX_BOUNCES);
    g.key(KeyCode::ArrowLeft, true);
    assert_eq!(g.bounces, MAX_BOUNCES - 1);
    assert_eq!(g.player.eye, eye);
    assert!(g.balls.iter().map(|b| b.p).eq(positions));
    g.key(KeyCode::ArrowDown, true);
    g.key(KeyCode::ArrowLeft, true);
    assert_eq!(g.balls.len(), DEFAULT - 1);
    g.key(KeyCode::KeyN, true);
    assert_eq!(g.bounces, MAX_BOUNCES - 1);
    g.key(KeyCode::ArrowUp, true);
    g.key(KeyCode::ArrowRight, true);
    assert_eq!(g.bounces, MAX_BOUNCES);
}

fn offscreen(device: &wgpu::Device, queue: &wgpu::Queue, size: u32) -> (Court, wgpu::TextureView) {
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    (Court::new(device, queue, format), texture.create_view(&Default::default()))
}

fn paired_draws(control: &str) -> impl Fn(&Game, &str) {
    let timer = crate::gpu::Timer::new().unwrap();
    let (device, queue) = (&timer.device, &timer.queue);
    let size = 1536;
    let (on, target) = offscreen(device, queue, size);
    let off = Court::with_shader(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb, control);
    let courts = [off, on];
    move |game, name| {
        let (device, queue) = (&timer.device, &timer.queue);
        let mut samples = [[0.; 12]; 3];
        for round in 0..16 {
            let mut pair = [0.; 2];
            for j in 0..2 {
                let i = (round + j) % 2;
                let start = std::time::Instant::now();
                courts[i].draw(device, queue, &target, size, game);
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                pair[i] = start.elapsed().as_secs_f64() * 1e3;
            }
            if round >= 4 {
                for (row, ms) in samples.iter_mut().zip([pair[0], pair[1], pair[1] - pair[0]]) {
                    row[round - 4] = ms;
                }
            }
        }
        for (label, mut times) in ["off", "on", "paired delta"].iter().zip(samples) {
            println!("{name} {label} samples {times:.3?}");
            times.sort_by(f64::total_cmp);
            println!("{name} {label} median {:.3} ms", (times[5] + times[6]) / 2.);
        }
    }
}

#[test]
#[ignore = "requires a GPU, compares bounded and full distance-field marches"]
fn band_cost() {
    let compare = paired_draws(&frame::shader_options(true, false));
    let mut game = Game::default();
    game.textured = false;
    for pose in ["court", "gallery", "glass"] {
        match pose {
            "gallery" => {
                game.key(KeyCode::KeyJ, true);
            }
            "glass" => game.look((-525., 0.)),
            _ => {}
        }
        for limit in [2, 6] {
            game.secondary_limit = limit;
            compare(&game, &format!("{pose} {limit} secondary"));
        }
    }
}

#[test]
#[ignore = "requires a GPU, compares shadow shading with identical uniform preparation"]
fn shadow_cost() {
    let compare = paired_draws(&frame::shader_options(false, true));
    for count in [96, 256] {
        let mut game = Game::with_balls(count);
        game.bounces = 6;
        game.secondary_limit = 2;
        for (pose, kick) in [("opening", false), ("after kick", true)] {
            if kick {
                game.kick();
                for _ in 0..5 {
                    game.advance(0.1);
                }
            }
            compare(&game, &format!("{count} balls {pose}"));
        }
    }
}

#[test]
#[ignore = "times the same gallery camera with and without pigment"]
fn texture_cost() {
    let timer = crate::gpu::Timer::new().unwrap();
    let (device, queue) = (&timer.device, &timer.queue);
    let size = 1536;
    let (court, target) = offscreen(device, queue, size);
    let mut game = Game::default();
    game.key(KeyCode::KeyJ, true);
    for (index, subject) in ["rabbit", "roman", "bust"].into_iter().enumerate() {
        game.subject = index;
        for limit in [2, 6] {
            game.secondary_limit = limit;
            let mut samples = [[0.; 18]; 2];
            for round in 0..21 {
                for j in 0..2 {
                    let i = (round + j) % 2;
                    game.textured = i == 1;
                    let start = std::time::Instant::now();
                    court.draw(device, queue, &target, size, &game);
                    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                    if round >= 3 {
                        samples[i][round - 3] = start.elapsed().as_secs_f64() * 1e3;
                    }
                }
            }
            for (label, mut times) in ["jade", "painted"].iter().zip(samples) {
                println!("{subject} {limit} secondary {label} samples {times:.3?}");
                times.sort_by(f64::total_cmp);
                println!("{label} median {:.3} ms", (times[8] + times[9]) / 2.);
            }
        }
    }
}

#[test]
#[ignore = "requires a GPU, times a fixed pose without presentation"]
fn gallery_cost() {
    let timer = crate::gpu::Timer::new().unwrap();
    let (device, queue) = (&timer.device, &timer.queue);
    let size = 1536;
    let (court, target) = offscreen(device, queue, size);
    let mut games = [Game::default(), Game::default(), Game::default()];
    games[1].key(KeyCode::KeyJ, true);
    games[2].key(KeyCode::KeyJ, true);
    games[2].look((-525., 0.));
    for limit in [2, 4, 6] {
        for game in &mut games {
            game.textured = false;
            game.secondary_limit = limit;
        }
        let mut times = [[0.; 11]; 3];
        for round in 0..11 {
            for j in 0..games.len() {
                let i = (round + j) % games.len();
                let start = std::time::Instant::now();
                court.draw(device, queue, &target, size, &games[i]);
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                times[i][round] = start.elapsed().as_secs_f64() * 1e3;
            }
        }
        for (name, t) in ["court", "gallery", "glass"].iter().zip(times.iter_mut()) {
            t[2..].sort_by(f64::total_cmp);
            println!(
                "{name} {size} square, 96 balls, 6 bounces, {limit} secondary, median {:.3} ms, samples {:.3?}",
                t[6],
                &t[2..]
            );
        }
    }
}

#[test]
#[ignore = "requires a GPU, times a fixed pose without presentation"]
fn mirror_cost() {
    let timer = crate::gpu::Timer::new().unwrap();
    let (device, queue) = (&timer.device, &timer.queue);
    let size = 1536;
    let (court, target) = offscreen(device, queue, size);
    let mut g = Game::with_balls(24);
    g.look((std::f64::consts::PI / 0.0025, -60.));
    g.key(KeyCode::KeyW, true);
    for _ in 0..12 {
        g.advance(0.1);
    }
    g.release();
    assert!(g.player.eye.z > BOUNDS.z);
    // Keep the same pose, lights and starting 24 balls. Zero balls is a
    // measurement control, outside the playable range of the slider.
    let original = g.balls.clone();
    let mut crowded = original.clone();
    arena::resize(&mut crowded, 96, g.player.eye, g.seed);
    let scenes = [Vec::new(), original, crowded];
    let depths = [1, 6, 12, 24, MAX_BOUNCES];
    let mut times = [[[0.; 11]; 3]; 5];
    // Rotate order between rounds so no setting always has a cold start.
    for round in 0..11 {
        for d in 0..depths.len() {
            let i = (round + d) % depths.len();
            g.bounces = depths[i];
            for j in 0..scenes.len() {
                let k = (round + j) % scenes.len();
                g.balls.clone_from(&scenes[k]);
                let start = std::time::Instant::now();
                court.draw(device, queue, &target, size, &g);
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                times[i][k][round] = start.elapsed().as_secs_f64() * 1e3;
            }
        }
    }
    for (d, depth) in depths.iter().enumerate() {
        for (k, scene) in scenes.iter().enumerate() {
            let mut samples = times[d][k][2..].to_vec();
            samples.sort_by(f64::total_cmp);
            println!(
                "{size} square, {} balls, {depth} bounces, median {:.3} ms, samples {:.3?}",
                scene.len(),
                samples[4],
                &times[d][k][2..]
            );
        }
    }
}

#[test]
fn floating_lights_move_with_play_and_replay_from_the_seed() {
    let mut game = Game::default();
    let initial = lights::sample(game.seed, game.ticks);
    game.advance(0.1);
    let moved = lights::sample(game.seed, game.ticks);
    assert_ne!(initial, moved);
    game.panel.open = true;
    game.advance(0.1);
    assert_eq!(moved, lights::sample(game.seed, game.ticks));
    game.key(KeyCode::KeyR, true);
    assert_eq!(initial, lights::sample(game.seed, game.ticks));
    game.key(KeyCode::KeyN, true);
    assert_ne!(initial, lights::sample(game.seed, game.ticks));
    for seed in 0..8 {
        for t in (0..7200).step_by(41) {
            for (i, (p, r, _)) in lights::sample(seed, t).into_iter().enumerate() {
                let z = (i / (lights::COUNT / 3)) as f32 * 2. * BOUNDS.z;
                assert!(p.x.abs() + r <= BOUNDS.x && (p.z - z).abs() + r <= BOUNDS.z);
                assert!(p.y >= r && p.y + r <= BOUNDS.y);
            }
        }
    }
}

#[test]
fn opening_has_jade_and_multiple_clear_indices() {
    let balls = arena::balls(DEFAULT, 0);
    let mut indices = Vec::new();
    for b in &balls {
        if let Finish::Glass(tint, index) = b.finish {
            assert!((1.0..2.0).contains(&index));
            if tint == Vec3::ONE && !indices.contains(&index) {
                indices.push(index);
            }
        }
    }
    assert!(indices.len() >= 3);
    assert!(balls.iter().any(|b| matches!(b.finish, Finish::Jade(_))));
}
