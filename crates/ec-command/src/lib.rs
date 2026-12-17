//! L3 commands: every model modification is a command; commands produce
//! change sets for storage and inverse edits for undo/redo.
#![forbid(unsafe_code)]

mod command;
mod delete;
mod edit;
mod schematic;
mod session;

pub use command::{Command, Expect};
pub use edit::{Change, Edit, apply_changes};
pub use schematic::PinRef;
pub use session::{Entry, History, JournalOp, Session, UnitOfWork};

#[cfg(test)]
mod tests;
