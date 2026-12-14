//! Surface setup, rendering and presentation.
use super::*;

fn present_mode(uncapped: bool, modes: &[PresentMode]) -> PresentMode {
    if uncapped {
        for mode in [PresentMode::Immediate, PresentMode::Mailbox] {
            if modes.contains(&mode) {
                return mode;
            }
        }
    }
    PresentMode::Fifo
}

#[test]
fn uncapped_prefers_immediate_and_falls_back_safely() {
    use PresentMode::{Fifo, Immediate, Mailbox};
    let all = [Fifo, Mailbox, Immediate];
    assert_eq!(present_mode(false, &all), Fifo);
    assert_eq!(present_mode(true, &all), Immediate);
    assert_eq!(present_mode(true, &all[..2]), Mailbox);
    assert_eq!(present_mode(true, &all[..1]), Fifo);
}
fn preview(device: &Device, queue: &Queue, scene: &Scene, config: &SurfaceConfiguration) -> Preview {
    Preview::new(device, queue, &scene.triangles, &scene.field, &scene.bench.field, config.width, config.format)
}

impl View {
    pub(super) fn open(
        events: &ActiveEventLoop,
        size: u32,
        scene: &Scene,
        uncapped: bool,
    ) -> Result<Self, Box<dyn Error>> {
        let window = Arc::new(
            events.create_window(
                Window::default_attributes()
                    .with_title("Rayloom")
                    .with_inner_size(LogicalSize::new(size, size))
                    .with_resizable(false),
            )?,
        );
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle_from_env());
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: PowerPreference::HighPerformance,
            ..Default::default()
        }))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor::default()))?;
        let size = window.inner_size().width;
        if u64::from(size).pow(2) > u64::from(device.limits().max_storage_buffer_binding_size) / 16 {
            return Err("window exceeds device storage buffer limit".into());
        }
        let mut config = surface.get_default_config(&adapter, size, size).ok_or("unsupported display")?;
        config.format = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(TextureFormat::is_srgb)
            .ok_or("no sRGB surface")?;
        config.present_mode = present_mode(uncapped, &surface.get_capabilities(&adapter).present_modes);
        println!("presentation {:?}, app cap {}", config.present_mode, if uncapped { "off" } else { "60 fps" });
        if uncapped && config.present_mode == PresentMode::Fifo {
            eprintln!("Unsynced presentation unavailable on this surface, falling back to VSync");
        }
        surface.configure(&device, &config);
        let preview = preview(&device, &queue, scene, &config);
        let blit = screen::pipeline(&device, config.format, include_str!("still.wgsl"));
        let court = game::Court::new(&device, &queue, config.format);
        println!("{} / {size} x {size} physical pixels", adapter.get_info().name);
        Ok(Self {
            window,
            surface,
            config,
            device,
            queue,
            preview,
            blit,
            court,
            game: game::Game::default(),
            captured: false,
            rate: uncapped.then(|| (Instant::now(), 0)),
            stills: [None, None],
            job: None,
        })
    }

    pub(super) fn select(&mut self, c: Controls, scene: &Arc<Scene>, changed: bool) {
        self.job = None;
        if changed {
            self.stills = [None, None];
            self.preview = preview(&self.device, &self.queue, scene, &self.config);
        }
        if self.game.active {
            self.window.set_title(&self.game.title());
            self.window.request_redraw();
            return;
        }
        if !c.paused {
            self.stills = [None, None];
        }
        if let Some(i) = c.mode.slot() {
            let size = self.config.width;
            let image = self.stills[i].get_or_insert_with(|| still::Still::new(&self.device, &self.blit, size));
            if image.finished < size as usize {
                self.job = Some(worker::Job::start(
                    scene.clone(),
                    c.mode,
                    c.angle,
                    size as usize,
                    image.finished,
                    image.ready,
                ));
            }
        }
        self.title(c, scene);
        self.window.request_redraw();
    }

    pub(super) fn title(&self, c: Controls, scene: &Scene) {
        let detail = if let Some(i) = c.mode.slot() {
            let image = self.stills[i].as_ref().unwrap();
            let samples = scene.bench.film.len();
            if !image.ready {
                "Rendering (GPU shown)".to_string()
            } else if image.finished == self.config.width as usize {
                format!("{samples} spp")
            } else {
                format!("1 → {samples} spp  {}%", image.finished * 100 / self.config.width as usize)
            }
        } else if c.paused {
            "Paused".into()
        } else {
            "Orbit".into()
        };
        self.window.set_title(&format!(
            "Rayloom  ·  {}  /  {}  ·  {detail}      Tab  renderer     ← →  scene     Space  {}     G  play",
            scene.name,
            c.mode.name(),
            if c.paused { "orbit" } else { "pause" }
        ));
    }

    pub(super) fn poll(&mut self, c: Controls, scene: &Scene) -> Result<(), Box<dyn Error>> {
        let Some(job) = self.job.as_ref() else {
            return Ok(());
        };
        let image = self.stills[c.mode.slot().unwrap()].as_mut().unwrap();
        let mut changed = false;
        loop {
            match job.receiver.try_recv() {
                Ok(band) => {
                    image.update(&self.queue, band, scene.bench.film.len());
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    if image.finished != self.config.width as usize {
                        return Err("CPU render stopped early".into());
                    }
                    self.job = None;
                    break;
                }
            }
        }
        if changed {
            self.title(c, scene);
            self.window.request_redraw();
        }
        Ok(())
    }

    pub(super) fn draw(&mut self, c: Controls) -> Result<(), Box<dyn Error>> {
        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) | CurrentSurfaceTexture::Suboptimal(frame) => frame,
            CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                self.window.request_redraw();
                return Ok(());
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return Ok(()),
            status => return Err(format!("surface failure {status:?}").into()),
        };
        let target = frame.texture.create_view(&Default::default());
        let still = c.mode.slot().and_then(|i| self.stills[i].as_ref()).filter(|s| s.ready);
        if self.game.active {
            self.court.draw(&self.device, &self.queue, &target, self.config.width, &self.game);
        } else if let Some(still) = still {
            still.draw(&self.device, &self.queue, &self.blit, &target);
        } else {
            self.preview.draw(&self.device, &self.queue, &target, c.angle);
        }
        self.window.pre_present_notify();
        self.queue.present(frame);
        if let Some((since, frames)) = &mut self.rate {
            if self.game.panel.open || (!self.game.active && c.paused) {
                *frames = 0;
                *since = Instant::now();
            } else {
                *frames += 1;
                let elapsed = since.elapsed().as_secs_f64();
                if elapsed >= 2. {
                    println!("{:.1} frames/s submitted for presentation", f64::from(*frames) / elapsed);
                    *since = Instant::now();
                    *frames = 0;
                }
            }
        }
        Ok(())
    }
}
