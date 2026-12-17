use ec_symbol::{Bounds, Point};

/// Maps world coordinates (millimetres, y down) to a viewport (y down).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Camera {
    /// World point shown at the viewport centre.
    pub center: Point,
    /// Viewport units per millimetre.
    pub zoom: f32,
    /// Viewport size.
    pub viewport: [f32; 2],
}

impl Camera {
    pub const MIN_ZOOM: f32 = 0.01;
    pub const MAX_ZOOM: f32 = 200.0;

    pub fn world_to_screen(&self, p: Point) -> Point {
        Point::new(
            (p.x - self.center.x) * self.zoom + self.viewport[0] / 2.0,
            (p.y - self.center.y) * self.zoom + self.viewport[1] / 2.0,
        )
    }

    pub fn screen_to_world(&self, p: Point) -> Point {
        Point::new(
            (p.x - self.viewport[0] / 2.0) / self.zoom + self.center.x,
            (p.y - self.viewport[1] / 2.0) / self.zoom + self.center.y,
        )
    }

    /// World area currently visible.
    pub fn visible_bounds(&self) -> Bounds {
        Bounds {
            min: self.screen_to_world(Point::new(0.0, 0.0)),
            max: self.screen_to_world(Point::new(self.viewport[0], self.viewport[1])),
        }
    }

    /// `[sx, sy, tx, ty]` such that clip-space position = world * s + t.
    pub fn clip_transform(&self) -> [f32; 4] {
        let sx = 2.0 * self.zoom / self.viewport[0];
        let sy = -2.0 * self.zoom / self.viewport[1];
        [sx, sy, -self.center.x * sx, -self.center.y * sy]
    }

    /// Zooms by `factor` keeping the world point under `screen` fixed.
    pub fn zoom_at(&mut self, screen: Point, factor: f32) {
        let anchor = self.screen_to_world(screen);
        self.zoom = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        let moved = self.screen_to_world(screen);
        self.center.x += anchor.x - moved.x;
        self.center.y += anchor.y - moved.y;
    }

    /// Moves the view by a viewport-space delta.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.center.x -= dx / self.zoom;
        self.center.y -= dy / self.zoom;
    }

    /// Shows `bounds` entirely, with a small margin.
    pub fn fit(&mut self, bounds: Bounds) {
        if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
            return;
        }
        self.center = bounds.center();
        let zoom_x = self.viewport[0] / bounds.width();
        let zoom_y = self.viewport[1] / bounds.height();
        self.zoom = (zoom_x.min(zoom_y) * 0.95).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        Camera {
            center: Point::new(100.0, 50.0),
            zoom: 4.0,
            viewport: [800.0, 600.0],
        }
    }

    #[test]
    fn screen_and_world_round_trip() {
        let c = camera();
        let p = Point::new(123.0, -7.5);
        let back = c.screen_to_world(c.world_to_screen(p));
        assert!((back.x - p.x).abs() < 1e-4 && (back.y - p.y).abs() < 1e-4);
        assert_eq!(c.world_to_screen(c.center), Point::new(400.0, 300.0));
    }

    #[test]
    fn clip_transform_matches_screen_mapping() {
        let c = camera();
        let [sx, sy, tx, ty] = c.clip_transform();
        let p = Point::new(110.0, 40.0);
        let s = c.world_to_screen(p);
        let clip = (p.x * sx + tx, p.y * sy + ty);
        assert!((clip.0 - (s.x / 400.0 - 1.0)).abs() < 1e-5);
        assert!((clip.1 - (1.0 - s.y / 300.0)).abs() < 1e-5);
    }

    #[test]
    fn zooming_keeps_the_anchor_fixed() {
        let mut c = camera();
        let screen = Point::new(200.0, 100.0);
        let before = c.screen_to_world(screen);
        c.zoom_at(screen, 2.5);
        let after = c.screen_to_world(screen);
        assert!((before.x - after.x).abs() < 1e-3 && (before.y - after.y).abs() < 1e-3);
        assert_eq!(c.zoom, 10.0);
    }
}
