//! Application icon, drawn at run time from simple shapes: a normally open
//! contact (GB/T 4728) on a blue rounded square.

use eframe::egui::IconData;

const TOP: [f32; 3] = [42.0, 91.0, 215.0];
const BOTTOM: [f32; 3] = [27.0, 62.0, 158.0];
const CONTACT: [f32; 3] = [255.0, 255.0, 255.0];
const PIVOT: [f32; 3] = [255.0, 176.0, 32.0];
const STROKE: f32 = 0.075;
/// Contact strokes in unit coordinates (y down): upper lead, lower lead, blade.
const LINES: [[f32; 4]; 3] = [
    [0.55, 0.15, 0.55, 0.40],
    [0.55, 0.85, 0.55, 0.64],
    [0.55, 0.64, 0.38, 0.37],
];
const PIVOT_CENTER: (f32, f32) = (0.55, 0.64);
const PIVOT_RADIUS: f32 = 0.065;

fn rounded_square(x: f32, y: f32) -> f32 {
    let (half, radius) = (0.47, 0.2);
    let qx = (x - 0.5).abs() - half + radius;
    let qy = (y - 0.5).abs() - half + radius;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

fn segment(x: f32, y: f32, [ax, ay, bx, by]: [f32; 4]) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - ax - t * dx).hypot(y - ay - t * dy)
}

/// Blends `color` with the given signed distance (in units) over `pixel`.
fn paint(pixel: &mut [f32; 4], distance: f32, unit: f32, color: [f32; 3]) {
    let alpha = (0.5 - distance / unit).clamp(0.0, 1.0);
    for c in 0..3 {
        pixel[c] = color[c] * alpha + pixel[c] * (1.0 - alpha);
    }
    pixel[3] = alpha + pixel[3] * (1.0 - alpha);
}

/// Renders the icon as a `size` × `size` RGBA image.
pub fn app_icon(size: u32) -> IconData {
    let unit = 1.0 / size as f32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for row in 0..size {
        for column in 0..size {
            let (x, y) = ((column as f32 + 0.5) * unit, (row as f32 + 0.5) * unit);
            // Premultiplied colour and alpha.
            let mut pixel = [0.0; 4];
            let shade: [f32; 3] = std::array::from_fn(|c| TOP[c] + (BOTTOM[c] - TOP[c]) * y);
            paint(&mut pixel, rounded_square(x, y), unit, shade);
            let contact = LINES
                .iter()
                .map(|line| segment(x, y, *line))
                .fold(f32::INFINITY, f32::min)
                - STROKE / 2.0;
            paint(&mut pixel, contact, unit, CONTACT);
            let pivot = (x - PIVOT_CENTER.0).hypot(y - PIVOT_CENTER.1) - PIVOT_RADIUS;
            paint(&mut pixel, pivot, unit, PIVOT);
            let alpha = pixel[3];
            for channel in &pixel[..3] {
                let straight = if alpha > 0.0 { channel / alpha } else { 0.0 };
                rgba.push(straight.round().clamp(0.0, 255.0) as u8);
            }
            rgba.push((alpha * 255.0).round() as u8);
        }
    }
    IconData {
        rgba,
        width: size,
        height: size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(icon: &IconData, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * icon.width + x) * 4) as usize;
        icon.rgba[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn icon_shows_a_contact_on_a_blue_square() {
        let icon = app_icon(256);
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        assert_eq!(pixel(&icon, 0, 0)[3], 0, "transparent corner");
        let background = pixel(&icon, 40, 128);
        assert_eq!(background[3], 255);
        assert!(background[2] > 150 && background[0] < 60, "{background:?}");
        assert_eq!(pixel(&icon, 141, 60), [255, 255, 255, 255], "upper lead");
        let pivot = pixel(&icon, 141, 164);
        assert!(pivot[0] == 255 && pivot[2] < 64, "{pivot:?}");
        // Gap between the upper lead and the open blade.
        assert!(pixel(&icon, 141, 112)[2] > 150);
    }
}
