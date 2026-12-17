//! L3 Visio export: schematic sheets, terminal diagrams and cable diagrams
//! as a native Visio drawing (.vsdx) with masters, glued connectors and
//! Shape Data.
#![forbid(unsafe_code)]

mod cables;
pub mod drawing;
mod layout;
mod schematic;
mod terminals;
mod vsdx;

#[cfg(test)]
mod tests;

use ec_core::{Localizable, Message};
use ec_i18n::{Localizer, Resource};
use ec_model::Model;

pub use drawing::Drawing;

pub const VISIO_RESOURCES: &[Resource] = &[Resource {
    locale: "en-US",
    source: include_str!("../locales/en-US/visio.ftl"),
}];

/// What to include in the exported drawing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VisioContent {
    pub sheets: bool,
    pub terminals: bool,
    pub cables: bool,
}

impl VisioContent {
    pub const ALL: Self = Self {
        sheets: true,
        terminals: true,
        cables: true,
    };
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum VisioError {
    #[error("the project contains nothing to export")]
    Empty,
    #[error("Visio output failed: {0}")]
    Write(String),
}

impl Localizable for VisioError {
    fn message(&self) -> Message {
        match self {
            VisioError::Empty => Message::new("visio-error-empty"),
            VisioError::Write(detail) => {
                Message::new("visio-error-write").arg("detail", detail.as_str())
            }
        }
    }
}

/// Builds the drawing: sheets first, then terminal and cable diagrams.
pub fn build(model: &Model, content: VisioContent, l: &Localizer) -> Drawing {
    let mut drawing = Drawing {
        title: format!("{} – {}", model.project.code, model.project.name),
        ..Drawing::default()
    };
    if content.sheets {
        schematic::add_sheets(model, &mut drawing, l);
    }
    if content.terminals {
        terminals::add_terminal_diagrams(model, &mut drawing, l);
    }
    if content.cables {
        cables::add_cable_diagrams(model, &mut drawing, l);
    }
    drawing
}

/// Encodes a drawing as a .vsdx file.
pub fn to_vsdx(drawing: &Drawing) -> Result<Vec<u8>, VisioError> {
    if drawing.pages.is_empty() {
        return Err(VisioError::Empty);
    }
    vsdx::write(drawing).map_err(|e| VisioError::Write(e.to_string()))
}

/// Encodes the selected content as a .vsdx file.
pub fn export(model: &Model, content: VisioContent, l: &Localizer) -> Result<Vec<u8>, VisioError> {
    to_vsdx(&build(model, content, l))
}
