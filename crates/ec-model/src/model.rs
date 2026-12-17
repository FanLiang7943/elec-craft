use std::collections::BTreeMap;

use ec_core::{Error, Result};

use crate::{
    Article, ArticleId, Aspect, AttributeDef, AttributeDefId, Cable, CableId, CableType,
    CableTypeId, Connection, ConnectionId, Core, CoreId, Device, DeviceId, NodeId, Object,
    ObjectKind, ObjectRef, Pin, PinId, PinOwner, Placement, Project, Sheet, SheetId, StripId,
    StructureNode, SymbolDef, SymbolDefId, SymbolInstance, SymbolInstanceId, SymbolRole, Terminal,
    TerminalId, TerminalStrip, Wire, WireEnd, WireId,
};
use ec_symbol::Symbol;

/// All engineering data of one project, held in memory.
///
/// Maps are keyed by UUID v7 identifiers, so iteration follows creation order.
#[derive(Clone, PartialEq, Debug)]
pub struct Model {
    pub project: Project,
    pub nodes: BTreeMap<NodeId, StructureNode>,
    pub articles: BTreeMap<ArticleId, Article>,
    pub attribute_defs: BTreeMap<AttributeDefId, AttributeDef>,
    pub devices: BTreeMap<DeviceId, Device>,
    pub pins: BTreeMap<PinId, Pin>,
    pub strips: BTreeMap<StripId, TerminalStrip>,
    pub terminals: BTreeMap<TerminalId, Terminal>,
    pub cable_types: BTreeMap<CableTypeId, CableType>,
    pub cables: BTreeMap<CableId, Cable>,
    pub cores: BTreeMap<CoreId, Core>,
    pub connections: BTreeMap<ConnectionId, Connection>,
    pub sheets: BTreeMap<SheetId, Sheet>,
    pub symbol_instances: BTreeMap<SymbolInstanceId, SymbolInstance>,
    pub wires: BTreeMap<WireId, Wire>,
    pub symbol_defs: BTreeMap<SymbolDefId, SymbolDef>,
}

fn not_found(kind: ObjectKind, id: impl ToString) -> Error {
    Error::NotFound {
        kind: kind.key(),
        id: id.to_string(),
    }
}

impl Model {
    pub fn new(project: Project) -> Self {
        Self {
            project,
            nodes: BTreeMap::new(),
            articles: BTreeMap::new(),
            attribute_defs: BTreeMap::new(),
            devices: BTreeMap::new(),
            pins: BTreeMap::new(),
            strips: BTreeMap::new(),
            terminals: BTreeMap::new(),
            cable_types: BTreeMap::new(),
            cables: BTreeMap::new(),
            cores: BTreeMap::new(),
            connections: BTreeMap::new(),
            sheets: BTreeMap::new(),
            symbol_instances: BTreeMap::new(),
            wires: BTreeMap::new(),
            symbol_defs: BTreeMap::new(),
        }
    }

    pub fn get(&self, r: ObjectRef) -> Option<Object> {
        let id = r.id;
        match r.kind {
            ObjectKind::Node => self.nodes.get(&NodeId(id)).cloned().map(Object::Node),
            ObjectKind::Article => self
                .articles
                .get(&ArticleId(id))
                .cloned()
                .map(Object::Article),
            ObjectKind::AttributeDef => self
                .attribute_defs
                .get(&AttributeDefId(id))
                .cloned()
                .map(Object::AttributeDef),
            ObjectKind::Device => self.devices.get(&DeviceId(id)).cloned().map(Object::Device),
            ObjectKind::Pin => self.pins.get(&PinId(id)).cloned().map(Object::Pin),
            ObjectKind::Strip => self.strips.get(&StripId(id)).cloned().map(Object::Strip),
            ObjectKind::Terminal => self
                .terminals
                .get(&TerminalId(id))
                .cloned()
                .map(Object::Terminal),
            ObjectKind::CableType => self
                .cable_types
                .get(&CableTypeId(id))
                .cloned()
                .map(Object::CableType),
            ObjectKind::Cable => self.cables.get(&CableId(id)).cloned().map(Object::Cable),
            ObjectKind::Core => self.cores.get(&CoreId(id)).cloned().map(Object::Core),
            ObjectKind::Connection => self
                .connections
                .get(&ConnectionId(id))
                .cloned()
                .map(Object::Connection),
            ObjectKind::Sheet => self.sheets.get(&SheetId(id)).cloned().map(Object::Sheet),
            ObjectKind::SymbolInstance => self
                .symbol_instances
                .get(&SymbolInstanceId(id))
                .cloned()
                .map(Object::SymbolInstance),
            ObjectKind::Wire => self.wires.get(&WireId(id)).cloned().map(Object::Wire),
            ObjectKind::SymbolDef => self
                .symbol_defs
                .get(&SymbolDefId(id))
                .cloned()
                .map(Object::SymbolDef),
        }
    }

    pub fn contains(&self, r: ObjectRef) -> bool {
        let id = r.id;
        match r.kind {
            ObjectKind::Node => self.nodes.contains_key(&NodeId(id)),
            ObjectKind::Article => self.articles.contains_key(&ArticleId(id)),
            ObjectKind::AttributeDef => self.attribute_defs.contains_key(&AttributeDefId(id)),
            ObjectKind::Device => self.devices.contains_key(&DeviceId(id)),
            ObjectKind::Pin => self.pins.contains_key(&PinId(id)),
            ObjectKind::Strip => self.strips.contains_key(&StripId(id)),
            ObjectKind::Terminal => self.terminals.contains_key(&TerminalId(id)),
            ObjectKind::CableType => self.cable_types.contains_key(&CableTypeId(id)),
            ObjectKind::Cable => self.cables.contains_key(&CableId(id)),
            ObjectKind::Core => self.cores.contains_key(&CoreId(id)),
            ObjectKind::Connection => self.connections.contains_key(&ConnectionId(id)),
            ObjectKind::Sheet => self.sheets.contains_key(&SheetId(id)),
            ObjectKind::SymbolInstance => self.symbol_instances.contains_key(&SymbolInstanceId(id)),
            ObjectKind::Wire => self.wires.contains_key(&WireId(id)),
            ObjectKind::SymbolDef => self.symbol_defs.contains_key(&SymbolDefId(id)),
        }
    }

    /// Inserts or replaces an object as-is (no validation); returns the previous version.
    pub fn put(&mut self, object: Object) -> Option<Object> {
        match object {
            Object::Node(o) => self.nodes.insert(o.id, o).map(Object::Node),
            Object::Article(o) => self.articles.insert(o.id, o).map(Object::Article),
            Object::AttributeDef(o) => self
                .attribute_defs
                .insert(o.id, o)
                .map(Object::AttributeDef),
            Object::Device(o) => self.devices.insert(o.id, o).map(Object::Device),
            Object::Pin(o) => self.pins.insert(o.id, o).map(Object::Pin),
            Object::Strip(o) => self.strips.insert(o.id, o).map(Object::Strip),
            Object::Terminal(o) => self.terminals.insert(o.id, o).map(Object::Terminal),
            Object::CableType(o) => self.cable_types.insert(o.id, o).map(Object::CableType),
            Object::Cable(o) => self.cables.insert(o.id, o).map(Object::Cable),
            Object::Core(o) => self.cores.insert(o.id, o).map(Object::Core),
            Object::Connection(o) => self.connections.insert(o.id, o).map(Object::Connection),
            Object::Sheet(o) => self.sheets.insert(o.id, o).map(Object::Sheet),
            Object::SymbolInstance(o) => self
                .symbol_instances
                .insert(o.id, o)
                .map(Object::SymbolInstance),
            Object::Wire(o) => self.wires.insert(o.id, o).map(Object::Wire),
            Object::SymbolDef(o) => self.symbol_defs.insert(o.id, o).map(Object::SymbolDef),
        }
    }

    pub fn remove(&mut self, r: ObjectRef) -> Option<Object> {
        let id = r.id;
        match r.kind {
            ObjectKind::Node => self.nodes.remove(&NodeId(id)).map(Object::Node),
            ObjectKind::Article => self.articles.remove(&ArticleId(id)).map(Object::Article),
            ObjectKind::AttributeDef => self
                .attribute_defs
                .remove(&AttributeDefId(id))
                .map(Object::AttributeDef),
            ObjectKind::Device => self.devices.remove(&DeviceId(id)).map(Object::Device),
            ObjectKind::Pin => self.pins.remove(&PinId(id)).map(Object::Pin),
            ObjectKind::Strip => self.strips.remove(&StripId(id)).map(Object::Strip),
            ObjectKind::Terminal => self.terminals.remove(&TerminalId(id)).map(Object::Terminal),
            ObjectKind::CableType => self
                .cable_types
                .remove(&CableTypeId(id))
                .map(Object::CableType),
            ObjectKind::Cable => self.cables.remove(&CableId(id)).map(Object::Cable),
            ObjectKind::Core => self.cores.remove(&CoreId(id)).map(Object::Core),
            ObjectKind::Connection => self
                .connections
                .remove(&ConnectionId(id))
                .map(Object::Connection),
            ObjectKind::Sheet => self.sheets.remove(&SheetId(id)).map(Object::Sheet),
            ObjectKind::SymbolInstance => self
                .symbol_instances
                .remove(&SymbolInstanceId(id))
                .map(Object::SymbolInstance),
            ObjectKind::Wire => self.wires.remove(&WireId(id)).map(Object::Wire),
            ObjectKind::SymbolDef => self
                .symbol_defs
                .remove(&SymbolDefId(id))
                .map(Object::SymbolDef),
        }
    }

    /// All objects, ordered so that referenced objects come before referencing ones.
    pub fn objects(&self) -> Vec<Object> {
        let mut out = Vec::new();
        out.extend(self.nodes.values().cloned().map(Object::Node));
        out.extend(self.articles.values().cloned().map(Object::Article));
        out.extend(
            self.attribute_defs
                .values()
                .cloned()
                .map(Object::AttributeDef),
        );
        out.extend(self.devices.values().cloned().map(Object::Device));
        out.extend(self.strips.values().cloned().map(Object::Strip));
        out.extend(self.terminals.values().cloned().map(Object::Terminal));
        out.extend(self.pins.values().cloned().map(Object::Pin));
        out.extend(self.cable_types.values().cloned().map(Object::CableType));
        out.extend(self.cables.values().cloned().map(Object::Cable));
        out.extend(self.cores.values().cloned().map(Object::Core));
        out.extend(self.connections.values().cloned().map(Object::Connection));
        out.extend(self.symbol_defs.values().cloned().map(Object::SymbolDef));
        out.extend(self.sheets.values().cloned().map(Object::Sheet));
        out.extend(
            self.symbol_instances
                .values()
                .cloned()
                .map(Object::SymbolInstance),
        );
        out.extend(self.wires.values().cloned().map(Object::Wire));
        out
    }

    /// Checks that every reference held by `object` points to an existing object
    /// of the right kind, and that values are internally consistent.
    pub fn check_references(&self, object: &Object) -> Result<()> {
        match object {
            Object::Node(n) => {
                if let Some(parent) = n.parent {
                    let p = self
                        .nodes
                        .get(&parent)
                        .ok_or_else(|| not_found(ObjectKind::Node, parent))?;
                    if p.aspect != n.aspect {
                        return Err(Error::InvalidValue {
                            field: "parent",
                            value: p.code.clone(),
                        });
                    }
                    if self.node_ancestors(parent).any(|a| a == n.id) {
                        return Err(Error::InvalidValue {
                            field: "parent",
                            value: p.code.clone(),
                        });
                    }
                }
                Ok(())
            }
            Object::Article(_)
            | Object::AttributeDef(_)
            | Object::CableType(_)
            | Object::SymbolDef(_) => Ok(()),
            Object::Device(d) => {
                self.check_placement(&d.placement)?;
                if let Some(a) = d.article
                    && !self.articles.contains_key(&a)
                {
                    return Err(not_found(ObjectKind::Article, a));
                }
                for (key, value) in &d.attributes {
                    let def = self.attribute_def(key).ok_or_else(|| Error::NotFound {
                        kind: ObjectKind::AttributeDef.key(),
                        id: key.clone(),
                    })?;
                    if def.value_type != value.value_type() {
                        return Err(Error::TypeMismatch {
                            key: key.clone(),
                            expected: def.value_type.key(),
                        });
                    }
                }
                Ok(())
            }
            Object::Pin(p) => match p.owner {
                PinOwner::Device(d) if !self.devices.contains_key(&d) => {
                    Err(not_found(ObjectKind::Device, d))
                }
                PinOwner::Terminal(t) if !self.terminals.contains_key(&t) => {
                    Err(not_found(ObjectKind::Terminal, t))
                }
                _ => Ok(()),
            },
            Object::Strip(s) => self.check_placement(&s.placement),
            Object::Terminal(t) => {
                if self.strips.contains_key(&t.strip) {
                    Ok(())
                } else {
                    Err(not_found(ObjectKind::Strip, t.strip))
                }
            }
            Object::Cable(c) => {
                self.check_placement(&c.placement)?;
                match c.cable_type {
                    Some(t) if !self.cable_types.contains_key(&t) => {
                        Err(not_found(ObjectKind::CableType, t))
                    }
                    _ => Ok(()),
                }
            }
            Object::Core(c) => {
                if self.cables.contains_key(&c.cable) {
                    Ok(())
                } else {
                    Err(not_found(ObjectKind::Cable, c.cable))
                }
            }
            Object::Connection(c) => {
                for pin in [c.from, c.to] {
                    if !self.pins.contains_key(&pin) {
                        return Err(not_found(ObjectKind::Pin, pin));
                    }
                }
                if c.from == c.to {
                    return Err(Error::InvalidValue {
                        field: "pin",
                        value: c.from.to_string(),
                    });
                }
                match c.core {
                    Some(core) if !self.cores.contains_key(&core) => {
                        Err(not_found(ObjectKind::Core, core))
                    }
                    _ => Ok(()),
                }
            }
            Object::Sheet(s) => self.check_placement(&Placement {
                function: s.function,
                ..Placement::default()
            }),
            Object::SymbolInstance(i) => {
                if !self.sheets.contains_key(&i.sheet) {
                    return Err(not_found(ObjectKind::Sheet, i.sheet));
                }
                if !self.devices.contains_key(&i.device) {
                    return Err(not_found(ObjectKind::Device, i.device));
                }
                for pin in i.pins.iter().flatten() {
                    match self.pins.get(pin) {
                        Some(p) if p.owner == PinOwner::Device(i.device) => {}
                        Some(_) => {
                            return Err(Error::InvalidValue {
                                field: "pin",
                                value: pin.to_string(),
                            });
                        }
                        None => return Err(not_found(ObjectKind::Pin, pin)),
                    }
                }
                Ok(())
            }
            Object::Wire(w) => {
                if !self.sheets.contains_key(&w.sheet) {
                    return Err(not_found(ObjectKind::Sheet, w.sheet));
                }
                let c = self
                    .connections
                    .get(&w.connection)
                    .ok_or_else(|| not_found(ObjectKind::Connection, w.connection))?;
                let mut shown = Vec::new();
                for end in w.ends() {
                    if let WireEnd::Pin { instance, index } = end {
                        let pin = self.wire_end_pin(w.sheet, instance, index)?;
                        if !c.touches(pin) {
                            return Err(Error::InvalidValue {
                                field: "pin",
                                value: pin.to_string(),
                            });
                        }
                        shown.push(pin);
                    }
                }
                if shown.len() == 2 && shown[0] == shown[1] {
                    return Err(Error::InvalidValue {
                        field: "pin",
                        value: shown[0].to_string(),
                    });
                }
                Ok(())
            }
        }
    }

    /// The device pin shown at a wire end on `sheet`.
    fn wire_end_pin(
        &self,
        sheet: SheetId,
        instance: SymbolInstanceId,
        index: u32,
    ) -> Result<PinId> {
        let i = self
            .symbol_instances
            .get(&instance)
            .ok_or_else(|| not_found(ObjectKind::SymbolInstance, instance))?;
        if i.sheet != sheet {
            return Err(Error::InvalidValue {
                field: "placement",
                value: instance.to_string(),
            });
        }
        i.pins
            .get(index as usize)
            .copied()
            .flatten()
            .ok_or_else(|| Error::InvalidValue {
                field: "pin",
                value: index.to_string(),
            })
    }

    fn check_placement(&self, placement: &Placement) -> Result<()> {
        for (aspect, id) in placement.nodes() {
            let node = self
                .nodes
                .get(&id)
                .ok_or_else(|| not_found(ObjectKind::Node, id))?;
            if node.aspect != aspect {
                return Err(Error::InvalidValue {
                    field: "placement",
                    value: node.code.clone(),
                });
            }
        }
        Ok(())
    }

    /// The node itself followed by its ancestors up to the root.
    pub fn node_ancestors(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let mut next = self.nodes.get(&id).map(|n| n.id);
        let mut guard = self.nodes.len() + 1;
        std::iter::from_fn(move || {
            let current = next?;
            guard = guard.checked_sub(1)?;
            next = self.nodes.get(&current).and_then(|n| n.parent);
            Some(current)
        })
    }

    pub fn child_nodes(&self, parent: Option<NodeId>, aspect: Aspect) -> Vec<&StructureNode> {
        self.nodes
            .values()
            .filter(|n| n.parent == parent && n.aspect == aspect)
            .collect()
    }

    pub fn attribute_def(&self, key: &str) -> Option<&AttributeDef> {
        self.attribute_defs.values().find(|d| d.key == key)
    }

    pub fn article_by_part_number(&self, part_number: &str) -> Option<&Article> {
        self.articles
            .values()
            .find(|a| a.part_number == part_number)
    }

    pub fn cable_type_by_name(&self, name: &str) -> Option<&CableType> {
        self.cable_types.values().find(|t| t.name == name)
    }

    pub fn pins_of(&self, owner: PinOwner) -> impl Iterator<Item = &Pin> + '_ {
        self.pins.values().filter(move |p| p.owner == owner)
    }

    /// Terminals of a strip, ordered by position.
    pub fn terminals_of(&self, strip: StripId) -> Vec<&Terminal> {
        let mut terminals: Vec<_> = self
            .terminals
            .values()
            .filter(|t| t.strip == strip)
            .collect();
        terminals.sort_by_key(|t| (t.position, t.id));
        terminals
    }

    pub fn cores_of(&self, cable: CableId) -> impl Iterator<Item = &Core> + '_ {
        self.cores.values().filter(move |c| c.cable == cable)
    }

    pub fn connections_of(&self, pin: PinId) -> impl Iterator<Item = &Connection> + '_ {
        self.connections.values().filter(move |c| c.touches(pin))
    }

    /// The symbol named `name`: a project definition, else a built-in symbol.
    pub fn symbol(&self, name: &str) -> Option<&Symbol> {
        self.symbol_def_by_name(name)
            .map(|d| &d.symbol)
            .or_else(|| ec_symbol::get(name))
    }

    pub fn symbol_def_by_name(&self, name: &str) -> Option<&SymbolDef> {
        self.symbol_defs.values().find(|d| d.symbol.name == name)
    }

    /// Names of all available symbols: built-in ones first, then project ones.
    pub fn symbol_names(&self) -> Vec<String> {
        let mut names: Vec<String> = ec_symbol::library()
            .iter()
            .map(|s| s.name.clone())
            .collect();
        let mut own: Vec<String> = self
            .symbol_defs
            .values()
            .map(|d| d.symbol.name.clone())
            .filter(|n| !names.contains(n))
            .collect();
        own.sort();
        names.extend(own);
        names
    }

    pub fn sheet_by_number(&self, number: u32) -> Option<&Sheet> {
        self.sheets.values().find(|s| s.number == number)
    }

    /// Sheets ordered by page number.
    pub fn sheets_in_order(&self) -> Vec<&Sheet> {
        let mut sheets: Vec<_> = self.sheets.values().collect();
        sheets.sort_by_key(|s| s.number);
        sheets
    }

    pub fn instances_of(&self, device: DeviceId) -> impl Iterator<Item = &SymbolInstance> + '_ {
        self.symbol_instances
            .values()
            .filter(move |i| i.device == device)
    }

    pub fn main_instance(&self, device: DeviceId) -> Option<&SymbolInstance> {
        self.instances_of(device)
            .find(|i| i.role == SymbolRole::Main)
    }

    pub fn instances_on(&self, sheet: SheetId) -> impl Iterator<Item = &SymbolInstance> + '_ {
        self.symbol_instances
            .values()
            .filter(move |i| i.sheet == sheet)
    }

    pub fn wires_on(&self, sheet: SheetId) -> impl Iterator<Item = &Wire> + '_ {
        self.wires.values().filter(move |w| w.sheet == sheet)
    }

    pub fn wires_of(&self, connection: ConnectionId) -> impl Iterator<Item = &Wire> + '_ {
        self.wires
            .values()
            .filter(move |w| w.connection == connection)
    }

    /// The symbol instance and pin index showing a device pin, if any.
    pub fn pin_shown_at(&self, pin: PinId) -> Option<(&SymbolInstance, u32)> {
        self.symbol_instances.values().find_map(|i| {
            i.pins
                .iter()
                .position(|p| *p == Some(pin))
                .map(|index| (i, index as u32))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AttrType, AttrValue, ProjectId};

    fn model() -> Model {
        Model::new(Project {
            id: ProjectId::generate(),
            rev: 1,
            code: "T".into(),
            name: "Test".into(),
        })
    }

    fn node(model: &mut Model, aspect: Aspect, parent: Option<NodeId>) -> NodeId {
        let id = NodeId::generate();
        model.put(Object::Node(StructureNode {
            id,
            rev: 1,
            aspect,
            code: "N".into(),
            description: String::new(),
            parent,
        }));
        id
    }

    fn device(placement: Placement) -> Device {
        Device {
            id: DeviceId::generate(),
            rev: 0,
            tag: "K1".into(),
            placement,
            article: None,
            description: String::new(),
            attributes: BTreeMap::new(),
        }
    }

    #[test]
    fn placement_nodes_must_have_the_matching_aspect() {
        let mut m = model();
        let location = node(&mut m, Aspect::Location, None);
        let wrong = device(Placement {
            function: Some(location),
            ..Placement::default()
        });
        assert!(matches!(
            m.check_references(&Object::Device(wrong)),
            Err(Error::InvalidValue {
                field: "placement",
                ..
            })
        ));
        let right = device(Placement {
            location: Some(location),
            ..Placement::default()
        });
        assert!(m.check_references(&Object::Device(right)).is_ok());
    }

    #[test]
    fn structure_nodes_cannot_form_cycles_or_mix_aspects() {
        let mut m = model();
        let root = node(&mut m, Aspect::Function, None);
        let child = node(&mut m, Aspect::Function, Some(root));
        let mut cyclic = m.nodes[&root].clone();
        cyclic.parent = Some(child);
        assert!(m.check_references(&Object::Node(cyclic)).is_err());

        let mut mixed = m.nodes[&child].clone();
        mixed.aspect = Aspect::Location;
        assert!(m.check_references(&Object::Node(mixed)).is_err());
    }

    #[test]
    fn device_attributes_must_be_defined_with_matching_type() {
        let mut m = model();
        m.put(Object::AttributeDef(AttributeDef {
            id: AttributeDefId::generate(),
            rev: 1,
            key: "voltage".into(),
            value_type: AttrType::Real,
            unit: None,
            description: String::new(),
        }));
        let mut d = device(Placement::default());
        d.attributes
            .insert("voltage".into(), AttrValue::Integer(24));
        assert!(matches!(
            m.check_references(&Object::Device(d.clone())),
            Err(Error::TypeMismatch { .. })
        ));
        d.attributes.insert("voltage".into(), AttrValue::Real(24.0));
        assert!(m.check_references(&Object::Device(d)).is_ok());
    }

    #[test]
    fn connections_need_two_distinct_existing_pins() {
        let mut m = model();
        let d = device(Placement::default());
        let owner = PinOwner::Device(d.id);
        m.put(Object::Device(d));
        let pin = PinId::generate();
        m.put(Object::Pin(Pin {
            id: pin,
            rev: 1,
            owner,
            name: "1".into(),
        }));
        let connection = |to| Connection {
            id: ConnectionId::generate(),
            rev: 0,
            from: pin,
            to,
            core: None,
            cross_section_mm2: None,
            color: None,
            potential_name: None,
        };
        assert!(
            m.check_references(&Object::Connection(connection(pin)))
                .is_err()
        );
        assert!(
            m.check_references(&Object::Connection(connection(PinId::generate())))
                .is_err()
        );
    }
}
