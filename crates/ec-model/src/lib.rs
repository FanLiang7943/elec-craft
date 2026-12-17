//! L1 domain model: engineering objects, extensible attributes and the
//! in-memory project model.
#![forbid(unsafe_code)]

mod attr;
mod ids;
mod model;
mod object;
mod objects;
mod schematic;

pub use attr::{AttrType, AttrValue, AttributeDef};
pub use ids::*;
pub use model::Model;
pub use object::{Object, ObjectKind, ObjectRef};
pub use objects::*;
pub use schematic::{Sheet, SymbolDef, SymbolInstance, SymbolRole, Wire, WireEnd};
