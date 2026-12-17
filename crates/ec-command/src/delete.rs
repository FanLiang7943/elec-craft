//! Planning of deletions together with everything that depends on the target.
//!
//! Graphics depending on deleted engineering objects are deleted; engineering
//! objects represented by deleted graphics are kept (model/graphics separation).
//! Edits are ordered so that their inverses, applied in reverse, always refer
//! to objects that already exist again.

use std::collections::{HashMap, HashSet};

use ec_core::{Error, Result};
use ec_model::{
    ArticleId, AttributeDefId, CableId, CableTypeId, ConnectionId, CoreId, DeviceId, Model, NodeId,
    Object, ObjectKind, ObjectRef, PinId, PinOwner, SheetId, StripId, SymbolInstance,
    SymbolInstanceId, TerminalId, WireEnd, WireId,
};

use crate::edit::Edit;

struct Deleter<'a> {
    model: &'a Model,
    edits: Vec<Edit>,
    deleted: HashSet<ObjectRef>,
    /// Instances modified (pins unmapped) but kept.
    modified: HashMap<SymbolInstanceId, SymbolInstance>,
}

impl Deleter<'_> {
    fn remove(&mut self, kind: ObjectKind, id: ec_core::Uuid) {
        let r = ObjectRef::new(kind, id);
        if self.deleted.insert(r) {
            self.edits.push(Edit::Delete(r));
        }
    }

    fn is_deleted(&self, kind: ObjectKind, id: ec_core::Uuid) -> bool {
        self.deleted.contains(&ObjectRef::new(kind, id))
    }

    fn wire(&mut self, id: WireId) {
        self.remove(ObjectKind::Wire, id.as_uuid());
    }

    fn instance(&mut self, id: SymbolInstanceId) {
        let wires: Vec<WireId> = self
            .model
            .wires
            .values()
            .filter(|w| w.touches_instance(id))
            .map(|w| w.id)
            .collect();
        for w in wires {
            self.wire(w);
        }
        self.remove(ObjectKind::SymbolInstance, id.as_uuid());
    }

    fn connection(&mut self, id: ConnectionId) {
        let wires: Vec<WireId> = self.model.wires_of(id).map(|w| w.id).collect();
        for w in wires {
            self.wire(w);
        }
        self.remove(ObjectKind::Connection, id.as_uuid());
    }

    fn pin(&mut self, pin: PinId) {
        let model = self.model;
        for i in model.symbol_instances.values() {
            if self.is_deleted(ObjectKind::SymbolInstance, i.id.as_uuid()) {
                continue;
            }
            let Some(index) = i.pins.iter().position(|p| *p == Some(pin)) else {
                continue;
            };
            let wires: Vec<WireId> = model
                .wires
                .values()
                .filter(|w| {
                    w.ends().iter().any(|e| {
                        matches!(e, WireEnd::Pin { instance, index: k }
                            if *instance == i.id && *k as usize == index)
                    })
                })
                .map(|w| w.id)
                .collect();
            for w in wires {
                self.wire(w);
            }
            let mut changed = self
                .modified
                .get(&i.id)
                .cloned()
                .unwrap_or_else(|| i.clone());
            changed.pins[index] = None;
            self.modified.insert(i.id, changed.clone());
            self.edits.push(Edit::Put(Object::SymbolInstance(changed)));
        }
        let connections: Vec<ConnectionId> = model.connections_of(pin).map(|c| c.id).collect();
        for c in connections {
            self.connection(c);
        }
        self.remove(ObjectKind::Pin, pin.as_uuid());
    }

    fn pins_of(&mut self, owner: PinOwner) {
        let pins: Vec<PinId> = self.model.pins_of(owner).map(|p| p.id).collect();
        for p in pins {
            self.pin(p);
        }
    }

    fn device(&mut self, id: DeviceId) {
        let instances: Vec<SymbolInstanceId> = self.model.instances_of(id).map(|i| i.id).collect();
        for i in instances {
            self.instance(i);
        }
        self.pins_of(PinOwner::Device(id));
        self.remove(ObjectKind::Device, id.as_uuid());
    }

    fn terminal(&mut self, id: TerminalId) {
        self.pins_of(PinOwner::Terminal(id));
        self.remove(ObjectKind::Terminal, id.as_uuid());
    }

    fn strip(&mut self, id: StripId) {
        let terminals: Vec<TerminalId> = self.model.terminals_of(id).iter().map(|t| t.id).collect();
        for t in terminals {
            self.terminal(t);
        }
        self.remove(ObjectKind::Strip, id.as_uuid());
    }

    fn core(&mut self, core: CoreId) {
        let model = self.model;
        for c in model.connections.values().filter(|c| c.core == Some(core)) {
            if !self.is_deleted(ObjectKind::Connection, c.id.as_uuid()) {
                let mut c = c.clone();
                c.core = None;
                self.edits.push(Edit::Put(Object::Connection(c)));
            }
        }
        self.remove(ObjectKind::Core, core.as_uuid());
    }

    fn cable(&mut self, id: CableId) {
        let cores: Vec<CoreId> = self.model.cores_of(id).map(|c| c.id).collect();
        for c in cores {
            self.core(c);
        }
        self.remove(ObjectKind::Cable, id.as_uuid());
    }

    fn sheet(&mut self, id: SheetId) {
        let wires: Vec<WireId> = self.model.wires_on(id).map(|w| w.id).collect();
        for w in wires {
            self.wire(w);
        }
        let instances: Vec<SymbolInstanceId> = self.model.instances_on(id).map(|i| i.id).collect();
        for i in instances {
            self.instance(i);
        }
        self.remove(ObjectKind::Sheet, id.as_uuid());
    }
}

fn node_in_use(model: &Model, node: NodeId) -> bool {
    model.nodes.values().any(|n| n.parent == Some(node))
        || model
            .devices
            .values()
            .any(|d| d.placement.nodes().any(|(_, n)| n == node))
        || model
            .strips
            .values()
            .any(|s| s.placement.nodes().any(|(_, n)| n == node))
        || model
            .cables
            .values()
            .any(|c| c.placement.nodes().any(|(_, n)| n == node))
        || model.sheets.values().any(|s| s.function == Some(node))
}

pub(crate) fn plan_delete(model: &Model, target: ObjectRef) -> Result<Vec<Edit>> {
    if !model.contains(target) {
        return Err(Error::NotFound {
            kind: target.kind.key(),
            id: target.id.to_string(),
        });
    }
    let id = target.id;
    let name = match target.kind {
        ObjectKind::Node => Some(ec_rules::designation::node(model, NodeId(id))),
        ObjectKind::Article => model
            .articles
            .get(&ArticleId(id))
            .map(|a| a.part_number.clone()),
        ObjectKind::AttributeDef => model
            .attribute_defs
            .get(&AttributeDefId(id))
            .map(|d| d.key.clone()),
        ObjectKind::CableType => model
            .cable_types
            .get(&CableTypeId(id))
            .map(|t| t.name.clone()),
        ObjectKind::SymbolDef => model
            .symbol_defs
            .get(&ec_model::SymbolDefId(id))
            .map(|d| d.symbol.name.clone()),
        _ => None,
    };
    let in_use = Error::InUse {
        kind: target.kind.key(),
        id: name.unwrap_or_else(|| id.to_string()),
    };
    let referenced = match target.kind {
        ObjectKind::Node => node_in_use(model, NodeId(id)),
        ObjectKind::Article => model
            .devices
            .values()
            .any(|d| d.article == Some(ArticleId(id))),
        ObjectKind::AttributeDef => {
            let key = &model.attribute_defs[&AttributeDefId(id)].key;
            model
                .devices
                .values()
                .any(|d| d.attributes.contains_key(key))
        }
        ObjectKind::CableType => model
            .cables
            .values()
            .any(|c| c.cable_type == Some(CableTypeId(id))),
        ObjectKind::SymbolDef => {
            crate::schematic::symbol_def_in_use(model, ec_model::SymbolDefId(id))
        }
        _ => false,
    };
    if referenced {
        return Err(in_use);
    }
    let mut d = Deleter {
        model,
        edits: Vec::new(),
        deleted: HashSet::new(),
        modified: HashMap::new(),
    };
    match target.kind {
        ObjectKind::Device => d.device(DeviceId(id)),
        ObjectKind::Pin => d.pin(PinId(id)),
        ObjectKind::Strip => d.strip(StripId(id)),
        ObjectKind::Terminal => d.terminal(TerminalId(id)),
        ObjectKind::Cable => d.cable(CableId(id)),
        ObjectKind::Core => d.core(CoreId(id)),
        ObjectKind::Connection => d.connection(ConnectionId(id)),
        ObjectKind::Sheet => d.sheet(SheetId(id)),
        ObjectKind::SymbolInstance => d.instance(SymbolInstanceId(id)),
        ObjectKind::Wire => d.wire(WireId(id)),
        ObjectKind::Node
        | ObjectKind::Article
        | ObjectKind::AttributeDef
        | ObjectKind::CableType
        | ObjectKind::SymbolDef => d.remove(target.kind, id),
    }
    Ok(d.edits)
}
