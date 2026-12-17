use std::collections::HashMap;

use ec_symbol::{Bounds, Point};

/// Uniform grid over item bounds for viewport culling and hit testing.
#[derive(Clone, Debug)]
pub struct SpatialIndex {
    cell: f32,
    cells: HashMap<(i32, i32), Vec<usize>>,
    bounds: Vec<Bounds>,
}

impl SpatialIndex {
    pub fn new(cell: f32) -> Self {
        Self {
            cell,
            cells: HashMap::new(),
            bounds: Vec::new(),
        }
    }

    fn cell_range(&self, b: &Bounds) -> (i32, i32, i32, i32) {
        let f = |v: f32| (v / self.cell).floor() as i32;
        (f(b.min.x), f(b.min.y), f(b.max.x), f(b.max.y))
    }

    /// Adds an item and returns its index.
    pub fn insert(&mut self, bounds: Bounds) -> usize {
        let id = self.bounds.len();
        self.bounds.push(bounds);
        let (x0, y0, x1, y1) = self.cell_range(&bounds);
        for x in x0..=x1 {
            for y in y0..=y1 {
                self.cells.entry((x, y)).or_default().push(id);
            }
        }
        id
    }

    pub fn bounds(&self, id: usize) -> Bounds {
        self.bounds[id]
    }

    pub fn len(&self) -> usize {
        self.bounds.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bounds.is_empty()
    }

    /// Items whose bounds intersect `area`, in ascending order.
    pub fn query(&self, area: &Bounds) -> Vec<usize> {
        let (x0, y0, x1, y1) = self.cell_range(area);
        let cells = (i64::from(x1) - i64::from(x0) + 1) * (i64::from(y1) - i64::from(y0) + 1);
        let mut found: Vec<usize> = if cells as usize > self.cells.len() {
            self.cells.values().flatten().copied().collect()
        } else {
            (x0..=x1)
                .flat_map(|x| (y0..=y1).map(move |y| (x, y)))
                .filter_map(|c| self.cells.get(&c))
                .flatten()
                .copied()
                .collect()
        };
        found.sort_unstable();
        found.dedup();
        found.retain(|id| self.bounds[*id].intersects(area));
        found
    }

    /// The last inserted item containing `p` (drawn on top).
    pub fn hit(&self, p: Point) -> Option<usize> {
        let area = Bounds { min: p, max: p };
        self.query(&area)
            .into_iter()
            .rev()
            .find(|id| self.bounds[*id].contains(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds {
        Bounds {
            min: Point::new(x, y),
            max: Point::new(x + w, y + h),
        }
    }

    #[test]
    fn queries_and_hits() {
        let mut index = SpatialIndex::new(10.0);
        let a = index.insert(rect(0.0, 0.0, 5.0, 5.0));
        let b = index.insert(rect(3.0, 3.0, 30.0, 4.0));
        let c = index.insert(rect(-100.0, -100.0, 1.0, 1.0));
        assert_eq!(index.query(&rect(0.0, 0.0, 4.0, 4.0)), vec![a, b]);
        assert_eq!(index.query(&rect(20.0, 0.0, 1.0, 10.0)), vec![b]);
        assert_eq!(
            index.query(&rect(-1000.0, -1000.0, 2000.0, 2000.0)),
            vec![a, b, c]
        );
        assert_eq!(index.hit(Point::new(4.0, 4.0)), Some(b));
        assert_eq!(index.hit(Point::new(1.0, 1.0)), Some(a));
        assert_eq!(index.hit(Point::new(50.0, 50.0)), None);
    }
}
