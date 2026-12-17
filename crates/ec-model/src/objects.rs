use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    ArticleId, AttrValue, CableId, CableTypeId, ConnectionId, CoreId, DeviceId, NodeId, PinId,
    ProjectId, StripId, TerminalId,
};

/// A project: the unit of data isolation.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: ProjectId,
    pub rev: u64,
    pub code: String,
    pub name: String,
}

/// The aspect of a structure node (IEC 81346 / GB/T 5094).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aspect {
    Function,
    Location,
    Product,
}

impl Aspect {
    pub const ALL: [Aspect; 3] = [Self::Function, Self::Location, Self::Product];

    /// The reference-designation prefix sign.
    pub fn prefix(self) -> char {
        match self {
            Self::Function => '=',
            Self::Location => '+',
            Self::Product => '-',
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Function => "function",
            Self::Location => "location",
            Self::Product => "product",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.key() == key)
    }
}

/// A node of the function (=), location (+) or product (-) structure tree.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct StructureNode {
    pub id: NodeId,
    pub rev: u64,
    pub aspect: Aspect,
    pub code: String,
    pub description: String,
    pub parent: Option<NodeId>,
}

/// Where a product object (device, terminal strip, cable) sits in the structure.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub struct Placement {
    pub function: Option<NodeId>,
    pub location: Option<NodeId>,
    pub product: Option<NodeId>,
}

impl Placement {
    pub fn get(&self, aspect: Aspect) -> Option<NodeId> {
        match aspect {
            Aspect::Function => self.function,
            Aspect::Location => self.location,
            Aspect::Product => self.product,
        }
    }

    pub fn nodes(&self) -> impl Iterator<Item = (Aspect, NodeId)> + '_ {
        Aspect::ALL
            .into_iter()
            .filter_map(|a| self.get(a).map(|n| (a, n)))
    }
}

/// A catalogue entry (type / part number).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Article {
    pub id: ArticleId,
    pub rev: u64,
    pub part_number: String,
    pub manufacturer: String,
    pub description: String,
    /// Pin template: names of the connection points of each device instance.
    pub pin_names: Vec<String>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    pub rev: u64,
    pub tag: String,
    pub placement: Placement,
    pub article: Option<ArticleId>,
    pub description: String,
    pub attributes: BTreeMap<String, AttrValue>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum PinOwner {
    Device(DeviceId),
    Terminal(TerminalId),
}

/// An electrical connection point of a device or terminal.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Pin {
    pub id: PinId,
    pub rev: u64,
    pub owner: PinOwner,
    pub name: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TerminalStrip {
    pub id: StripId,
    pub rev: u64,
    pub tag: String,
    pub placement: Placement,
    pub description: String,
}

/// A terminal of a strip. All pins of a terminal share one potential;
/// terminals of a strip with the same `bridge` group are shorted together.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Terminal {
    pub id: TerminalId,
    pub rev: u64,
    pub strip: StripId,
    pub name: String,
    pub position: u32,
    pub bridge: Option<u32>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct CableType {
    pub id: CableTypeId,
    pub rev: u64,
    pub name: String,
    pub cross_section_mm2: Option<f64>,
    pub shielded: bool,
    pub core_names: Vec<String>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Cable {
    pub id: CableId,
    pub rev: u64,
    pub tag: String,
    pub placement: Placement,
    pub cable_type: Option<CableTypeId>,
    pub length_m: Option<f64>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Core {
    pub id: CoreId,
    pub rev: u64,
    pub cable: CableId,
    pub name: String,
}

/// An electrical connection between two pins, optionally carried by a cable core.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Connection {
    pub id: ConnectionId,
    pub rev: u64,
    pub from: PinId,
    pub to: PinId,
    pub core: Option<CoreId>,
    pub cross_section_mm2: Option<f64>,
    pub color: Option<String>,
    /// User-assigned name of the potential this connection belongs to.
    pub potential_name: Option<String>,
}

impl Connection {
    pub fn touches(&self, pin: PinId) -> bool {
        self.from == pin || self.to == pin
    }
}
