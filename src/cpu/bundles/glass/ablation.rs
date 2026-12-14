// Hold band scheduling, coverage writes and counters fixed across the two
// searches. The ID image measures classification without material evaluation.
use super::*;
use crate::cpu::bundles::draw;
use std::time::Instant;

struct Trial<'a, const GROUP: bool, const PATH: bool>(&'a Bench);

impl<const GROUP: bool, const PATH: bool> Scene for Trial<'_, GROUP, PATH> {
    type Plan = Action;
    fn volume(&self, lo: Vec2, hi: Vec2) -> Volume {
        self.0.volume(lo, hi)
    }
    fn tiles(&self, size: usize) -> Tiles {
        self.0.tiles(size)
    }
    fn classify(&self, v: Volume, mask: &mut u32, stats: &mut Counts) -> Option<Action> {
        if GROUP {
            self.0.classify(v, mask, stats)
        } else {
            None
        }
    }
    fn refine(&self, plan: &Option<Action>) -> bool {
        GROUP && plan.is_none()
    }
    fn shade(&self, size: usize, i: usize, plan: Option<Action>, mask: u32, stats: &mut Counts) -> Vec3 {
        if PATH {
            return self.0.shade(size, i, plan, mask, stats);
        }
        let n = self.0.film.len() as u64;
        let id = match plan {
            Some(Action::Chart) => {
                stats.plane += n;
                None
            }
            Some(Action::Glass(id)) => {
                stats.curved += n;
                Some(id)
            }
            None => {
                stats.searches += n;
                let shift = film_shift(i);
                let xy = Vec2::new((i % size) as f32, (i / size) as f32);
                let mut sum = 0;
                for uv in &self.0.film {
                    let p = origin((xy + (*uv + shift).fract()) / size as f32);
                    sum += self.0.nearest(p, Vec3::NEG_Z, mask).map_or(0, |j| j + 1);
                }
                return Vec3::splat(sum as f32);
            }
        };
        Vec3::splat((id.map_or(0, |j| j + 1) * n as usize) as f32)
    }
}

fn pair<const PATH: bool>(bench: &Bench, size: usize, trial: usize) {
    let mut results = Vec::new();
    for group in [trial % 2 == 0, trial % 2 != 0] {
        let start = Instant::now();
        let (pixels, counts, coverage) =
            if group { draw(&Trial::<true, PATH>(bench), size) } else { draw(&Trial::<false, PATH>(bench), size) };
        let ms = start.elapsed().as_secs_f64() * 1000.;
        std::hint::black_box(coverage);
        if trial > 0 {
            println!("ablation,{trial},{PATH},{group},{ms:.3},{},{}", counts.searches, counts.secondary);
        }
        results.push((pixels, counts.secondary));
    }
    assert_eq!(results[0], results[1]);
}

#[test]
#[ignore = "timed glass first-hit and full-path comparison"]
fn glass_ablation() {
    let bench = Bench::new(256);
    for trial in 0..=8 {
        pair::<false>(&bench, 384, trial);
        pair::<true>(&bench, 384, trial);
    }
}
