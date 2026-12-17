use serde::{Deserialize, Serialize};

use crate::{
    Article, AttributeDef, Cable, CableType, Connection, Core, Device, Pin, Sheet, StructureNode,
    SymbolDef, SymbolInstance, Terminal, TerminalStrip, Wire,
};
use ec_core::Uuid;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectKind {
    Node,
    Article,
    AttributeDef,
    Device,
    Pin,
    Strip,
    Terminal,
    CableType,
    Cable,
    Core,
    Connection,
    Sheet,
    SymbolInstance,
    Wire,
    SymbolDef,
}

impl ObjectKind {
    pub const ALL: [ObjectKind; 15] = [
        Self::Node,
        Self::Article,
        Self::AttributeDef,
        Self::Device,
        Self::Pin,
        Self::Strip,
        Self::Terminal,
        Self::CableType,
        Self::Cable,
        Self::Core,
        Self::Connection,
        Self::Sheet,
        Self::SymbolInstance,
        Self::Wire,
        Self::SymbolDef,
    ];

    /// Stable key, also used in error messages (`kind-*` message IDs).
    pub fn key(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::Article => "article",
            Self::AttributeDef => "attribute",
            Self::Device => "device",
            Self::Pin => "pin",
            Self::Strip => "strip",
            Self::Terminal => "terminal",
            Self::CableType => "cable_type",
            Self::Cable => "cable",
            Self::Core => "core",
            Self::Connection => "connection",
            Self::Sheet => "sheet",
            Self::SymbolInstance => "symbol",
            Self::Wire => "wire",
            Self::SymbolDef => "symbol_def",
        }
    }
}

/// A typed reference to any model object.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub struct ObjectRef {
    pub kind: ObjectKind,
    pub id: Uuid,
}

impl ObjectRef {
    pub fn new(kind: ObjectKind, id: Uuid) -> Self {
        Self { kind, id }
    }
}

/// Any model object; the unit of storage and of change tracking.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum Object {
    Node(StructureNode),
    Article(Article),
    AttributeDef(AttributeDef),
    Device(Device),
    Pin(Pin),
    Strip(TerminalStrip),
    Terminal(Terminal),
    CableType(CableType),
    Cable(Cable),
    Core(Core),
    Connection(Connection),
    Sheet(Sheet),
    SymbolInstance(SymbolInstance),
    Wire(Wire),
    SymbolDef(SymbolDef),
}

macro_rules! each_object {
    ($value:expr, $o:ident => $body:expr) => {
        match $value {
            Object::Node($o) => $body,
            Object::Article($o) => $body,
            Object::AttributeDef($o) => $body,
            Object::Device($o) => $body,
            Object::Pin($o) => $body,
            Object::Strip($o) => $body,
            Object::Terminal($o) => $body,
            Object::CableType($o) => $body,
            Object::Cable($o) => $body,
            Object::Core($o) => $body,
            Object::Connection($o) => $body,
            Object::Sheet($o) => $body,
            Object::SymbolInstance($o) => $body,
            Object::Wire($o) => $body,
            Object::SymbolDef($o) => $body,
        }
    };
}

impl Object {
    pub fn kind(&self) -> ObjectKind {
        match self {
            Object::Node(_) => ObjectKind::Node,
            Object::Article(_) => ObjectKind::Article,
            Object::AttributeDef(_) => ObjectKind::AttributeDef,
            Object::Device(_) => ObjectKind::Device,
            Object::Pin(_) => ObjectKind::Pin,
            Object::Strip(_) => ObjectKind::Strip,
            Object::Terminal(_) => ObjectKind::Terminal,
            Object::CableType(_) => ObjectKind::CableType,
            Object::Cable(_) => ObjectKind::Cable,
            Object::Core(_) => ObjectKind::Core,
            Object::Connection(_) => ObjectKind::Connection,
            Object::Sheet(_) => ObjectKind::Sheet,
            Object::SymbolInstance(_) => ObjectKind::SymbolInstance,
            Object::Wire(_) => ObjectKind::Wire,
            Object::SymbolDef(_) => ObjectKind::SymbolDef,
        }
    }

    pub fn id(&self) -> Uuid {
        each_object!(self, o => o.id.as_uuid())
    }

    pub fn rev(&self) -> u64 {
        each_object!(self, o => o.rev)
    }

    pub fn set_rev(&mut self, rev: u64) {
        each_object!(self, o => o.rev = rev)
    }

    pub fn obj_ref(&self) -> ObjectRef {
        ObjectRef::new(self.kind(), self.id())
    }
}
