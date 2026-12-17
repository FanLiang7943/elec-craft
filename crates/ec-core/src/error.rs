use crate::{Localizable, Message};

pub type Result<T> = std::result::Result<T, Error>;

/// Domain errors shared by the model, rules and command layers.
///
/// `kind` and `field` hold stable keys (for example `device`); the UI layer
/// translates them through the `kind-*` and `field-*` messages.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("{kind} not found: {id}")]
    NotFound { kind: &'static str, id: String },
    #[error("duplicate {kind}: {value}")]
    Duplicate { kind: &'static str, value: String },
    #[error("invalid {field}: {value}")]
    InvalidValue { field: &'static str, value: String },
    #[error("{kind} {id} is still in use")]
    InUse { kind: &'static str, id: String },
    #[error("attribute {key} expects a value of type {expected}")]
    TypeMismatch { key: String, expected: &'static str },
    #[error("nothing to undo")]
    NothingToUndo,
    #[error("nothing to redo")]
    NothingToRedo,
    #[error("the connection {connection} is drawn on a sheet")]
    ConnectionDrawn { connection: String },
    /// Another user holds the lock on the object (multi-user mode).
    #[error("{kind} {id} is locked by {user}")]
    Locked {
        kind: &'static str,
        id: String,
        user: String,
    },
    /// The object was changed by another user after the client last saw it.
    #[error("{kind} {id} was changed by another user")]
    Stale { kind: &'static str, id: String },
}

/// Returns the static key equal to `key`, or `fallback` if it is unknown.
fn intern(key: &str, known: &[&'static str], fallback: &'static str) -> &'static str {
    known
        .iter()
        .find(|k| **k == key)
        .copied()
        .unwrap_or(fallback)
}

const KIND_KEYS: &[&str] = &[
    "project",
    "node",
    "article",
    "attribute",
    "device",
    "pin",
    "strip",
    "terminal",
    "cable_type",
    "cable",
    "core",
    "connection",
    "potential",
    "designation",
    "sheet",
    "symbol",
    "wire",
    "symbol_def",
];

const FIELD_KEYS: &[&str] = &[
    "code",
    "tag",
    "name",
    "aspect",
    "parent",
    "placement",
    "count",
    "pin",
    "core",
    "value",
    "symbol",
    "position",
    "connection",
];

const TYPE_KEYS: &[&str] = &["text", "integer", "real", "boolean"];

/// The static object-kind key for a key received as text (for example over
/// the network); unknown keys map to `object`.
pub fn intern_kind(key: &str) -> &'static str {
    intern(key, KIND_KEYS, "object")
}

/// The static field key for a key received as text; unknown keys map to `other`.
pub fn intern_field(key: &str) -> &'static str {
    intern(key, FIELD_KEYS, "other")
}

/// The static value-type key for a key received as text.
pub fn intern_type(key: &str) -> &'static str {
    intern(key, TYPE_KEYS, "other")
}

fn kind_term(kind: &str) -> &'static str {
    match kind {
        "project" => "kind-project",
        "node" => "kind-node",
        "article" => "kind-article",
        "attribute" => "kind-attribute",
        "device" => "kind-device",
        "pin" => "kind-pin",
        "strip" => "kind-strip",
        "terminal" => "kind-terminal",
        "cable_type" => "kind-cable-type",
        "cable" => "kind-cable",
        "core" => "kind-core",
        "connection" => "kind-connection",
        "potential" => "kind-potential",
        "designation" => "kind-designation",
        "sheet" => "kind-sheet",
        "symbol" => "kind-symbol",
        "wire" => "kind-wire",
        "symbol_def" => "kind-symbol-def",
        _ => "kind-object",
    }
}

fn field_term(field: &str) -> &'static str {
    match field {
        "code" => "field-code",
        "tag" => "field-tag",
        "name" => "field-name",
        "aspect" => "field-aspect",
        "parent" => "field-parent",
        "placement" => "field-placement",
        "count" => "field-count",
        "pin" => "field-pin",
        "core" => "field-core",
        "value" => "field-value",
        "symbol" => "field-symbol",
        "position" => "field-position",
        "connection" => "field-connection",
        _ => "field-other",
    }
}

fn type_term(value_type: &str) -> &'static str {
    match value_type {
        "text" => "type-text",
        "integer" => "type-integer",
        "real" => "type-real",
        "boolean" => "type-boolean",
        _ => "type-other",
    }
}

impl Localizable for Error {
    fn message(&self) -> Message {
        match self {
            Error::NotFound { kind, id } => Message::new("error-not-found")
                .term("kind", kind_term(kind))
                .arg("id", id.as_str()),
            Error::Duplicate { kind, value } => Message::new("error-duplicate")
                .term("kind", kind_term(kind))
                .arg("value", value.as_str()),
            Error::InvalidValue { field, value } => Message::new("error-invalid-value")
                .term("field", field_term(field))
                .arg("value", value.as_str()),
            Error::InUse { kind, id } => Message::new("error-in-use")
                .term("kind", kind_term(kind))
                .arg("id", id.as_str()),
            Error::TypeMismatch { key, expected } => Message::new("error-type-mismatch")
                .arg("key", key.as_str())
                .term("expected", type_term(expected)),
            Error::NothingToUndo => Message::new("error-nothing-to-undo"),
            Error::NothingToRedo => Message::new("error-nothing-to-redo"),
            Error::ConnectionDrawn { connection } => {
                Message::new("error-connection-drawn").arg("connection", connection.as_str())
            }
            Error::Locked { kind, id, user } => Message::new("error-locked")
                .term("kind", kind_term(kind))
                .arg("id", id.as_str())
                .arg("user", user.as_str()),
            Error::Stale { kind, id } => Message::new("error-stale")
                .term("kind", kind_term(kind))
                .arg("id", id.as_str()),
        }
    }
}

/// Maps a stable object-kind key to its `kind-*` message ID.
pub fn kind_message_id(kind: &str) -> &'static str {
    kind_term(kind)
}
