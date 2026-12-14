//! Compare the production shader to the original per-exit transmission.
use super::*;

#[test]
#[ignore = "requires a GPU, compares glass exit scheduling and profiles cloud cost"]
fn gallery_frames() {
    let timer = crate::gpu::Timer::new().unwrap();
    let (device, queue) = (&timer.device, &timer.queue);
    let format = TextureFormat::Rgba8UnormSrgb;
    let source = shader();
    // Reference rays trace the room immediately on leaving the glass.
    let mut reference = source.clone();
    let begin = reference.find("            outgoing = through;").unwrap();
    let end = reference[begin..].find("    return reflection*vec3f").unwrap() + begin;
    reference.replace_range(
        begin..end,
        r#"            let cs = s.material.xy;
            let exit = s.centre.xyz+size*vec3f(cs.x*pos.x+cs.y*pos.z,pos.y,-cs.y*pos.x+cs.x*pos.z);
            let transmission = bounce(exit+out_n*(size*0.002),through,MAX_BALLS);
            let f = (ior-1.0)/(ior+1.0);
            let beer = exp(-length_in_stone*vec3f(0.24,0.065,0.035));
            return mix(transmission*beer,reflection,mix(f*f,1.0,edge));
        }
        inside = reflect(inside,out_n);
    }
"#,
    );
    let mut courts =
        vec![Court::with_shader(device, queue, format, &source), Court::with_shader(device, queue, format, &reference)];
    let size = std::env::var("GALLERY_SIZE").ok().and_then(|s| s.parse::<u32>().ok()).unwrap_or(1536);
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
    let pitch = (size * 4).next_multiple_of(256);
    let buffer = device.create_buffer(&BufferDescriptor {
        label: None,
        size: u64::from(pitch) * u64::from(size),
        usage: BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let read = |court: &Court, game: &Game| {
        court.draw(device, queue, &target, size, game);
        let mut enc = device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            texture.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: None },
            },
            extent,
        );
        queue.submit([enc.finish()]);
        timer
            .read::<[u8; 4]>(&buffer)
            .chunks_exact(pitch as usize / 4)
            .flat_map(|row| row[..size as usize].iter().copied())
            .collect::<Vec<_>>()
    };
    let mut games = Vec::new();
    for name in ["court", "inside", "room", "jade", "glass"] {
        let mut game = Game::default();
        if name == "inside" {
            game.player.eye = crate::game::clouds::CLOUDS[0].centre;
        }
        if name == "room" {
            game.key(crate::game::KeyCode::KeyJ, true);
        }
        if name == "jade" || name == "glass" {
            game.key(crate::game::KeyCode::KeyJ, true);
            game.textured = false;
            if name == "glass" {
                game.look((-525., 0.));
            }
        }
        for limit in [2, 6] {
            game.secondary_limit = limit;
            let a = read(&courts[0], &game);
            for court in &courts[1..] {
                let b = read(court, &game);
                let changed = a.iter().zip(&b).filter(|(x, y)| x != y).count();
                println!("{name} {size} {limit} changed {changed}");
                assert_eq!(changed, 0);
            }
        }
        games.push((name, game));
    }
    let mut moving = Game::default();
    moving.key(crate::game::KeyCode::KeyJ, true);
    for j in 0..6 {
        moving.player.eye.x += 0.075;
        moving.player.eye.z += 0.25;
        moving.look((-70., 12.));
        let a = read(&courts[0], &moving);
        for court in &courts[1..] {
            let b = read(court, &moving);
            let changed = a.iter().zip(&b).filter(|(x, y)| x != y).count();
            println!("motion {j} changed {changed}");
            assert_eq!(changed, 0);
        }
    }
    if std::env::var_os("GALLERY_CHECK_ONLY").is_some() {
        return;
    }
    // Image-changing timing controls only. Preserve the analytic glow.
    let profile = std::env::var_os("GALLERY_PROFILE").is_some();
    if profile {
        courts.truncate(1);
        for condition in ["all(o==game.eye.xyz)", "game.eye.w>0.0"] {
            let hook = "var light = vec3f(0.0);\n    var gain = 1.0;";
            let control = shader()
                .replace(hook, &format!("if {condition} {{ return vec4f(volume(o,d,limit),1.0); }}\n    {hook}"));
            assert_ne!(control, shader());
            courts.push(Court::with_shader(device, queue, format, &control));
        }
    }
    for (name, mut game) in games {
        if profile && name != "room" && name != "glass" {
            continue;
        }
        for limit in [2, 6] {
            game.secondary_limit = limit;
            let mut times = vec![[0.; 14]; courts.len()];
            for round in 0..18 {
                for j in 0..courts.len() {
                    let i = (round + j) % courts.len();
                    let start = std::time::Instant::now();
                    courts[i].draw(device, queue, &target, size, &game);
                    device.poll(PollType::wait_indefinitely()).unwrap();
                    if round >= 4 {
                        times[i][round - 4] = start.elapsed().as_secs_f64() * 1e3;
                    }
                }
            }
            let medians: Vec<_> = times
                .into_iter()
                .map(|mut row| {
                    row.sort_by(f64::total_cmp);
                    (row[6] + row[7]) * 0.5
                })
                .collect();
            if profile {
                println!(
                    "{name} {size} {limit} default {:.3} no_primary {:.3} no_clouds {:.3} ms",
                    medians[0], medians[1], medians[2]
                );
            } else {
                println!("{name} {size} {limit} default {:.3} reference {:.3} ms", medians[0], medians[1]);
            }
        }
    }
}
