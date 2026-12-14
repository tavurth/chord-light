//! Use a 768-unit square for pointer hits and drawing, independent of screen scale.
use super::{
    arena::{self, MAX, MIN},
    Game, Player, MAX_BOUNCES,
};
use glam::Vec2;
use winit::keyboard::KeyCode;

#[derive(Default, Clone, Copy)]
enum Slider {
    #[default]
    Balls,
    Bounces,
}

#[derive(Default)]
pub(crate) struct Panel {
    pub open: bool,
    dragging: Option<Slider>,
    selected: Slider,
    pub cursor: Vec2,
}

impl Panel {
    pub fn release(&mut self) {
        self.dragging = None;
    }

    pub(super) fn title(&self) -> String {
        let name = match self.selected {
            Slider::Balls => "balls",
            Slider::Bounces => "bounces",
        };
        format!("Arena    ·    ↑ ↓  select    ← →  adjust {name}    N  shuffle    Tab  play")
    }
}

impl Game {
    pub(super) fn restart(&mut self, shuffle: bool) {
        if shuffle {
            self.seed = self.seed.wrapping_add(1);
        }
        self.balls = arena::balls(self.balls.len(), self.seed);
        self.player = Player::default();
        self.cooldown = 0.;
        self.remainder = 0.;
        self.ticks = 0;
    }

    fn count(&mut self, n: usize) {
        arena::resize(&mut self.balls, n, self.player.eye, self.seed);
    }

    pub(super) fn settings_key(&mut self, key: KeyCode) {
        match key {
            KeyCode::ArrowUp => self.panel.selected = Slider::Bounces,
            KeyCode::ArrowDown => self.panel.selected = Slider::Balls,
            KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                let delta = if key == KeyCode::ArrowLeft { -1 } else { 1 };
                match self.panel.selected {
                    Slider::Balls => self.count(self.balls.len().saturating_add_signed(delta)),
                    Slider::Bounces => {
                        self.bounces = self.bounces.saturating_add_signed(delta as i32).clamp(1, MAX_BOUNCES)
                    }
                }
            }
            KeyCode::KeyN => self.restart(true),
            KeyCode::KeyR => self.restart(false),
            _ => {}
        }
    }

    pub fn cursor(&mut self, x: f32, y: f32, size: u32) {
        self.panel.cursor = Vec2::new(x, y) * (768. / size as f32);
        self.slide();
    }

    fn slide(&mut self) {
        let t = ((self.panel.cursor.x - 208.) / 352.).clamp(0., 1.);
        match self.panel.dragging {
            Some(Slider::Balls) => self.count(MIN + (t * (MAX - MIN) as f32).round() as usize),
            Some(Slider::Bounces) => self.bounces = 1 + (t * (MAX_BOUNCES - 1) as f32).round() as u32,
            None => {}
        }
    }

    pub fn click(&mut self, down: bool) {
        let p = self.panel.cursor;
        self.panel.release();
        if !down || !(192. ..=576.).contains(&p.x) {
            return;
        }
        for (y, slider) in [(540., Slider::Bounces), (634., Slider::Balls)] {
            if (p.y - y).abs() <= 20. {
                self.panel.selected = slider;
                self.panel.dragging = Some(slider);
                self.slide();
                return;
            }
        }
        if (676. ..=720.).contains(&p.y) {
            if (208. ..=376.).contains(&p.x) {
                self.restart(true);
            }
            if (392. ..=560.).contains(&p.x) {
                self.panel.open = false;
            }
        }
    }
}
