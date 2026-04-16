use serde::Serialize;

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize)]
pub struct Stats {
    pub mean: f64,
    pub min: f64,
    pub max: f64,
    pub m2: f64,
}

impl Stats {
    pub fn from_sample(v: f64) -> Self {
        Stats {
            mean: v,
            min: v,
            max: v,
            m2: 0.0,
        }
    }

    pub fn merge(a: &Stats, b: &Stats, n: u64) -> Self {
        let delta = b.mean - a.mean;
        Stats {
            mean: (a.mean + b.mean) * 0.5,
            min: a.min.min(b.min),
            max: a.max.max(b.max),
            m2: a.m2 + b.m2 + delta * delta * (n as f64) * 0.5,
        }
    }

    pub fn variance(&self, level: u32) -> f64 {
        self.m2 / (1u64 << level) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_sample_initializes_all_fields() {
        let s = Stats::from_sample(7.0);
        assert_eq!(s.mean, 7.0);
        assert_eq!(s.min, 7.0);
        assert_eq!(s.max, 7.0);
        assert_eq!(s.m2, 0.0);
    }

    #[test]
    fn merge_two_singletons_computes_mean_minmax_m2() {
        let a = Stats::from_sample(2.0);
        let b = Stats::from_sample(4.0);
        let m = Stats::merge(&a, &b, 1);
        assert_eq!(m.mean, 3.0);
        assert_eq!(m.min, 2.0);
        assert_eq!(m.max, 4.0);
        // delta=2, parallel-form m2 = 0+0 + 2*2*1*0.5 = 2
        assert_eq!(m.m2, 2.0);
    }

    #[test]
    fn merge_equal_size_groups_matches_brute_force_mean() {
        let s1 = Stats::merge(&Stats::from_sample(1.0), &Stats::from_sample(3.0), 1);
        let s2 = Stats::merge(&Stats::from_sample(5.0), &Stats::from_sample(7.0), 1);
        let merged = Stats::merge(&s1, &s2, 2);
        assert_eq!(merged.mean, 4.0); // (1+3+5+7)/4
        assert_eq!(merged.min, 1.0);
        assert_eq!(merged.max, 7.0);
    }

    #[test]
    fn variance_divides_m2_by_2_to_the_level() {
        let s = Stats {
            mean: 0.0,
            min: 0.0,
            max: 0.0,
            m2: 8.0,
        };
        assert_eq!(s.variance(0), 8.0);
        assert_eq!(s.variance(3), 1.0);
    }
}
