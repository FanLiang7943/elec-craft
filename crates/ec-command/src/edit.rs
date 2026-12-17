use serde::{Deserialize, Serialize};

use ec_core::{Error, Result};
use ec_model::{Model, Object, ObjectRef};

/// A primitive modification of the model.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "op", content = "target", rename_all = "snake_case")]
pub enum Edit {
    /// Inserts or replaces an object. The revision is assigned when applied.
    Put(Object),
    Delete(ObjectRef),
}

/// A modification as applied, with the revision information a store needs
/// for optimistic concurrency control.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Change {
    /// `object.rev` is the new revision; the stored revision must be `rev - 1`
    /// when the object already exists.
    Put { object: Object },
    /// `rev` is the revision being deleted.
    Delete { target: ObjectRef, rev: u64 },
}

pub(crate) struct Applied {
    pub changes: Vec<Change>,
    /// Edits that restore the previous state, in the order to apply them.
    pub inverse: Vec<Edit>,
}

/// Applies edits atomically: on error the model is left unchanged.
pub(crate) fn apply(model: &mut Model, edits: Vec<Edit>) -> Result<Applied> {
    let mut changes = Vec::with_capacity(edits.len());
    let mut inverse = Vec::with_capacity(edits.len());
    for edit in edits {
        match apply_one(model, edit) {
            Ok((change, undo)) => {
                changes.push(change);
                inverse.push(undo);
            }
            Err(e) => {
                rollback(model, inverse);
                return Err(e);
            }
        }
    }
    inverse.reverse();
    Ok(Applied { changes, inverse })
}

fn apply_one(model: &mut Model, edit: Edit) -> Result<(Change, Edit)> {
    match edit {
        Edit::Put(mut object) => {
            model.check_references(&object)?;
            let target = object.obj_ref();
            let rev = model.get(target).map_or(1, |o| o.rev() + 1);
            object.set_rev(rev);
            let undo = match model.put(object.clone()) {
                Some(old) => Edit::Put(old),
                None => Edit::Delete(target),
            };
            Ok((Change::Put { object }, undo))
        }
        Edit::Delete(target) => {
            let old = model.remove(target).ok_or_else(|| Error::NotFound {
                kind: target.kind.key(),
                id: target.id.to_string(),
            })?;
            Ok((
                Change::Delete {
                    target,
                    rev: old.rev(),
                },
                Edit::Put(old),
            ))
        }
    }
}

/// Applies changes produced elsewhere (for example pushed by the server)
/// to a model replica, with their revisions.
pub fn apply_changes(model: &mut Model, changes: &[Change]) {
    for change in changes {
        match change {
            Change::Put { object } => {
                model.put(object.clone());
            }
            Change::Delete { target, .. } => {
                model.remove(*target);
            }
        }
    }
}

/// Restores exact previous versions (including revisions) in reverse order.
fn rollback(model: &mut Model, mut inverse: Vec<Edit>) {
    inverse.reverse();
    restore(model, inverse);
}

/// Applies inverse edits exactly as recorded (revisions included), in order.
pub(crate) fn restore(model: &mut Model, inverse: Vec<Edit>) {
    for edit in inverse {
        match edit {
            Edit::Put(object) => {
                model.put(object);
            }
            Edit::Delete(target) => {
                model.remove(target);
            }
        }
    }
}
