use winit::keyboard::NamedKey;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Default)]
pub(super) enum Mode {
    #[default]
    Gpu,
    Cpu,
    Reference,
}

impl Mode {
    pub fn slot(self) -> Option<usize> {
        match self {
            Self::Gpu => None,
            Self::Cpu => Some(0),
            Self::Reference => Some(1),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Gpu => "GPU",
            Self::Cpu => "CPU transfer",
            Self::Reference => "Reference",
        }
    }
}

#[derive(Default, Copy, Clone)]
pub(super) struct Controls {
    pub mode: Mode,
    pub scene: usize,
    pub angle: f32,
    pub paused: bool,
    pub shift: bool,
}

impl Controls {
    pub fn key(&mut self, key: NamedKey, scenes: usize) -> bool {
        match key {
            NamedKey::Tab => {
                self.mode = match (self.mode, self.shift) {
                    (Mode::Gpu, false) | (Mode::Reference, true) => Mode::Cpu,
                    (Mode::Cpu, false) | (Mode::Gpu, true) => Mode::Reference,
                    _ => Mode::Gpu,
                };
                self.paused = true;
            }
            NamedKey::ArrowLeft => self.scene = (self.scene + scenes - 1) % scenes,
            NamedKey::ArrowRight => self.scene = (self.scene + 1) % scenes,
            NamedKey::Space => {
                self.paused = !self.paused;
                self.mode = Mode::Gpu;
            }
            _ => return false,
        }
        true
    }
}

#[test]
fn comparison_holds_angle_and_wraps_both_ways() {
    let mut state = Controls { angle: 42., ..Default::default() };
    for expected in [Mode::Cpu, Mode::Reference, Mode::Gpu] {
        state.key(NamedKey::Tab, 3);
        assert_eq!(state.mode, expected);
        assert!(state.paused);
    }
    state.shift = true;
    state.key(NamedKey::Tab, 3);
    assert_eq!(state.mode, Mode::Reference);
    state.key(NamedKey::ArrowLeft, 3);
    assert_eq!(state.scene, 2);
    state.key(NamedKey::ArrowRight, 3);
    assert_eq!(state.scene, 0);
    assert_eq!(state.angle, 42.);
    state.key(NamedKey::Space, 3);
    assert_eq!(state.mode, Mode::Gpu);
    assert!(!state.paused);
}
