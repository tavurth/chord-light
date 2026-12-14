use glam::{Vec2, Vec3};

#[derive(Clone, Copy)]
pub struct Camera {
    pub eye: Vec3,
    pub width: f32,
    pub shift: f32,
    pub focal: f32,
}

impl Camera {
    pub fn direction(&self, film: Vec2) -> Vec3 {
        self.vector(film).normalize()
    }

    pub fn vector(&self, film: Vec2) -> Vec3 {
        let f = (film - 0.5) * self.width;
        Vec3::new(f.x, -f.y - self.shift, -self.focal)
    }
}

// Primary rays share an eye. Project each conservative box once and
// use one mask for all subpixel samples within a tile.
pub struct Tiles {
    tiles: usize,
    masks: Vec<u32>,
}

pub const TILE: usize = 8;

impl Tiles {
    pub fn build(view: &Camera, size: usize, objects: impl Iterator<Item = (Vec3, Vec3)>) -> Self {
        let tiles = size.div_ceil(TILE);
        let mut masks = vec![0; tiles * tiles];
        for (j, (centre, extent)) in objects.enumerate() {
            assert!(j < 32);
            let p = centre - view.eye;
            let r = extent + 0.0001;
            let bounds = |x: f32, radius: f32, shift: f32| {
                if -p.z <= r.z {
                    return 0..=tiles - 1;
                }
                let tile = |slope: f32| {
                    let uv = (slope * view.focal - shift) / view.width + 0.5;
                    ((uv * size as f32) as usize / TILE).min(tiles - 1)
                };
                let near = -p.z - r.z;
                let far = -p.z + r.z;
                let lo = x - radius;
                let hi = x + radius;
                tile((lo / near).min(lo / far))..=tile((hi / near).max(hi / far))
            };
            let cols = bounds(p.x, r.x, 0.);
            for y in bounds(-p.y, r.y, view.shift) {
                for x in cols.clone() {
                    masks[y * tiles + x] |= 1 << j;
                }
            }
        }
        Self { tiles, masks }
    }

    pub fn uniform(size: usize, mask: u32) -> Self {
        let tiles = size.div_ceil(TILE);
        Self { tiles, masks: vec![mask; tiles * tiles] }
    }

    pub fn mask(&self, x: usize, y: usize) -> u32 {
        self.masks[y / TILE * self.tiles + x / TILE]
    }
}
