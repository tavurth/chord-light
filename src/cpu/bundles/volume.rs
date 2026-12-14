//! A box of origins times two slope intervals. One camera tile starts
//! with a point origin. Reflection from a wall spreads the origins out.
//! All rejections must hold throughout the Cartesian product.
use glam::{Mat3, Vec3};

#[derive(Clone, Copy)]
pub struct Volume {
    pub p: Vec3,
    pub dp: Vec3,
    pub d: Vec3,
    pub dd: Vec3,
}

// Allow for normalized directions, matrix products and rounding at the
// edges of adjacent cones in these metre-scale scenes.
const PAD: f32 = 0.00001;

#[derive(Clone, Copy)]
pub struct Plane {
    pub axis: usize,
    pub sign: f32,
    pub near: f32,
    pub far: f32,
}

impl Volume {
    pub fn local(self, centre: Vec3, local: Mat3) -> Self {
        Self {
            p: local * (self.p - centre),
            dp: local.abs() * self.dp + PAD,
            d: local * self.d,
            dd: local.abs() * self.dd + PAD,
        }
    }

    // Conservative broad phase. The fastest component reaches the
    // near slab first and the slowest can leave the far slab last.
    pub fn overlaps(self, centre: Vec3, half: Vec3) -> bool {
        let delta = centre - self.p;
        let extent = half + self.dp + PAD;
        let lo = delta - extent;
        let hi = delta + extent;
        let mut enter = 0f32;
        let mut leave = f32::INFINITY;
        for k in 0..3 {
            let a = self.d[k] - self.dd[k];
            let b = self.d[k] + self.dd[k];
            if lo[k] > 0. {
                if b <= 0. {
                    return false;
                }
                enter = enter.max(lo[k] / b);
            }
            if hi[k] < 0. {
                if a >= 0. {
                    return false;
                }
                enter = enter.max(hi[k] / a);
            }
            if a > 0. {
                leave = leave.min(hi[k] / a);
            }
            if b < 0. {
                leave = leave.min(lo[k] / b);
            }
        }
        enter <= leave
    }

    // Enclose distances to the ray lines using the central line as
    // witness. At its closest point every line deviates by at most
    // |dp| + |t| |dd|. For misses bound t by the farthest sphere point.
    pub fn misses_sphere(self, centre: Vec3, radius: f32) -> bool {
        let v = centre - self.p;
        let t = v.dot(self.d) / self.d.length_squared();
        let min_speed = (self.d.abs() - self.dd).max(Vec3::ZERO).length();
        if min_speed <= PAD {
            return false;
        }
        let r = radius + self.dp.length() + PAD;
        let spread = (v.length() + r) * self.dd.length() / min_speed;
        (v - t.max(0.) * self.d).length_squared() > (r + spread).powi(2)
    }

    // An entering face must face the entire origin box. For the room
    // use the inward normal instead. Project the full interval onto
    // that plane and require strict containment in both other axes.
    pub fn face(self, half: Vec3, inside: bool) -> Option<Plane> {
        for axis in 0..3 {
            let sign = self.d[axis].signum();
            let speed = self.d[axis].abs();
            let slow = speed - self.dd[axis];
            if slow <= PAD {
                continue;
            }
            let distance = if inside { half[axis] } else { -half[axis] } - sign * self.p[axis];
            if distance <= self.dp[axis] + PAD {
                continue;
            }
            let near = (distance - self.dp[axis]) / (speed + self.dd[axis]);
            let far = (distance + self.dp[axis]) / slow;
            let plane = Plane { axis, sign, near, far };
            let (p, r) = self.footprint(plane);
            if (0..3).all(|i| i == axis || p[i].abs() + r[i] < half[i] - PAD) {
                return Some(plane);
            }
        }
        None
    }

    pub fn footprint(self, plane: Plane) -> (Vec3, Vec3) {
        let t = (plane.near + plane.far) * 0.5;
        let dt = (plane.far - plane.near) * 0.5;
        (self.p + t * self.d, self.dp + dt * self.d.abs() + plane.far * self.dd + PAD)
    }

    pub fn reflected(self, plane: Plane) -> Self {
        let (mut p, mut dp) = self.footprint(plane);
        let mut d = self.d;
        let k = plane.axis;
        p[k] = plane.sign * (1. - super::OFFSET);
        dp[k] = PAD;
        d[k] = -d[k];
        Self { p, dp, d, dd: self.dd + PAD }
    }

    // A ball is convex. If even the widest member at the central
    // line's closest approach is inside, every member crosses it.
    pub fn sphere_entry(self, centre: Vec3, radius: f32) -> Option<f32> {
        let v = centre - self.p;
        let speed2 = self.d.length_squared();
        let t = v.dot(self.d) / speed2;
        // Shrink by the worst offset up to t. When the central line
        // enters this smaller ball, the entire bundle is inside the
        // original. That time bounds the latest possible first hit.
        let inner = radius - self.dp.length() - t * self.dd.length() - PAD;
        let disc = inner * inner - (v - t * self.d).length_squared();
        if t <= 0. || inner <= 0. || disc <= 0. {
            return None;
        }
        Some(t - (disc / speed2).sqrt() + PAD)
    }
}
