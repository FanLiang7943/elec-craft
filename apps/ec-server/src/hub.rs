//! One open project on the server: the authoritative session, object locks,
//! the change sequence and per-user undo. Synchronous; the HTTP layer calls
//! it from blocking tasks.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::broadcast;

use ec_command::{Change, Command, Edit, Expect, JournalOp, Session};
use ec_core::Error;
use ec_model::{Model, Object, ObjectKind, ObjectRef, ProjectId};
use ec_protocol::{Event, LockInfo, Role, Snapshot, WireError};
use ec_rules::designation;
use ec_store::Store;

/// Undo entries kept per user.
const MAX_UNDO: usize = 200;
/// Events buffered per subscriber before it must resynchronize.
const EVENT_BUFFER: usize = 1024;

/// A logged-in user.
#[derive(Clone, Debug)]
pub struct Account {
    pub name: String,
    pub role: Role,
}

pub type SharedStore = Arc<Mutex<Box<dyn Store + Send>>>;

pub enum Op {
    Command(Command),
    Undo,
    Redo,
}

#[derive(Clone, Copy)]
enum Kind {
    New,
    Undo,
    Redo,
}

struct Lock {
    user: String,
    token: String,
}

/// Recorded inverse of an operation, applicable while the touched objects
/// are unchanged.
struct Undoable {
    expect: Vec<Expect>,
    edits: Vec<Edit>,
}

#[derive(Default)]
struct UserHistory {
    done: Vec<Undoable>,
    undone: Vec<Undoable>,
}

struct ProjectState {
    session: Session,
    seq: u64,
    /// Event sequence number and session token of the last change per object.
    modified: HashMap<ObjectRef, (u64, String)>,
    locks: BTreeMap<ObjectRef, Lock>,
    history: HashMap<String, UserHistory>,
    /// Open event sockets per session token.
    sockets: HashMap<String, usize>,
}

pub struct Hub {
    pub id: ProjectId,
    store: SharedStore,
    state: Mutex<ProjectState>,
    events: broadcast::Sender<Arc<Event>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The object whose lock covers `object`: the owner device or strip of a
/// pin, the strip of a terminal, the cable of a core, the sheet of a symbol
/// or wire; otherwise the object itself.
pub fn lock_root(model: &Model, object: &Object) -> ObjectRef {
    use ec_model::PinOwner;
    match object {
        Object::Pin(p) => match p.owner {
            PinOwner::Device(d) => ObjectRef::new(ObjectKind::Device, d.as_uuid()),
            PinOwner::Terminal(t) => model
                .terminals
                .get(&t)
                .map_or(ObjectRef::new(ObjectKind::Terminal, t.as_uuid()), |t| {
                    ObjectRef::new(ObjectKind::Strip, t.strip.as_uuid())
                }),
        },
        Object::Terminal(t) => ObjectRef::new(ObjectKind::Strip, t.strip.as_uuid()),
        Object::Core(c) => ObjectRef::new(ObjectKind::Cable, c.cable.as_uuid()),
        Object::SymbolInstance(i) => ObjectRef::new(ObjectKind::Sheet, i.sheet.as_uuid()),
        Object::Wire(w) => ObjectRef::new(ObjectKind::Sheet, w.sheet.as_uuid()),
        other => other.obj_ref(),
    }
}

fn lock_root_ref(model: &Model, target: ObjectRef) -> ObjectRef {
    model
        .get(target)
        .map_or(target, |object| lock_root(model, &object))
}

fn change_target(change: &Change) -> ObjectRef {
    match change {
        Change::Put { object } => object.obj_ref(),
        Change::Delete { target, .. } => *target,
    }
}

/// The label of an object as it was before the checked changes.
fn label_before(model: &Model, inverse: &[Edit], target: ObjectRef) -> String {
    let old = inverse.iter().find_map(|e| match e {
        Edit::Put(o) if o.obj_ref() == target => Some(o),
        _ => None,
    });
    match old {
        Some(Object::Device(d)) => designation::device(model, d),
        Some(Object::Strip(s)) => designation::strip(model, s),
        Some(Object::Cable(c)) => designation::cable(model, c),
        Some(Object::Terminal(t)) => designation::terminal(model, t),
        Some(Object::Sheet(s)) => format!("/{}", s.number),
        _ => designation::object(model, target),
    }
}

/// Rejects changes to objects locked by another session, and changes to
/// objects another session changed after `seen_seq`.
fn check(
    model: &Model,
    changes: &[Change],
    inverse: &[Edit],
    locks: &BTreeMap<ObjectRef, Lock>,
    modified: &HashMap<ObjectRef, (u64, String)>,
    seen_seq: u64,
    token: &str,
) -> ec_core::Result<()> {
    let mut roots = BTreeSet::new();
    for change in changes {
        roots.insert(match change {
            Change::Put { object } => lock_root(model, object),
            Change::Delete { target, .. } => *target,
        });
    }
    for edit in inverse {
        if let Edit::Put(old) = edit {
            roots.insert(lock_root(model, old));
        }
    }
    for root in roots {
        if let Some(l) = locks.get(&root)
            && l.token != token
        {
            return Err(Error::Locked {
                kind: root.kind.key(),
                id: label_before(model, inverse, root),
                user: l.user.clone(),
            });
        }
    }
    for change in changes {
        let target = change_target(change);
        if let Some((seq, by)) = modified.get(&target)
            && *seq > seen_seq
            && by != token
        {
            return Err(Error::Stale {
                kind: target.kind.key(),
                id: label_before(model, inverse, target),
            });
        }
    }
    Ok(())
}

impl Hub {
    pub fn load(store: SharedStore, id: ProjectId) -> Result<Self, WireError> {
        let (model, history) = lock(&store).load(id).map_err(|e| WireError::from(&e))?;
        let (events, _) = broadcast::channel(EVENT_BUFFER);
        Ok(Self {
            id,
            store,
            state: Mutex::new(ProjectState {
                session: Session::new(model, history),
                seq: 0,
                modified: HashMap::new(),
                locks: BTreeMap::new(),
                history: HashMap::new(),
                sockets: HashMap::new(),
            }),
            events,
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<Event>> {
        self.events.subscribe()
    }

    fn publish(&self, event: Event) {
        // No subscribers is not an error.
        let _ = self.events.send(Arc::new(event));
    }

    fn lock_list(state: &ProjectState) -> Vec<LockInfo> {
        state
            .locks
            .iter()
            .map(|(target, l)| LockInfo {
                target: *target,
                user: l.user.clone(),
            })
            .collect()
    }

    pub fn snapshot(&self) -> Snapshot {
        let state = lock(&self.state);
        let model = state.session.model();
        Snapshot {
            project: model.project.clone(),
            objects: model.objects(),
            seq: state.seq,
            locks: Self::lock_list(&state),
        }
    }

    pub fn locks(&self) -> Vec<LockInfo> {
        Self::lock_list(&lock(&self.state))
    }

    /// Executes a command, or undoes/redoes the user's own last operation,
    /// persists it and publishes the changes. Returns the event sequence number.
    pub fn submit(
        &self,
        account: &Account,
        token: &str,
        seen_seq: u64,
        op: Op,
    ) -> Result<u64, WireError> {
        if !account.role.can_edit() {
            return Err(WireError::Forbidden);
        }
        let mut guard = lock(&self.state);
        let state = &mut *guard;
        let history = state.history.entry(account.name.clone()).or_default();
        let (command, label, kind) = match op {
            Op::Command(c) => {
                let label = c.label_id();
                (c, label, Kind::New)
            }
            Op::Undo => {
                let u = history.done.pop().ok_or(WireError::NothingToUndo)?;
                (
                    Command::Revert {
                        expect: u.expect,
                        edits: u.edits,
                    },
                    "command-undo",
                    Kind::Undo,
                )
            }
            Op::Redo => {
                let u = history.undone.pop().ok_or(WireError::NothingToRedo)?;
                (
                    Command::Revert {
                        expect: u.expect,
                        edits: u.edits,
                    },
                    "command-redo",
                    Kind::Redo,
                )
            }
        };
        let ProjectState {
            session,
            locks,
            modified,
            ..
        } = state;
        let work = session
            .execute_checked(command, |model, changes, inverse| {
                check(model, changes, inverse, locks, modified, seen_seq, token)
            })
            .map_err(|e| WireError::from(&e))?;

        if let Err(e) = lock(&self.store).commit(self.id, &work) {
            tracing::warn!(project = %self.id, error = %e, "commit failed; reloading the project");
            let (model, history) = lock(&self.store)
                .load(self.id)
                .map_err(|e| WireError::from(&e))?;
            state.session = Session::new(model, history);
            state.seq += 1;
            self.publish(Event::Reset);
            return Err(WireError::from(&e));
        }

        state.seq += 1;
        let seq = state.seq;
        for change in &work.changes {
            state
                .modified
                .insert(change_target(change), (seq, token.to_owned()));
        }
        if let JournalOp::Push(entry) = &work.journal {
            let undoable = Undoable {
                expect: Expect::after(&work.changes),
                edits: entry.undo.clone(),
            };
            let history = state.history.entry(account.name.clone()).or_default();
            match kind {
                Kind::New => {
                    history.done.push(undoable);
                    history.undone.clear();
                }
                Kind::Undo => history.undone.push(undoable),
                Kind::Redo => history.done.push(undoable),
            }
            if history.done.len() > MAX_UNDO {
                history.done.remove(0);
            }
        }
        tracing::info!(project = %self.id, user = %account.name, seq, label, "applied");
        self.publish(Event::Applied {
            seq,
            user: account.name.clone(),
            label: label.to_owned(),
            changes: work.changes,
        });
        Ok(seq)
    }

    /// Locks the object (or the object whose lock covers it) for a session.
    pub fn lock(&self, account: &Account, token: &str, target: ObjectRef) -> Result<(), WireError> {
        if !account.role.can_edit() {
            return Err(WireError::Forbidden);
        }
        let mut state = lock(&self.state);
        let model = state.session.model();
        if !model.contains(target) {
            return Err(WireError::NotFound {
                kind: target.kind.key().into(),
                id: target.id.to_string(),
            });
        }
        let root = lock_root_ref(model, target);
        if let Some(l) = state.locks.get(&root) {
            if l.token == token {
                return Ok(());
            }
            return Err(WireError::from(&Error::Locked {
                kind: root.kind.key(),
                id: designation::object(model, root),
                user: l.user.clone(),
            }));
        }
        state.locks.insert(
            root,
            Lock {
                user: account.name.clone(),
                token: token.to_owned(),
            },
        );
        let locks = Self::lock_list(&state);
        self.publish(Event::Locks { locks });
        Ok(())
    }

    pub fn unlock(&self, token: &str, target: ObjectRef) {
        let mut state = lock(&self.state);
        let root = lock_root_ref(state.session.model(), target);
        if state.locks.get(&root).is_some_and(|l| l.token == token) {
            state.locks.remove(&root);
            let locks = Self::lock_list(&state);
            self.publish(Event::Locks { locks });
        }
    }

    /// Releases every lock of a session.
    pub fn release(&self, token: &str) {
        let mut state = lock(&self.state);
        let before = state.locks.len();
        state.locks.retain(|_, l| l.token != token);
        if state.locks.len() != before {
            let locks = Self::lock_list(&state);
            self.publish(Event::Locks { locks });
        }
    }

    pub fn socket_opened(&self, token: &str) {
        *lock(&self.state)
            .sockets
            .entry(token.to_owned())
            .or_default() += 1;
    }

    /// Releases the session's locks when its last event socket closes.
    pub fn socket_closed(&self, token: &str) {
        let last = {
            let mut state = lock(&self.state);
            let count = state.sockets.entry(token.to_owned()).or_default();
            *count = count.saturating_sub(1);
            let last = *count == 0;
            if last {
                state.sockets.remove(token);
            }
            last
        };
        if last {
            self.release(token);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ec_model::{DeviceId, Placement, Project, SheetId, SymbolInstanceId};
    use ec_store_sqlite::SqliteStore;

    fn hub() -> Hub {
        let mut store = SqliteStore::open_in_memory().unwrap();
        let project = Project {
            id: ProjectId::generate(),
            rev: 1,
            code: "H".into(),
            name: "Hub".into(),
        };
        store.create_project(&project).unwrap();
        let store: SharedStore = Arc::new(Mutex::new(Box::new(store)));
        Hub::load(store, project.id).unwrap()
    }

    fn account(name: &str, role: Role) -> Account {
        Account {
            name: name.into(),
            role,
        }
    }

    fn device(hub: &Hub, who: &Account, seen: u64, tag: &str) -> (DeviceId, u64) {
        let id = DeviceId::generate();
        let seq = hub
            .submit(
                who,
                &who.name,
                seen,
                Op::Command(Command::CreateDevice {
                    id,
                    tag: tag.into(),
                    placement: Placement::default(),
                    article: None,
                    description: String::new(),
                }),
            )
            .unwrap();
        (id, seq)
    }

    fn rename(
        hub: &Hub,
        who: &Account,
        seen: u64,
        device: DeviceId,
        tag: &str,
    ) -> Result<u64, WireError> {
        hub.submit(
            who,
            &who.name,
            seen,
            Op::Command(Command::RenameDevice {
                device,
                tag: tag.into(),
            }),
        )
    }

    #[test]
    fn edits_based_on_an_old_view_are_rejected() {
        let hub = hub();
        let (anna, ben) = (account("anna", Role::Editor), account("ben", Role::Editor));
        let (k1, seen) = device(&hub, &anna, 0, "K1");
        rename(&hub, &anna, seen, k1, "K2").unwrap();
        let err = rename(&hub, &ben, seen, k1, "K3").unwrap_err();
        assert!(matches!(err, WireError::Stale { .. }), "{err:?}");
        let latest = hub.snapshot().seq;
        rename(&hub, &ben, latest, k1, "K3").unwrap();
        // Own changes never count as stale.
        rename(&hub, &ben, seen, k1, "K4").unwrap();
    }

    #[test]
    fn sheet_locks_cover_symbols_and_wires() {
        let hub = hub();
        let (anna, ben) = (account("anna", Role::Editor), account("ben", Role::Editor));
        let (k1, _) = device(&hub, &anna, 0, "K1");
        let sheet = SheetId::generate();
        let instance = SymbolInstanceId::generate();
        for command in [
            Command::CreateSheet {
                id: sheet,
                number: 1,
                title: String::new(),
                function: None,
                width_mm: 420.0,
                height_mm: 297.0,
                columns: 10,
            },
            Command::PlaceSymbol {
                id: instance,
                sheet,
                device: k1,
                symbol: "coil".into(),
                x: 100.0,
                y: 100.0,
                rotation: 0,
            },
        ] {
            let seen = hub.snapshot().seq;
            hub.submit(&anna, "anna", seen, Op::Command(command))
                .unwrap();
        }
        let instance_ref = ObjectRef::new(ObjectKind::SymbolInstance, instance.as_uuid());
        hub.lock(&anna, "anna", instance_ref).unwrap();
        assert_eq!(
            hub.locks()[0].target,
            ObjectRef::new(ObjectKind::Sheet, sheet.as_uuid())
        );
        let seen = hub.snapshot().seq;
        let moved = |who: &Account| {
            hub.submit(
                who,
                &who.name,
                seen,
                Op::Command(Command::MoveSymbol {
                    instance,
                    x: 140.0,
                    y: 100.0,
                }),
            )
        };
        let err = moved(&ben).unwrap_err();
        assert_eq!(
            err,
            WireError::Locked {
                kind: "sheet".into(),
                id: "/1".into(),
                user: "anna".into()
            }
        );
        assert!(matches!(
            hub.lock(&ben, "ben", instance_ref),
            Err(WireError::Locked { .. })
        ));
        // Deleting the device would remove the symbol from the locked sheet.
        let delete = Command::Delete {
            target: ObjectRef::new(ObjectKind::Device, k1.as_uuid()),
        };
        assert!(matches!(
            hub.submit(&ben, "ben", seen, Op::Command(delete)),
            Err(WireError::Locked { .. })
        ));
        moved(&anna).unwrap();
        hub.release("anna");
        assert!(hub.locks().is_empty());
        let seen = hub.snapshot().seq;
        hub.submit(
            &ben,
            "ben",
            seen,
            Op::Command(Command::MoveSymbol {
                instance,
                x: 180.0,
                y: 100.0,
            }),
        )
        .unwrap();
    }

    #[test]
    fn undo_reverts_only_the_users_own_operations() {
        let hub = hub();
        let (anna, ben) = (account("anna", Role::Editor), account("ben", Role::Editor));
        let (a, _) = device(&hub, &anna, 0, "A1");
        let (b, seen) = device(&hub, &ben, 0, "B1");
        let tags = |hub: &Hub| -> Vec<String> {
            let snapshot = hub.snapshot();
            let mut tags: Vec<String> = snapshot
                .objects
                .iter()
                .filter_map(|o| match o {
                    Object::Device(d) => Some(d.tag.clone()),
                    _ => None,
                })
                .collect();
            tags.sort();
            tags
        };
        hub.submit(&anna, "anna", seen, Op::Undo).unwrap();
        assert_eq!(tags(&hub), ["B1"]);
        let seen = hub.snapshot().seq;
        hub.submit(&anna, "anna", seen, Op::Redo).unwrap();
        assert_eq!(tags(&hub), ["A1", "B1"]);
        assert!(matches!(
            hub.submit(&anna, "anna", seen, Op::Redo),
            Err(WireError::NothingToRedo)
        ));

        let seen = hub.snapshot().seq;
        rename(&hub, &anna, seen, b, "B2").unwrap();
        let seen = hub.snapshot().seq;
        rename(&hub, &ben, seen, b, "B3").unwrap();
        let seen = hub.snapshot().seq;
        let err = hub.submit(&anna, "anna", seen, Op::Undo).unwrap_err();
        assert!(matches!(err, WireError::Stale { .. }), "{err:?}");
        assert_eq!(tags(&hub), ["A1", "B3"]);
        let _ = a;
    }

    #[test]
    fn viewers_cannot_edit_or_lock() {
        let hub = hub();
        let vera = account("vera", Role::Viewer);
        let editor = account("ed", Role::Editor);
        let (k1, _) = device(&hub, &editor, 0, "K1");
        assert_eq!(
            rename(&hub, &vera, 1, k1, "K2").unwrap_err(),
            WireError::Forbidden
        );
        assert_eq!(
            hub.lock(
                &vera,
                "vera",
                ObjectRef::new(ObjectKind::Device, k1.as_uuid())
            )
            .unwrap_err(),
            WireError::Forbidden
        );
    }
}
