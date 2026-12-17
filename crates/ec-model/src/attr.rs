use serde::{Deserialize, Serialize};

use crate::AttributeDefId;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttrType {
    Text,
    Integer,
    Real,
    Boolean,
}

impl AttrType {
    pub const ALL: [AttrType; 4] = [Self::Text, Self::Integer, Self::Real, Self::Boolean];

    pub fn key(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Integer => "integer",
            Self::Real => "real",
            Self::Boolean => "boolean",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }

    /// Parses user input into a value of this type.
    pub fn parse(self, input: &str) -> Option<AttrValue> {
        match self {
            Self::Text => Some(AttrValue::Text(input.to_owned())),
            Self::Integer => input.trim().parse().ok().map(AttrValue::Integer),
            Self::Real => input
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(AttrValue::Real),
            Self::Boolean => match input.trim() {
                "true" | "1" => Some(AttrValue::Boolean(true)),
                "false" | "0" => Some(AttrValue::Boolean(false)),
                _ => None,
            },
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum AttrValue {
    Text(String),
    Integer(i64),
    Real(f64),
    Boolean(bool),
}

impl AttrValue {
    pub fn value_type(&self) -> AttrType {
        match self {
            Self::Text(_) => AttrType::Text,
            Self::Integer(_) => AttrType::Integer,
            Self::Real(_) => AttrType::Real,
            Self::Boolean(_) => AttrType::Boolean,
        }
    }
}

impl std::fmt::Display for AttrValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(v) => f.write_str(v),
            Self::Integer(v) => write!(f, "{v}"),
            Self::Real(v) => write!(f, "{v}"),
            Self::Boolean(v) => write!(f, "{v}"),
        }
    }
}

/// Definition of an extensible attribute that objects may carry.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct AttributeDef {
    pub id: AttributeDefId,
    pub rev: u64,
    pub key: String,
    pub value_type: AttrType,
    pub unit: Option<String>,
    pub description: String,
}
