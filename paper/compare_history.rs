#[test]
fn compare_history() {
    let timer = crate::gpu::Timer::new().unwrap();
    let (device, queue) = (&timer.device, &timer.queue);
    let size = 1536;
    let (now, target) = offscreen(device, queue, size);
    let fmt = wgpu::TextureFormat::Rgba8UnormSrgb;
    let old = crate::old::Court::new(device, queue, fmt);
    let first = crate::first::Court::new(device, queue, fmt);
    let off = Court::with_shader(device, queue, fmt, &frame::shader_options(false, true));
    for (count, pose) in
        [(96, "opening"), (256, "opening"), (96, "kick"), (256, "kick"), (96, "gallery"), (96, "glass")]
    {
        let mut a = crate::old::Game::with_balls(count);
        let mut b = crate::first::Game::with_balls(count);
        let mut c = Game::with_balls(count);
        macro_rules! setup {
            ($g:ident) => {{
                $g.secondary_limit = 2;
                if pose == "kick" {
                    $g.kick();
                    for _ in 0..5 {
                        $g.advance(0.1);
                    }
                }
                if pose == "gallery" || pose == "glass" {
                    $g.textured = false;
                    $g.key(KeyCode::KeyJ, true);
                    if pose == "glass" {
                        $g.look((-525., 0.));
                    }
                }
            }};
        }
        setup!(a);
        setup!(b);
        setup!(c);
        for round in 0..36 {
            let mut ms = [0.; 4];
            for &i in &[[0, 1, 3, 2], [1, 2, 0, 3], [2, 3, 1, 0], [3, 0, 2, 1]][round % 4] {
                let start = std::time::Instant::now();
                match i {
                    0 => old.draw(device, queue, &target, size, &a),
                    1 => first.draw(device, queue, &target, size, &b),
                    2 => now.draw(device, queue, &target, size, &c),
                    _ => off.draw(device, queue, &target, size, &c),
                }
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                ms[i] = start.elapsed().as_secs_f64() * 1e3;
            }
            if round >= 4 {
                println!("PAIR {count} {pose} {ms:?}");
            }
        }
    }
}
