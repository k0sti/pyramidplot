use crate::stats::Stats;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct PathPoint {
    pub age: f64,
    #[serde(flatten)]
    pub stats: Stats,
    pub level: u32,
}

pub struct Pyramid {
    levels: Vec<Vec<Stats>>,
    heads: Vec<usize>,
    counts: Vec<usize>,
    n: usize,
    tick: u64,
    max_levels: usize,
}

impl Pyramid {
    /// `max_levels = 0` is treated as "uncapped cascade" (legacy shape); prefer > 0.
    pub fn new(n: usize, max_levels: usize) -> Self {
        Pyramid {
            levels: Vec::new(),
            heads: Vec::new(),
            counts: Vec::new(),
            n,
            tick: 0,
            max_levels,
        }
    }

    pub fn push(&mut self, sample: f64) {
        self.ensure_level(0);
        self.write(0, Stats::from_sample(sample));
        self.tick += 1;

        let raw_depth = self.tick.trailing_zeros() as usize;
        let depth = if self.max_levels > 0 {
            raw_depth.min(self.max_levels - 1)
        } else {
            raw_depth
        };

        for l in 1..=depth {
            self.ensure_level(l);
            let child_ring = &self.levels[l - 1];
            if child_ring.len() < 2 {
                break;
            }
            let child_head = self.heads[l - 1];
            let child_n = child_ring.len();
            let prev = child_ring[(child_head + child_n - 1) % child_n];
            let curr = child_ring[child_head];
            let n_child = 1u64 << (l - 1);
            let merged = Stats::merge(&prev, &curr, n_child);
            self.write(l, merged);
        }
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn num_levels(&self) -> usize {
        self.levels.len()
    }

    pub fn count(&self, level: usize) -> usize {
        self.counts.get(level).copied().unwrap_or(0)
    }

    pub fn newest(&self, level: usize) -> Option<Stats> {
        let count = self.counts.get(level).copied()?;
        if count == 0 {
            return None;
        }
        let head = self.heads[level];
        Some(self.levels[level][head])
    }

    fn ensure_level(&mut self, l: usize) {
        while l >= self.levels.len() {
            self.levels.push(Vec::with_capacity(self.n));
            self.heads.push(0);
            self.counts.push(0);
        }
    }

    fn write(&mut self, l: usize, stats: Stats) {
        let ring = &mut self.levels[l];
        if ring.len() < self.n {
            ring.push(stats);
            self.heads[l] = ring.len() - 1;
            self.counts[l] = ring.len();
        } else {
            self.heads[l] = (self.heads[l] + 1) % self.n;
            ring[self.heads[l]] = stats;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_is_empty() {
        let p = Pyramid::new(4, 4);
        assert_eq!(p.tick(), 0);
        assert_eq!(p.num_levels(), 0);
    }

    #[test]
    fn push_one_sample_creates_l0_with_one_slot() {
        let mut p = Pyramid::new(4, 4);
        p.push(5.0);
        assert_eq!(p.tick(), 1);
        assert_eq!(p.num_levels(), 1);
        assert_eq!(p.count(0), 1);
        let s = p.newest(0).unwrap();
        assert_eq!(s.mean, 5.0);
    }

    #[test]
    fn push_two_samples_cascades_to_l1() {
        let mut p = Pyramid::new(4, 4);
        p.push(2.0);
        p.push(4.0);
        assert_eq!(p.tick(), 2);
        assert_eq!(p.count(0), 2);
        assert_eq!(p.count(1), 1);
        let s = p.newest(1).unwrap();
        assert_eq!(s.mean, 3.0);
        assert_eq!(s.min, 2.0);
        assert_eq!(s.max, 4.0);
    }

    #[test]
    fn push_four_samples_cascades_to_l2() {
        let mut p = Pyramid::new(4, 4);
        for v in [1.0, 3.0, 5.0, 7.0] {
            p.push(v);
        }
        assert_eq!(p.count(0), 4);
        assert_eq!(p.count(1), 2);
        assert_eq!(p.count(2), 1);
        assert_eq!(p.newest(2).unwrap().mean, 4.0);
    }

    #[test]
    fn push_more_than_n_wraps_l0_ring() {
        let mut p = Pyramid::new(4, 8);
        for v in 0..6 {
            p.push(v as f64);
        }
        assert_eq!(p.count(0), 4); // ring saturated at N
                                   // newest is the last sample pushed
        assert_eq!(p.newest(0).unwrap().mean, 5.0);
    }

    #[test]
    fn cascade_after_l0_wraps_reads_modular_prev() {
        let mut p = Pyramid::new(4, 4);
        for v in 0..10 {
            p.push(v as f64);
        }
        // tick=10 (trailing_zeros=1) cascades to L1 this push.
        // L0 post-wrap: slots [8, 9, 6, 7], head=1. prev=L0[0]=8, curr=L0[1]=9.
        let s = p.newest(1).unwrap();
        assert_eq!(s.mean, 8.5);
        assert_eq!(s.min, 8.0);
        assert_eq!(s.max, 9.0);
    }

    #[test]
    fn max_levels_caps_cascade_depth() {
        let mut p = Pyramid::new(4, 2);
        for v in 0..8 {
            p.push(v as f64);
        }
        // Without cap we'd cascade to L3; capped at max_levels-1 = 1
        assert_eq!(p.num_levels(), 2);
    }
}
