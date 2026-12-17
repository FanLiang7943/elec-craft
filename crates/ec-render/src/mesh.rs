use ec_symbol::{Point, Shape, Symbol};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const WHITE: Color = Color::rgb(255, 255, 255);
    pub const BLACK: Color = Color::rgb(0, 0, 0);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn to_array(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

/// A mesh vertex in world coordinates (millimetres) with a straight-alpha color.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub color: [u8; 4],
}

/// Indexed triangle list.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// Segments used to approximate a circle.
const CIRCLE_SEGMENTS: usize = 24;

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    fn quad(&mut self, corners: [Point; 4], color: Color) {
        let base = self.vertices.len() as u32;
        self.vertices.extend(corners.iter().map(|p| Vertex {
            pos: [p.x, p.y],
            color: color.to_array(),
        }));
        self.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// A straight stroke with square caps.
    pub fn line(&mut self, from: Point, to: Point, width: f32, color: Color) {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let len = (dx * dx + dy * dy).sqrt();
        if len == 0.0 {
            return;
        }
        let h = width / 2.0;
        let (ux, uy) = (dx / len * h, dy / len * h);
        let (nx, ny) = (-uy, ux);
        let a = Point::new(from.x - ux, from.y - uy);
        let b = Point::new(to.x + ux, to.y + uy);
        self.quad(
            [
                Point::new(a.x + nx, a.y + ny),
                Point::new(b.x + nx, b.y + ny),
                Point::new(b.x - nx, b.y - ny),
                Point::new(a.x - nx, a.y - ny),
            ],
            color,
        );
    }

    pub fn rect_outline(&mut self, min: Point, max: Point, width: f32, color: Color) {
        let corners = [min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)];
        for i in 0..4 {
            self.line(corners[i], corners[(i + 1) % 4], width, color);
        }
    }

    pub fn filled_rect(&mut self, min: Point, max: Point, color: Color) {
        self.quad(
            [min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)],
            color,
        );
    }

    pub fn circle_outline(&mut self, center: Point, radius: f32, width: f32, color: Color) {
        let (inner, outer) = (radius - width / 2.0, radius + width / 2.0);
        let at = |i: usize, r: f32| {
            let angle = i as f32 / CIRCLE_SEGMENTS as f32 * std::f32::consts::TAU;
            Point::new(center.x + r * angle.cos(), center.y + r * angle.sin())
        };
        for i in 0..CIRCLE_SEGMENTS {
            self.quad(
                [
                    at(i, outer),
                    at(i + 1, outer),
                    at(i + 1, inner),
                    at(i, inner),
                ],
                color,
            );
        }
    }

    /// Strokes all shapes of a symbol placed at `origin`.
    pub fn symbol(&mut self, symbol: &Symbol, origin: Point, width: f32, color: Color) {
        let at = |p: Point| Point::new(origin.x + p.x, origin.y + p.y);
        for shape in &symbol.shapes {
            match shape {
                Shape::Line { from, to } => self.line(at(*from), at(*to), width, color),
                Shape::Rect { min, max } => self.rect_outline(at(*min), at(*max), width, color),
                Shape::Circle { center, radius } => {
                    self.circle_outline(at(*center), *radius, width, color)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_become_two_triangles_with_square_caps() {
        let mut mesh = Mesh::default();
        mesh.line(
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            2.0,
            Color::BLACK,
        );
        assert_eq!(mesh.triangle_count(), 2);
        let xs: Vec<f32> = mesh.vertices.iter().map(|v| v.pos[0]).collect();
        assert_eq!(xs.iter().cloned().fold(f32::MAX, f32::min), -1.0);
        assert_eq!(xs.iter().cloned().fold(f32::MIN, f32::max), 11.0);
    }

    #[test]
    fn zero_length_lines_are_skipped() {
        let mut mesh = Mesh::default();
        mesh.line(
            Point::new(1.0, 1.0),
            Point::new(1.0, 1.0),
            2.0,
            Color::BLACK,
        );
        assert_eq!(mesh.triangle_count(), 0);
    }
}
