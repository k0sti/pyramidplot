//! Statistics over time buckets, kept in files (Sensoroid's `FORMAT.md`).
//!
//! `Pyramid` counts samples and lives in memory. Here a bucket is a stretch of
//! time, 2^level seconds from 1970 UTC, so gaps stay gaps, late readings land
//! in their own time, and every bucket knows how many readings it holds.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Buckets in one file.
pub const CHUNK: u64 = 1024;
/// The levels that are stored; the ones between are merged from pairs by the reader.
pub const LEVELS: [u32; 8] = [4, 6, 8, 10, 12, 14, 16, 18];
pub const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bucket {
    pub n: u64,
    pub mean: f64,
    pub min: f64,
    pub max: f64,
    /// Sum of squared differences from the mean.
    pub m2: f64,
}

impl Bucket {
    pub fn of(v: f64) -> Self {
        Bucket { n: 1, mean: v, min: v, max: v, m2: 0.0 }
    }

    /// Both buckets' readings together. They may hold different numbers of readings.
    pub fn merge(&self, b: &Bucket) -> Self {
        let n = self.n + b.n;
        let d = b.mean - self.mean;
        let share = b.n as f64 / n as f64;
        Bucket {
            n,
            mean: self.mean + d * share,
            min: self.min.min(b.min),
            max: self.max.max(b.max),
            m2: self.m2 + b.m2 + d * d * self.n as f64 * share,
        }
    }

    pub fn variance(&self) -> f64 {
        self.m2 / self.n as f64
    }
}

/// The bucket at `level` that holds the time `ms`.
pub fn bucket_at(level: u32, ms: u64) -> u64 {
    (ms / 1000) >> level
}

/// The times `[from, to)` in milliseconds that a chunk covers.
pub fn chunk_span_ms(level: u32, chunk: u64) -> (u64, u64) {
    let len = (CHUNK << level) * 1000;
    (chunk * len, (chunk + 1) * len)
}

/// One series in a file: a value in each list for every bucket that has readings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Columns {
    /// Place in the chunk, 0 to 1023, ascending.
    pub i: Vec<u32>,
    pub n: Vec<u64>,
    pub mean: Vec<f64>,
    pub min: Vec<f64>,
    pub max: Vec<f64>,
    pub m2: Vec<f64>,
}

/// About seven digits: more only makes the files longer.
fn short(v: f64) -> f64 {
    let s = v as f32;
    if s.is_finite() { s.to_string().parse().unwrap_or(v) } else { v }
}

impl Columns {
    fn push(&mut self, i: u32, b: &Bucket) {
        self.i.push(i);
        self.n.push(b.n);
        self.mean.push(short(b.mean));
        self.min.push(b.min);
        self.max.push(b.max);
        self.m2.push(short(b.m2));
    }

    fn valid(&self) -> bool {
        let len = self.i.len();
        [self.n.len(), self.mean.len(), self.min.len(), self.max.len(), self.m2.len()].iter().all(|&l| l == len)
            && self.i.windows(2).all(|w| w[0] < w[1])
            && self.i.last().is_none_or(|&i| (i as u64) < CHUNK)
            && self.n.iter().all(|&n| n > 0)
    }

    /// The buckets with their place in the chunk.
    pub fn buckets(&self) -> impl Iterator<Item = (u32, Bucket)> + '_ {
        (0..self.i.len()).map(|k| {
            (self.i[k], Bucket { n: self.n[k], mean: self.mean[k], min: self.min[k], max: self.max[k], m2: self.m2[k] })
        })
    }
}

/// One file of the pyramid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chunk {
    pub v: u32,
    pub level: u32,
    pub chunk: u64,
    pub series: BTreeMap<String, Columns>,
}

impl Chunk {
    fn from_buckets(level: u32, chunk: u64, series: BTreeMap<String, BTreeMap<u32, Bucket>>) -> Self {
        let series = series
            .into_iter()
            .map(|(name, buckets)| {
                let mut c = Columns::default();
                for (i, b) in &buckets {
                    c.push(*i, b);
                }
                (name, c)
            })
            .collect();
        Chunk { v: VERSION, level, chunk, series }
    }

    /// From readings `(series, time in ms, value)`. Readings outside the chunk's
    /// time are left out. The same readings in the same order give the same chunk.
    pub fn from_readings<'a>(level: u32, chunk: u64, readings: impl IntoIterator<Item = (&'a str, u64, f64)>) -> Self {
        let mut series: BTreeMap<String, BTreeMap<u32, Bucket>> = BTreeMap::new();
        for (name, ms, v) in readings {
            let at = bucket_at(level, ms);
            if at / CHUNK == chunk && v.is_finite() {
                add(&mut series, name, (at % CHUNK) as u32, Bucket::of(v));
            }
        }
        Self::from_buckets(level, chunk, series)
    }

    /// From chunks of a finer level, given in ascending order. Buckets outside this chunk are left out.
    pub fn from_finer<'a>(level: u32, chunk: u64, finer: impl IntoIterator<Item = &'a Chunk>) -> Self {
        let mut series: BTreeMap<String, BTreeMap<u32, Bucket>> = BTreeMap::new();
        for f in finer.into_iter().filter(|f| f.level < level) {
            for (name, columns) in &f.series {
                for (i, b) in columns.buckets() {
                    let at = (f.chunk * CHUNK + i as u64) >> (level - f.level);
                    if at / CHUNK == chunk {
                        add(&mut series, name, (at % CHUNK) as u32, b);
                    }
                }
            }
        }
        Self::from_buckets(level, chunk, series)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a chunk is always valid JSON")
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let c: Chunk = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if c.v != VERSION {
            return Err(format!("unknown version {}", c.v));
        }
        match c.series.iter().find(|(_, s)| !s.valid()) {
            Some((name, _)) => Err(format!("broken series {name}")),
            None => Ok(c),
        }
    }
}

fn add(series: &mut BTreeMap<String, BTreeMap<u32, Bucket>>, name: &str, i: u32, b: Bucket) {
    if !series.contains_key(name) {
        series.insert(name.to_string(), BTreeMap::new());
    }
    let buckets = series.get_mut(name).expect("inserted above");
    buckets.entry(i).and_modify(|have| *have = have.merge(&b)).or_insert(b);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brute(v: &[f64]) -> Bucket {
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        Bucket {
            n: v.len() as u64,
            mean,
            min: v.iter().copied().fold(f64::INFINITY, f64::min),
            max: v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            m2: v.iter().map(|x| (x - mean).powi(2)).sum(),
        }
    }

    fn close(a: &Bucket, b: &Bucket) {
        assert_eq!((a.n, a.min, a.max), (b.n, b.min, b.max));
        assert!((a.mean - b.mean).abs() < 1e-4, "{a:?} {b:?}");
        assert!((a.m2 - b.m2).abs() < 1e-3, "{a:?} {b:?}");
    }

    #[test]
    fn merge_weighs_by_the_number_of_readings() {
        let v = [1.0, 2.0, 4.0, 8.0, 100.0];
        close(&brute(&v[..4]).merge(&brute(&v[4..])), &brute(&v));
        close(&brute(&v[..1]).merge(&brute(&v[1..])), &brute(&v));
    }

    #[test]
    fn a_gap_leaves_buckets_out_instead_of_moving_time() {
        let from = chunk_span_ms(4, 7).0;
        let c = Chunk::from_readings(4, 7, [("temp", from, 1.0), ("temp", from + 15_999, 3.0), ("temp", from + 160_000, 5.0)]);
        assert_eq!(c.series["temp"].i, [0, 10]);
        assert_eq!(c.series["temp"].n, [2, 1]);
        assert_eq!(c.series["temp"].mean, [2.0, 5.0]);
    }

    #[test]
    fn readings_of_other_chunks_are_left_out() {
        let (from, to) = chunk_span_ms(4, 7);
        let c = Chunk::from_readings(4, 7, [("t", from - 1, 1.0), ("t", from, 2.0), ("t", to - 1, 3.0), ("t", to, 4.0)]);
        assert_eq!(c.series["t"].i, [0, 1023]);
    }

    #[test]
    fn a_coarser_chunk_matches_the_readings() {
        let from = chunk_span_ms(6, 3).0;
        let readings: Vec<(&str, u64, f64)> = (0..3000u64)
            .filter(|k| k % 7 != 0 && !(500..900).contains(k))
            .map(|k| ("t", from + k * 10_000, 20.0 + (k as f64 / 50.0).sin()))
            .collect();
        let finer: Vec<Chunk> = (12..16).map(|c| Chunk::from_readings(4, c, readings.iter().copied())).collect();
        let merged = Chunk::from_finer(6, 3, &finer);
        let direct = Chunk::from_readings(6, 3, readings.iter().copied());
        assert_eq!(merged.series["t"].i, direct.series["t"].i);
        for ((_, a), (_, b)) in merged.series["t"].buckets().zip(direct.series["t"].buckets()) {
            close(&a, &b);
        }
    }

    #[test]
    fn a_file_reads_back_exactly() {
        let readings: Vec<(&str, u64, f64)> = (0..500u64).map(|k| ("t", k * 3_000, (k as f64).sqrt() / 3.0)).collect();
        let c = Chunk::from_readings(4, 0, readings);
        assert_eq!(Chunk::from_json(&c.to_json()).unwrap(), c);
    }

    #[test]
    fn broken_files_are_refused() {
        let file = |s: &str| format!(r#"{{"v":1,"level":4,"chunk":0,"series":{{"t":{s}}}}}"#);
        let ok = file(r#"{"i":[0,2],"n":[1,1],"mean":[1,1],"min":[1,1],"max":[1,1],"m2":[0,0]}"#);
        assert!(Chunk::from_json(&ok).is_ok());
        for bad in [
            ok.replace(r#""n":[1,1]"#, r#""n":[1]"#),
            ok.replace(r#""n":[1,1]"#, r#""n":[1,0]"#),
            ok.replace("[0,2]", "[2,0]"),
            ok.replace("[0,2]", "[0,1024]"),
            ok.replace(r#""v":1"#, r#""v":2"#),
        ] {
            assert!(Chunk::from_json(&bad).is_err(), "{bad}");
        }
    }
}
