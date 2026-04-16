use crate::pyramid::Pyramid;
use std::collections::HashMap;

pub struct SeriesManager {
    series: HashMap<String, Pyramid>,
    n: usize,
    max_levels: usize,
}

impl SeriesManager {
    pub fn new(n: usize, max_levels: usize) -> Self {
        SeriesManager {
            series: HashMap::new(),
            n,
            max_levels,
        }
    }

    pub fn push(&mut self, name: &str, sample: f64) {
        let n = self.n;
        let max_levels = self.max_levels;
        self.series
            .entry(name.to_string())
            .or_insert_with(|| Pyramid::new(n, max_levels))
            .push(sample);
    }

    pub fn get(&self, name: &str) -> Option<&Pyramid> {
        self.series.get(name)
    }

    pub fn list(&self) -> Vec<String> {
        self.series.keys().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_creates_named_pyramid_on_first_use() {
        let mut m = SeriesManager::new(4, 4);
        m.push("mesh_size", 5.0);
        let p = m.get("mesh_size").expect("series exists");
        assert_eq!(p.tick(), 1);
    }

    #[test]
    fn list_returns_all_registered_names() {
        let mut m = SeriesManager::new(4, 4);
        m.push("a", 1.0);
        m.push("b", 2.0);
        let mut names = m.list();
        names.sort();
        assert_eq!(names, vec!["a", "b"]);
    }
}
