use serde::{Deserialize, Serialize};

use ec_core::{Error, Result};
use ec_model::Model;

use crate::command::{Command, plan};
use crate::edit::{Change, Edit, apply, restore};

/// One executed command with the edits needed to redo and undo it.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub command: Command,
    pub redo: Vec<Edit>,
    pub undo: Vec<Edit>,
}

/// Undo/redo stacks. The last element of each stack is applied next.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct History {
    pub done: Vec<Entry>,
    pub undone: Vec<Entry>,
}

/// How a unit of work changes the persisted history.
#[derive(Clone, PartialEq, Debug)]
pub enum JournalOp {
    /// A new entry was executed; the redo stack is discarded.
    Push(Entry),
    /// The most recent done entry moved to the redo stack.
    Undo,
    /// The next undone entry moved back to the done stack.
    Redo,
}

/// Everything a store must persist atomically after one session operation.
#[derive(Clone, PartialEq, Debug)]
pub struct UnitOfWork {
    pub changes: Vec<Change>,
    pub journal: JournalOp,
}

/// Edits accumulated while executing a (possibly batched) command.
#[derive(Default)]
struct Run {
    redo: Vec<Edit>,
    undo: Vec<Edit>,
    changes: Vec<Change>,
}

impl Run {
    /// Plans and applies `command` against the current state; batch members
    /// see the effects of the members before them.
    fn command(&mut self, model: &mut Model, command: &Command) -> Result<()> {
        if let Command::Batch { commands } = command {
            for c in commands {
                if matches!(c, Command::Batch { .. }) {
                    return Err(ec_core::Error::InvalidValue {
                        field: "value",
                        value: "nested batch".into(),
                    });
                }
                self.command(model, c)?;
            }
            return Ok(());
        }
        let edits = plan(model, command)?;
        let applied = apply(model, edits.clone())?;
        self.redo.extend(edits);
        self.changes.extend(applied.changes);
        let mut undo = applied.inverse;
        undo.append(&mut self.undo);
        self.undo = undo;
        Ok(())
    }
}

/// Editing session over one project model: every modification goes through
/// a [`Command`] and can be undone and redone.
#[derive(Clone, Debug)]
pub struct Session {
    model: Model,
    history: History,
}

impl Session {
    pub fn new(model: Model, history: History) -> Self {
        Self { model, history }
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn into_parts(self) -> (Model, History) {
        (self.model, self.history)
    }

    pub fn execute(&mut self, command: Command) -> Result<UnitOfWork> {
        self.execute_checked(command, |_, _, _| Ok(()))
    }

    /// Executes a command, then calls `check` with the resulting model, the
    /// changes and the inverse edits (which hold the previous versions of
    /// changed and deleted objects). If the check fails the model is restored
    /// exactly and the command is not recorded. The multi-user server checks
    /// locks and revisions this way.
    pub fn execute_checked(
        &mut self,
        command: Command,
        check: impl FnOnce(&Model, &[Change], &[Edit]) -> Result<()>,
    ) -> Result<UnitOfWork> {
        let mut run = Run::default();
        if let Err(e) = run
            .command(&mut self.model, &command)
            .and_then(|()| check(&self.model, &run.changes, &run.undo))
        {
            restore(&mut self.model, run.undo);
            return Err(e);
        }
        let changes = run.changes;
        let entry = Entry {
            command,
            redo: run.redo,
            undo: run.undo,
        };
        self.history.done.push(entry.clone());
        self.history.undone.clear();
        Ok(UnitOfWork {
            changes,
            journal: JournalOp::Push(entry),
        })
    }

    pub fn undo(&mut self) -> Result<UnitOfWork> {
        let entry = self.history.done.pop().ok_or(Error::NothingToUndo)?;
        match apply(&mut self.model, entry.undo.clone()) {
            Ok(applied) => {
                self.history.undone.push(entry);
                Ok(UnitOfWork {
                    changes: applied.changes,
                    journal: JournalOp::Undo,
                })
            }
            Err(e) => {
                self.history.done.push(entry);
                Err(e)
            }
        }
    }

    pub fn redo(&mut self) -> Result<UnitOfWork> {
        let entry = self.history.undone.pop().ok_or(Error::NothingToRedo)?;
        match apply(&mut self.model, entry.redo.clone()) {
            Ok(applied) => {
                self.history.done.push(entry);
                Ok(UnitOfWork {
                    changes: applied.changes,
                    journal: JournalOp::Redo,
                })
            }
            Err(e) => {
                self.history.undone.push(entry);
                Err(e)
            }
        }
    }
}
