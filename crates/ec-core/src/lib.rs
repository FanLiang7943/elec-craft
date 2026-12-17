//! L0 foundation: identifiers, error types and localizable messages.
#![forbid(unsafe_code)]

mod error;
mod id;
mod message;

pub use error::{Error, Result, intern_field, intern_kind, intern_type, kind_message_id};
pub use message::{Arg, Localizable, Message};
pub use uuid::Uuid;
