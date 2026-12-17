//! Data of schematic documents. Geometry and rules live in `ec-schematic`.

use serde::{Deserialize, Serialize};

use crate::{
    ConnectionId, DeviceId, NodeId, PinId, SheetId, SymbolDefId, SymbolInstanceId, WireId,
};

/// A project symbol definition; overrides a built-in symbol of the same name.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SymbolDef {
    pub id: SymbolDefId,
    pub rev: u64,
    pub symbol: ec_symbol::Symbol,
}

/// One page of the schematic.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Sheet {
    pub id: SheetId,
    pub rev: u64,
    /// Page number, unique within the project.
    pub number: u32,
    pub title: String,
    pub function: Option<NodeId>,
    pub width_mm: f32,
    pub height_mm: f32,
    /// Number of columns used for cross-references (`/page.column`).
    pub columns: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolRole {
    /// The main representation of a device (e.g. a contactor coil).
    Main,
    /// A further representation (e.g. a contact image of the contactor).
    Auxiliary,
}

impl SymbolRole {
    pub fn key(self) -> &'static str {
        match self {
            SymbolRole::Main => "main",
            SymbolRole::Auxiliary => "auxiliary",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "main" => Some(SymbolRole::Main),
            "auxiliary" => Some(SymbolRole::Auxiliary),
            _ => None,
        }
    }
}

/// A device drawn on a sheet with a library symbol.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SymbolInstance {
    pub id: SymbolInstanceId,
    pub rev: u64,
    pub sheet: SheetId,
    pub device: DeviceId,
    /// Name of the library symbol.
    pub symbol: String,
    pub x: f32,
    pub y: f32,
    /// Clockwise rotation in degrees: 0, 90, 180 or 270.
    pub rotation: u16,
    pub role: SymbolRole,
    /// Device pin shown at each symbol pin, in symbol pin order.
    pub pins: Vec<Option<PinId>>,
}

/// One end of a wire.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WireEnd {
    /// Attached to pin `index` of a symbol instance.
    Pin {
        instance: SymbolInstanceId,
        index: u32,
    },
    /// Continues on another sheet (cross-page reference arrow).
    OffSheet { x: f32, y: f32 },
}

/// The graphical representation of a connection on one sheet.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Wire {
    pub id: WireId,
    pub rev: u64,
    pub sheet: SheetId,
    pub connection: ConnectionId,
    pub from: WireEnd,
    pub to: WireEnd,
    /// Intermediate bend points; empty means automatic routing.
    pub vertices: Vec<[f32; 2]>,
}

impl Wire {
    pub fn ends(&self) -> [WireEnd; 2] {
        [self.from, self.to]
    }

    pub fn touches_instance(&self, instance: SymbolInstanceId) -> bool {
        self.ends()
            .iter()
            .any(|e| matches!(e, WireEnd::Pin { instance: i, .. } if *i == instance))
    }
}
