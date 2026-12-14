use super::{
    arena::{MAX, MIN},
    lights, Finish, Game, BAR, BOUNDS, GOAL,
};
use crate::gpu::screen;
use glam::Vec3;
use wgpu::*;

const LIGHT_OFFSET: usize = 6 + 2 * MAX;
type Uniforms = [[f32; 4]; LIGHT_OFFSET + 2 * lights::COUNT];

impl Game {
    fn uniforms(&self, size: u32) -> Uniforms {
        let mut data = [[0.; 4]; LIGHT_OFFSET + 2 * lights::COUNT];
        data[0] = self.player.eye.extend(size as f32).to_array();
        data[1] = self.player.forward().extend(self.target().map_or(-1., |i| i as f32)).to_array();
        data[2] = BOUNDS.extend(GOAL).to_array();
        data[3] = [BAR, self.score() as f32, self.balls.len() as f32, self.panel.open as u8 as f32];
        data[4] = [self.panel.cursor.x, self.panel.cursor.y, MIN as f32, MAX as f32];
        let highest = self.balls.iter().filter(|b| b.radius > 0.).map(|b| b.p.y + b.radius).fold(0f32, f32::max);
        data[5] = [self.mirrors as u8 as f32, highest, self.bounces as f32, super::MAX_BOUNCES as f32];
        for (i, b) in self.balls.iter().enumerate() {
            data[6 + 2 * i] = b.p.extend(b.radius).to_array();
            data[7 + 2 * i] = match b.finish {
                Finish::Jade(rgb) => rgb.extend(3.),
                Finish::Gold => Vec3::new(1., 0.44, 0.035).extend(-1.),
                Finish::Frosted(rgb) => rgb.extend(2.5),
                Finish::Glow(rgb) => rgb.extend(-2.),
                Finish::Metal(rgb) => rgb.extend(0.),
                Finish::Glass(rgb, ior) => rgb.extend(ior),
            }
            .to_array();
        }
        for (i, (p, radius, rgb)) in lights::sample(self.seed, self.ticks).into_iter().enumerate() {
            data[LIGHT_OFFSET + 2 * i] = p.extend(radius).to_array();
            data[LIGHT_OFFSET + 2 * i + 1] = rgb.extend(0.).to_array();
        }
        data
    }
}

pub(crate) struct Court {
    pipeline: RenderPipeline,
    group: BindGroup,
    state: Buffer,
}

impl Court {
    pub fn new(device: &Device, format: TextureFormat) -> Self {
        let shader = format!(
            "const MAX_BALLS: u32 = {MAX}u;\nconst LIGHT_COUNT: u32 = {}u;\nconst PI: f32 = {};\n{}\n{}\n{}\n{}\n{}",
            lights::COUNT,
            std::f32::consts::PI,
            include_str!("court.wgsl"),
            include_str!("lights.wgsl"),
            include_str!("balls.wgsl"),
            include_str!("mirrors.wgsl"),
            include_str!("panel.wgsl")
        );
        let pipeline = screen::pipeline(device, format, &shader);
        let state = device.create_buffer(&BufferDescriptor {
            label: Some("arena state"),
            size: size_of::<Uniforms>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry { binding: 0, resource: state.as_entire_binding() }],
        });
        Self { pipeline, group, state }
    }
    pub fn draw(&self, device: &Device, queue: &Queue, target: &TextureView, size: u32, game: &Game) {
        queue.write_buffer(&self.state, 0, bytemuck::cast_slice(&game.uniforms(size)));
        screen::draw(device, queue, &self.pipeline, &self.group, target);
    }
}
