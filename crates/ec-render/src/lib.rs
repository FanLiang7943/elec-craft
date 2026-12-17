//! L3 rendering front end: turns drawing content into backend-independent
//! triangle meshes, and provides the camera and spatial index shared by all
//! renderers. CPU and GPU back ends rasterize exactly the same triangles.
#![forbid(unsafe_code)]

mod camera;
mod mesh;
pub mod sheet;
mod spatial;

pub use camera::Camera;
pub use ec_symbol::{Bounds, Point};
pub use mesh::{Color, Mesh, Vertex};
pub use sheet::{SheetScene, build_sheet};
pub use spatial::SpatialIndex;

/// An RGBA8 image, row-major, top row first.
#[derive(Clone, PartialEq, Debug)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[u8; 4]>,
}

impl Image {
    pub fn new(width: u32, height: u32, fill: Color) -> Self {
        Self {
            width,
            height,
            pixels: vec![fill.to_array(); (width * height) as usize],
        }
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        self.pixels[(y * self.width + x) as usize]
    }

    /// Fraction of pixels whose channels differ by more than `tolerance`.
    pub fn mismatch_ratio(&self, other: &Image, tolerance: u8) -> f64 {
        assert_eq!((self.width, self.height), (other.width, other.height));
        let differing = self
            .pixels
            .iter()
            .zip(&other.pixels)
            .filter(|(a, b)| {
                a.iter()
                    .zip(b.iter())
                    .any(|(x, y)| x.abs_diff(*y) > tolerance)
            })
            .count();
        differing as f64 / self.pixels.len() as f64
    }
}
