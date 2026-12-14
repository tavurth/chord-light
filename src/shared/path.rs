//! Common film sampling and path walk. The reference always searches the
//! BVH. Beam plans and precomputed transfers can skip work in the CPU solver.
use crate::{
    cpu::shells::transfer,
    scene::{medium::Rng, studio::origin},
    shared::counts::Counts,
    shared::{
        sampling::{film_shift, BOUNCES},
        shells::{split, Plan, Ray, Step, View, NONE},
    },
};
use glam::{Vec2, Vec3};

impl View<'_> {
    pub(crate) fn pixel(&self, size: usize, i: usize, plan: &Plan, counts: &mut Counts) -> Vec3 {
        use transfer::Method;
        match self.method {
            Method::Sample => self.samples::<false>(size, i, plan, counts, None),
            Method::Integrate => self.samples::<true>(size, i, plan, counts, None),
            Method::Reuse => self.samples::<true>(size, i, plan, counts, Some(&mut transfer::Cache::default())),
        }
    }

    // Camera rays stratify the first interface. Bake rays start just
    // after an interior scatter, with one interface already consumed.
    // Return the depth at escape so one walk serves every shorter budget.
    pub(crate) fn trace(
        &self,
        ray: Ray,
        first: Option<f32>,
        rng: Rng,
        plan: &Plan,
        counts: &mut Counts,
    ) -> (Vec3, usize) {
        self.walk::<false>(ray, first, rng, plan, counts, None)
    }

    fn walk<const INTEGRATE: bool>(
        &self,
        mut ray: Ray,
        first: Option<f32>,
        mut rng: Rng,
        plan: &Plan,
        counts: &mut Counts,
        mut cache: Option<&mut transfer::Cache>,
    ) -> (Vec3, usize) {
        let mut sum = Vec3::ZERO;
        let mut inside = first.is_none();
        let mut skip = NONE;
        let mut gain = Vec3::ONE;
        let mut slot = 0;
        let mut surfaces = usize::from(inside);
        loop {
            let step = plan.get(slot).copied().unwrap_or(Step::Search);
            if surfaces > 0 {
                counts.secondary += 1;
                counts.shared_secondary += u64::from(matches!(step, Step::Face(_) | Step::Studio));
                counts.secondary_lists += u64::from(matches!(step, Step::Candidates(_)));
            }
            let mesh = &self.bench.mesh;
            let hit = match step {
                Step::Studio => None,
                Step::Face(id) => Some((id, mesh.faces[id].distance(ray))),
                Step::Candidates(ids) => mesh.nearest_in(ray, &ids),
                // Grid traversal starts in the cube. An orbit camera
                // starts outside, so unresolved primaries use the BVH.
                Step::Search if surfaces == 0 && self.bench.camera.is_some() => mesh.nearest(ray, inside, skip),
                Step::Search => match self.grid {
                    Some(grid) => grid.walk(mesh, ray, inside, skip, counts),
                    None => mesh.nearest(ray, inside, skip),
                },
            };
            let Some((id, t)) = hit else {
                return (if inside { sum } else { sum + gain * (self.bench.lighting)(ray) }, surfaces);
            };
            if inside {
                if let Some(albedo) = self.albedo {
                    let collision = if INTEGRATE {
                        if surfaces == BOUNCES - 1 {
                            return (sum, surfaces);
                        }
                        let segment = transfer::Segment {
                            ray,
                            length: t,
                            used: surfaces,
                            entry: skip,
                            exit: id,
                            medium: &self.bench.field,
                            light: self.light.unwrap(),
                        };
                        let (transfer, event) = segment.integrate(&mut rng, cache.as_deref_mut(), counts);
                        sum += gain * albedo * transfer.source;
                        gain *= transfer.through;
                        event
                    } else {
                        self.bench.field.collision(ray, t, &mut rng)
                    };
                    if let Some(p) = collision {
                        counts.collisions += 1;
                        gain *= albedo;
                        if gain == Vec3::ZERO {
                            return (sum, surfaces);
                        }
                        if !INTEGRATE {
                            if let Some(rgb) = self.light.and_then(|field| field.sample(p, surfaces)) {
                                counts.light_lookups += 1;
                                return (gain * rgb, surfaces);
                            }
                        }
                        ray = Ray { p, d: rng.isotropic() };
                        skip = NONE;
                        slot = plan.len();
                        continue;
                    }
                }
            }
            surfaces += 1;
            if surfaces >= BOUNCES {
                return (sum, surfaces);
            }
            let interface = split(ray.d, mesh.faces[id].normal, inside);
            ray.p = ray.at(t);
            skip = id;
            // Sample one Fresnel branch with its power as probability.
            // All completed paths begin and end in air.
            slot = slot * 2 + 1;
            if let Some(dir) = interface.transmitted {
                let choice = if surfaces == 1 { first.unwrap() } else { rng.next() };
                if choice >= interface.reflectance {
                    ray.d = dir;
                    inside = !inside;
                    slot += 1;
                    continue;
                }
            }
            ray.d = interface.reflected;
        }
    }

    fn samples<const INTEGRATE: bool>(
        &self,
        size: usize,
        i: usize,
        plan: &Plan,
        counts: &mut Counts,
        mut cache: Option<&mut transfer::Cache>,
    ) -> Vec3 {
        let shift = film_shift(i);
        let xy = Vec2::new((i % size) as f32, (i / size) as f32);
        let mut rgb = Vec3::ZERO;
        let phase = Rng(i as u32).next();
        for (j, uv) in self.bench.film.iter().enumerate() {
            let p = origin((xy + (*uv + shift).fract()) / size as f32);
            let seed = (i as u32).wrapping_mul(0x85ebca6b) ^ (j as u32).wrapping_mul(0xc2b2ae35);
            // Stratify the first Fresnel choice separately from the film.
            let first = (phase + (j as f32 / self.bench.film.len() as f32)).fract();
            rgb += self
                .walk::<INTEGRATE>(self.bench.camera_ray(p), Some(first), Rng(seed), plan, counts, cache.as_deref_mut())
                .0;
        }
        rgb / self.bench.film.len() as f32
    }
}
