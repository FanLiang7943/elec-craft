//! L3 worksheets: tables of devices, terminals, cables or connections with
//! filtering, and batch edits (fill, find and replace) expressed as commands.
#![forbid(unsafe_code)]

mod edit;
mod table;

#[cfg(test)]
mod tests;

use ec_i18n::Resource;

pub use edit::{fill, replace, set};
pub use table::{Column, Field, Filter, Row, Table, build, format_number};

pub const WORKSHEET_RESOURCES: &[Resource] = &[Resource {
    locale: "en-US",
    source: include_str!("../locales/en-US/worksheet.ftl"),
}];

/// The object class shown in a worksheet.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SheetKind {
    Devices,
    Terminals,
    Cables,
    Connections,
}

impl SheetKind {
    pub const ALL: [SheetKind; 4] = [
        Self::Devices,
        Self::Terminals,
        Self::Cables,
        Self::Connections,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Devices => "devices",
            Self::Terminals => "terminals",
            Self::Cables => "cables",
            Self::Connections => "connections",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }

    pub fn title_id(self) -> &'static str {
        match self {
            Self::Devices => "worksheet-kind-devices",
            Self::Terminals => "worksheet-kind-terminals",
            Self::Cables => "worksheet-kind-cables",
            Self::Connections => "worksheet-kind-connections",
        }
    }
}
