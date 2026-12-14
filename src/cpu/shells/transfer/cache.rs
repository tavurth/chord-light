//! Bounded directional transfer cache scoped to one pixel. Store a
//! composed integral between two actual mesh hits and the prefix at
//! each uncovered interval. Never cache a random scattering decision.
use super::{Segment, Transfer, Vec3, SCALE};

const GAPS: usize = 10;
// Keep rare later bounces from evicting frequently used first chords.
const BANKS: usize = 8;
const WAYS: usize = 6;

fn bank(entry: usize, exit: usize, used: usize) -> usize {
    (entry ^ exit.rotate_left(1) ^ used) % BANKS
}
const RADIUS: f32 = 1. / (16. * SCALE);

#[derive(Clone, Copy)]
struct Gap {
    start: f32,
    end: f32,
    depth: f32,
    prefix: Transfer,
}

pub(super) struct Record {
    entry: usize,
    exit: usize,
    used: usize,
    start: Vec3,
    finish: Vec3,
    direction: Vec3,
    length: f32,
    gaps: [Gap; GAPS],
    count: usize,
    total: Transfer,
}

impl Record {
    pub fn new(s: &Segment) -> Self {
        Self {
            entry: s.entry,
            exit: s.exit,
            used: s.used,
            start: s.ray.p,
            finish: s.ray.at(s.length),
            direction: s.ray.d,
            length: s.length,
            gaps: [Gap { start: 0., end: 0., depth: 0., prefix: Transfer::IDENTITY }; GAPS],
            count: 0,
            total: Transfer::IDENTITY,
        }
    }

    pub fn gap(&mut self, start: f32, end: f32, depth: f32, prefix: Transfer) -> bool {
        if self.count == GAPS {
            return false;
        }
        self.gaps[self.count] = Gap { start, end, depth, prefix };
        self.count += 1;
        true
    }

    fn matches(&self, s: &Segment) -> bool {
        // Matching direction and nearby endpoints bound displacement
        // everywhere on the chord. Keep different shells and budgets apart.
        self.entry == s.entry
            && self.exit == s.exit
            && self.used == s.used
            && self.direction == s.ray.d
            && self.start.distance_squared(s.ray.p) <= RADIUS * RADIUS
            && self.finish.distance_squared(s.ray.at(s.length)) <= RADIUS * RADIUS
    }

    pub fn evaluate(&self, s: &Segment, mut tau: f32) -> (Transfer, Option<Vec3>) {
        let ratio = s.length / self.length;
        for g in &self.gaps[..self.count] {
            let depth = g.depth * ratio;
            if tau < depth {
                let t = g.start + (g.end - g.start) * (tau / depth);
                return (g.prefix, Some(s.ray.at(t * ratio)));
            }
            tau -= depth;
        }
        (self.total, None)
    }
}

#[derive(Default)]
pub(crate) struct Cache {
    slots: [[Option<Record>; WAYS]; BANKS],
    cursor: [usize; BANKS],
}

impl Cache {
    pub(super) fn find(&self, s: &Segment) -> Option<&Record> {
        self.slots[bank(s.entry, s.exit, s.used)].iter().flatten().find(|r| r.matches(s))
    }

    pub(super) fn store(&mut self, mut record: Record, total: Transfer) {
        if total.through == 1. {
            return;
        }
        record.total = total;
        let i = bank(record.entry, record.exit, record.used);
        self.slots[i][self.cursor[i]] = Some(record);
        self.cursor[i] = (self.cursor[i] + 1) % WAYS;
    }
}
