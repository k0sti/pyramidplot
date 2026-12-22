pub mod buckets;
pub mod pyramid;
pub mod series;
pub mod stats;

pub use pyramid::{PathPoint, Pyramid};
pub use series::SeriesManager;
pub use stats::Stats;

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct WasmSeriesManager {
    inner: SeriesManager,
}

#[wasm_bindgen]
impl WasmSeriesManager {
    #[wasm_bindgen(constructor)]
    pub fn new(n: usize, max_levels: usize) -> Self {
        WasmSeriesManager {
            inner: SeriesManager::new(n, max_levels),
        }
    }

    pub fn push(&mut self, name: &str, value: f64) {
        self.inner.push(name, value);
    }

    /// Returns JSON: [{ age, mean, min, max, m2, level }, ...] oldest-first.
    pub fn build_path(&self, name: &str, dt: f64, plot_width: f64) -> String {
        match self.inner.get(name) {
            Some(p) => {
                let path = p.build_path(dt, plot_width);
                serde_json::to_string(&path).unwrap_or_else(|_| "[]".to_string())
            }
            None => "[]".to_string(),
        }
    }

    /// Returns JSON: ["name1", "name2", ...]
    pub fn list_series(&self) -> String {
        serde_json::to_string(&self.inner.list()).unwrap_or_else(|_| "[]".to_string())
    }

    /// Returns JSON: { tick, num_levels, counts: [n0, n1, ...] }
    pub fn stats(&self, name: &str) -> String {
        let Some(p) = self.inner.get(name) else {
            return "null".to_string();
        };
        let counts: Vec<usize> = (0..p.num_levels()).map(|l| p.count(l)).collect();
        serde_json::json!({
            "tick": p.tick(),
            "num_levels": p.num_levels(),
            "counts": counts,
        })
        .to_string()
    }
}
