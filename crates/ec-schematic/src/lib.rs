//! L2 schematic geometry and rules: symbol placement transforms, pin
//! positions, wire routing, cross-references, hit testing and schematic
//! consistency checks. Pure functions over `ec_model::Model`.
#![forbid(unsafe_code)]

pub mod check;
mod frame;
mod geometry;
mod pins;
mod text;
mod xref;

pub use check::SchematicIssue;
pub use check::{Undrawn, undrawn_connections};
pub use ec_symbol::{Bounds, Direction, Point};
pub use frame::{FrameGeometry, frame};
pub use geometry::{
    GRID, Hit, drag_segment, end_point, hit_test, instance_bounds, pin_point, rotate, segment_at,
    snap, symbol_of, to_sheet, wire_path,
};
pub use pins::{PinPlan, plan_pins, role_for};
pub use text::{Anchor, Text, TextRole, sheet_texts};
pub use xref::{
    ContactRef, Location, column, contact_images, location, main_location, off_sheet_target,
};

/// Standard A3 landscape sheet size in millimetres.
pub const A3_WIDTH: f32 = 420.0;
pub const A3_HEIGHT: f32 = 297.0;
pub const DEFAULT_COLUMNS: u32 = 10;

#[cfg(test)]
mod tests;
