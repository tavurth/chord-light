//! Orbit the GPU preview or freeze the current angle for an A/B comparison.
mod controls;
mod pointer;
mod scenes;
mod still;
#[cfg(test)]
mod tests;
mod view;
mod worker;
use crate::{
    game,
    gpu::{screen, Preview},
};
use controls::{Controls, Mode};
use scenes::Scene;
use std::{
    error::Error,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use wgpu::*;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, DeviceId, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
    window::{Window, WindowId},
};

struct View {
    window: Arc<Window>,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    device: Device,
    queue: Queue,
    preview: Preview,
    blit: RenderPipeline,
    court: game::Court,
    game: game::Game,
    captured: bool,
    rate: Option<(Instant, u32)>,
    stills: [Option<still::Still>; 2],
    job: Option<worker::Job>,
}

struct Turntable {
    size: u32,
    scenes: Vec<Arc<Scene>>,
    controls: Controls,
    view: Option<View>,
    last: Instant,
    hidden: bool,
    uncapped: bool,
    error: Option<Box<dyn Error>>,
}

impl ApplicationHandler for Turntable {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.view.is_some() {
            return;
        }
        let scene = &self.scenes[self.controls.scene];
        match View::open(events, self.size, scene, self.uncapped) {
            Ok(mut view) => {
                self.last = Instant::now();
                view.select(self.controls, scene, false);
                self.view = Some(view);
            }
            Err(e) => {
                self.error = Some(e);
                events.exit();
            }
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(view), DeviceEvent::MouseMotion { delta }) = (&mut self.view, event) {
            if view.captured {
                view.game.look(delta);
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(view) = self.view.as_mut() else {
            return;
        };
        let c = &mut self.controls;
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::ModifiersChanged(m) => c.shift = m.state().shift_key(),
            WindowEvent::Focused(false) => {
                view.capture(false);
                c.shift = false;
            }
            WindowEvent::CursorMoved { position, .. } if view.game.active && view.game.panel.open => {
                view.game.cursor(position.x as f32, position.y as f32, view.config.width);
                view.window.request_redraw();
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } if view.game.active => {
                if view.game.panel.open {
                    self.last = Instant::now();
                }
                view.click(state.is_pressed());
            }
            WindowEvent::KeyboardInput { event, .. } if !event.repeat => {
                let down = event.state.is_pressed();
                if let PhysicalKey::Code(code) = event.physical_key {
                    if code == KeyCode::KeyG && down {
                        view.game.panel.open = false;
                        view.game.active = !view.game.active;
                        view.capture(view.game.active);
                        view.select(*c, &self.scenes[c.scene], false);
                        self.last = Instant::now();
                        return;
                    }
                    if view.game.active {
                        if view.game.panel.open {
                            self.last = Instant::now();
                        }
                        if view.play_key(code, down) {
                            return;
                        }
                    }
                }
                if !down {
                    return;
                }
                let Key::Named(key) = event.logical_key else {
                    return;
                };
                if key == NamedKey::Escape {
                    if view.captured {
                        view.capture(false);
                    } else {
                        events.exit();
                    }
                    return;
                }
                let old = c.scene;
                if c.key(key, self.scenes.len()) {
                    view.select(*c, &self.scenes[c.scene], old != c.scene);
                    self.last = Instant::now();
                }
            }
            WindowEvent::Occluded(hidden) => {
                self.hidden = hidden;
                self.last = Instant::now();
                if hidden {
                    view.job = None;
                    view.capture(false);
                } else {
                    view.select(*c, &self.scenes[c.scene], false);
                }
            }
            WindowEvent::Resized(size)
                if size.width > 0 && size.width == size.height && size.width != view.config.width =>
            {
                if u64::from(size.width).pow(2) > u64::from(view.device.limits().max_storage_buffer_binding_size) / 16 {
                    self.error = Some("window exceeds device storage buffer limit".into());
                    events.exit();
                    return;
                }
                view.config.width = size.width;
                view.config.height = size.height;
                view.surface.configure(&view.device, &view.config);
                view.select(*c, &self.scenes[c.scene], true);
            }
            WindowEvent::RedrawRequested if !self.hidden => {
                let now = Instant::now();
                let dt = now.duration_since(self.last).as_secs_f32();
                if view.game.active {
                    if view.game.advance(dt) {
                        view.window.set_title(&view.game.title());
                    }
                } else if !c.paused {
                    c.angle = (c.angle - dt * 24.) % 360.;
                }
                self.last = now;
                if let Err(e) = view.draw(*c) {
                    self.error = Some(e);
                    events.exit();
                }
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        events.set_control_flow(ControlFlow::Wait);
        if self.hidden {
            return;
        }
        let Some(view) = &mut self.view else {
            return;
        };
        let c = self.controls;
        if let Err(e) = view.poll(c, &self.scenes[c.scene]) {
            self.error = Some(e);
            events.exit();
            return;
        }
        if view.game.active && view.game.panel.open {
            return;
        }
        if view.game.active || !c.paused {
            if self.uncapped {
                events.set_control_flow(ControlFlow::Poll);
                view.window.request_redraw();
                return;
            }
            let deadline = self.last + Duration::from_secs_f64(1. / 60.);
            if Instant::now() >= deadline {
                view.window.request_redraw();
            } else {
                events.set_control_flow(ControlFlow::WaitUntil(deadline));
            }
        } else if view.job.is_some() {
            events.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(16)));
        }
    }
}

pub fn spin(input: Option<&Path>, size: u32, samples: u32, uncapped: bool) -> Result<(), Box<dyn Error>> {
    if size == 0 || samples == 0 {
        return Err("size and samples must be positive".into());
    }
    let scenes = scenes::load(input, samples)?;
    let mut app = Turntable {
        size,
        scenes,
        controls: Controls::default(),
        view: None,
        last: Instant::now(),
        hidden: false,
        uncapped,
        error: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}
