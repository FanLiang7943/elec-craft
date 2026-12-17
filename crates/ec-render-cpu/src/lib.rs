//! CPU reference renderer: rasterizes `ec-render` meshes with the same rules
//! as GPU hardware (sampling at pixel centres, top-left fill rule, straight
//! alpha blending), so GPU output can be verified against it.

use ec_render::{Camera, Color, Image, Mesh, Point};

/// Renders `mesh` into a `width` × `height` image; the camera viewport is
/// taken to be the image size.
pub fn render(mesh: &Mesh, camera: &Camera, width: u32, height: u32, background: Color) -> Image {
    let camera = Camera {
        viewport: [width as f32, height as f32],
        ..*camera
    };
    let mut image = Image::new(width, height, background);
    for tri in mesh.indices.as_chunks::<3>().0 {
        let vertex = |k: usize| &mesh.vertices[tri[k] as usize];
        let corners = [0, 1, 2].map(|k| {
            let v = vertex(k);
            let s = camera.world_to_screen(Point::new(v.pos[0], v.pos[1]));
            (f64::from(s.x), f64::from(s.y))
        });
        let colors = [0, 1, 2].map(|k| vertex(k).color);
        fill_triangle(&mut image, corners, colors);
    }
    image
}

fn edge(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> f64 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

/// Top-left rule for a triangle with positive area in y-down coordinates.
fn is_top_left(a: (f64, f64), b: (f64, f64)) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    (dy == 0.0 && dx > 0.0) || dy < 0.0
}

fn fill_triangle(image: &mut Image, mut p: [(f64, f64); 3], mut c: [[u8; 4]; 3]) {
    let mut area = edge(p[0], p[1], p[2]);
    if area == 0.0 {
        return;
    }
    if area < 0.0 {
        p.swap(1, 2);
        c.swap(1, 2);
        area = -area;
    }
    let (w, h) = (f64::from(image.width), f64::from(image.height));
    let min_x = p
        .iter()
        .map(|q| q.0)
        .fold(f64::MAX, f64::min)
        .floor()
        .max(0.0);
    let max_x = p.iter().map(|q| q.0).fold(f64::MIN, f64::max).ceil().min(w);
    let min_y = p
        .iter()
        .map(|q| q.1)
        .fold(f64::MAX, f64::min)
        .floor()
        .max(0.0);
    let max_y = p.iter().map(|q| q.1).fold(f64::MIN, f64::max).ceil().min(h);
    if min_x >= max_x || min_y >= max_y {
        return;
    }
    let edges = [(1, 2), (2, 0), (0, 1)];
    let top_left = edges.map(|(i, j)| is_top_left(p[i], p[j]));
    for y in min_y as u32..max_y as u32 {
        for x in min_x as u32..max_x as u32 {
            let s = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let mut weights = [0.0; 3];
            let mut inside = true;
            for (k, (i, j)) in edges.iter().enumerate() {
                let e = edge(p[*i], p[*j], s);
                if e < 0.0 || (e == 0.0 && !top_left[k]) {
                    inside = false;
                    break;
                }
                weights[k] = e / area;
            }
            if inside {
                let src: [f64; 4] = std::array::from_fn(|ch| {
                    (0..3)
                        .map(|k| weights[k] * f64::from(c[k][ch]))
                        .sum::<f64>()
                        / 255.0
                });
                blend(&mut image.pixels[(y * image.width + x) as usize], src);
            }
        }
    }
}

fn blend(dst: &mut [u8; 4], src: [f64; 4]) {
    let a = src[3];
    for ch in 0..3 {
        let d = f64::from(dst[ch]) / 255.0;
        dst[ch] = ((src[ch] * a + d * (1.0 - a)) * 255.0).round() as u8;
    }
    let da = f64::from(dst[3]) / 255.0;
    dst[3] = ((a + da * (1.0 - a)) * 255.0).round() as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        Camera {
            center: Point::new(5.0, 5.0),
            zoom: 1.0,
            viewport: [10.0, 10.0],
        }
    }

    #[test]
    fn filled_rect_covers_exactly_its_pixels() {
        let mut mesh = Mesh::default();
        mesh.filled_rect(Point::new(2.0, 3.0), Point::new(6.0, 5.0), Color::BLACK);
        let image = render(&mesh, &camera(), 10, 10, Color::WHITE);
        let covered: Vec<(u32, u32)> = (0..10)
            .flat_map(|y| (0..10).map(move |x| (x, y)))
            .filter(|(x, y)| image.pixel(*x, *y) == Color::BLACK.to_array())
            .collect();
        assert_eq!(
            covered.len(),
            4 * 2,
            "shared diagonal must not be drawn twice or skipped"
        );
        assert!(
            covered
                .iter()
                .all(|(x, y)| (2..6).contains(x) && (3..5).contains(y))
        );
    }

    #[test]
    fn adjacent_rects_do_not_overlap_or_leave_gaps() {
        let mut mesh = Mesh::default();
        let half = Color {
            r: 0,
            g: 0,
            b: 0,
            a: 128,
        };
        mesh.filled_rect(Point::new(0.0, 0.0), Point::new(5.0, 10.0), half);
        mesh.filled_rect(Point::new(5.0, 0.0), Point::new(10.0, 10.0), half);
        let image = render(&mesh, &camera(), 10, 10, Color::WHITE);
        let first = image.pixel(0, 0);
        assert!(image.pixels.iter().all(|p| *p == first), "uniform coverage");
        assert_ne!(first, Color::WHITE.to_array());
    }
}
