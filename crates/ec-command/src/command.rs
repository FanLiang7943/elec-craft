use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use ec_core::{Error, Result};
use ec_model::{
    Article, ArticleId, Aspect, AttrType, AttrValue, AttributeDef, AttributeDefId, Cable, CableId,
    CableType, CableTypeId, Connection, ConnectionId, Core, CoreId, Device, DeviceId, Model,
    NodeId, Object, ObjectKind, ObjectRef, Pin, PinId, PinOwner, Placement, SheetId, StripId,
    StructureNode, SymbolDefId, SymbolInstanceId, Terminal, TerminalId, TerminalStrip, WireId,
};
use ec_rules::{allocation, designation, numbering, potential};
use ec_symbol::Symbol;

use crate::delete::plan_delete;
use crate::edit::{Change, Edit};
use crate::schematic::{self, PinRef};

/// Maximum number of terminals added by one command.
pub const MAX_TERMINALS_PER_COMMAND: u32 = 1000;

/// Names of the pins created for every terminal.
pub const TERMINAL_PIN_NAMES: [&str; 2] = ["1", "2"];

/// The revision an object must have (`None`: the object must not exist)
/// for a [`Command::Revert`] to apply.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Expect {
    pub target: ObjectRef,
    pub rev: Option<u64>,
}

impl Expect {
    /// The state of every object touched by `changes` right after them.
    pub fn after(changes: &[Change]) -> Vec<Expect> {
        let mut state: std::collections::BTreeMap<ObjectRef, Option<u64>> = Default::default();
        for change in changes {
            match change {
                Change::Put { object } => state.insert(object.obj_ref(), Some(object.rev())),
                Change::Delete { target, .. } => state.insert(*target, None),
            };
        }
        state
            .into_iter()
            .map(|(target, rev)| Expect { target, rev })
            .collect()
    }
}

/// A user-level modification of the model.
///
/// IDs of created objects are part of the command, so that a journaled
/// command identifies exactly the objects it created.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    CreateNode {
        id: NodeId,
        aspect: Aspect,
        code: String,
        parent: Option<NodeId>,
        description: String,
    },
    CreateArticle {
        id: ArticleId,
        part_number: String,
        manufacturer: String,
        description: String,
        pin_names: Vec<String>,
    },
    DefineAttribute {
        id: AttributeDefId,
        key: String,
        value_type: AttrType,
        unit: Option<String>,
        description: String,
    },
    CreateDevice {
        id: DeviceId,
        tag: String,
        placement: Placement,
        article: Option<ArticleId>,
        description: String,
    },
    RenameDevice {
        device: DeviceId,
        tag: String,
    },
    SetDeviceDescription {
        device: DeviceId,
        description: String,
    },
    AddPin {
        id: PinId,
        device: DeviceId,
        name: String,
    },
    SetAttribute {
        device: DeviceId,
        key: String,
        value: Option<AttrValue>,
    },
    CreateStrip {
        id: StripId,
        tag: String,
        placement: Placement,
        description: String,
    },
    AddTerminals {
        strip: StripId,
        count: u32,
    },
    RenumberTerminals {
        strip: StripId,
        start: u32,
    },
    SetBridge {
        terminal: TerminalId,
        bridge: Option<u32>,
    },
    RenameTerminal {
        terminal: TerminalId,
        name: String,
    },
    /// Moves a terminal to the 1-based `position` within its strip.
    MoveTerminal {
        terminal: TerminalId,
        position: u32,
    },
    /// Routes connections through free terminals of a strip, in position
    /// order, adding terminals when none are free. Each connection is split:
    /// the field side keeps the connection (and its core) on the external
    /// pin, a new connection joins the internal pin to the local side.
    AllocateTerminals {
        strip: StripId,
        connections: Vec<ConnectionId>,
    },
    /// Applies recorded edits (the inverse of an earlier operation) if every
    /// object still has its expected revision. Used for per-user undo and
    /// redo in multi-user mode, where other users may have changed the model.
    Revert {
        expect: Vec<Expect>,
        edits: Vec<Edit>,
    },
    /// Changes the type and length of a cable. A new type replaces the cores
    /// and is only allowed while no core carries a connection.
    UpdateCable {
        cable: CableId,
        cable_type: Option<CableTypeId>,
        length_m: Option<f64>,
    },
    CreateCableType {
        id: CableTypeId,
        name: String,
        cross_section_mm2: Option<f64>,
        shielded: bool,
        core_names: Vec<String>,
    },
    CreateCable {
        id: CableId,
        tag: String,
        placement: Placement,
        cable_type: Option<CableTypeId>,
        length_m: Option<f64>,
    },
    Connect {
        id: ConnectionId,
        from: PinId,
        to: PinId,
        core: Option<CoreId>,
        cross_section_mm2: Option<f64>,
        color: Option<String>,
    },
    AssignCore {
        connection: ConnectionId,
        core: Option<CoreId>,
    },
    /// Sets the cross-section and color of a connection (`None` clears them).
    UpdateConnection {
        connection: ConnectionId,
        cross_section_mm2: Option<f64>,
        color: Option<String>,
    },
    /// Names (or, with `None`, unnames) the potential that contains `pin`.
    NamePotential {
        pin: PinId,
        name: Option<String>,
    },
    /// Deletes an object together with the objects that depend on it.
    Delete {
        target: ObjectRef,
    },
    CreateSheet {
        id: SheetId,
        number: u32,
        title: String,
        function: Option<NodeId>,
        width_mm: f32,
        height_mm: f32,
        columns: u32,
    },
    /// Draws a device on a sheet; device pins are assigned automatically.
    PlaceSymbol {
        id: SymbolInstanceId,
        sheet: SheetId,
        device: DeviceId,
        symbol: String,
        x: f32,
        y: f32,
        rotation: u16,
    },
    MoveSymbol {
        instance: SymbolInstanceId,
        x: f32,
        y: f32,
    },
    RotateSymbol {
        instance: SymbolInstanceId,
        rotation: u16,
    },
    /// Draws a wire between two symbol pins (creating the connection if
    /// needed). `second_id` is used when the pins lie on different sheets.
    DrawWire {
        id: WireId,
        second_id: WireId,
        connection: ConnectionId,
        from: PinRef,
        to: PinRef,
    },
    /// Creates or updates a project symbol definition.
    SaveSymbol {
        id: SymbolDefId,
        symbol: Symbol,
    },
    UpdateSheet {
        sheet: SheetId,
        number: u32,
        title: String,
        function: Option<NodeId>,
    },
    /// Sets the bend points of a wire; an empty list restores automatic routing.
    SetWireVertices {
        wire: WireId,
        vertices: Vec<[f32; 2]>,
    },
    /// Several commands executed and undone as one step.
    Batch {
        commands: Vec<Command>,
    },
}

impl Command {
    /// Message ID of the command name, for history display.
    pub fn label_id(&self) -> &'static str {
        match self {
            Command::CreateNode { .. } => "command-create-node",
            Command::CreateArticle { .. } => "command-create-article",
            Command::DefineAttribute { .. } => "command-define-attribute",
            Command::CreateDevice { .. } => "command-create-device",
            Command::RenameDevice { .. } => "command-rename-device",
            Command::SetDeviceDescription { .. } => "command-set-device-description",
            Command::AddPin { .. } => "command-add-pin",
            Command::SetAttribute { .. } => "command-set-attribute",
            Command::CreateStrip { .. } => "command-create-strip",
            Command::AddTerminals { .. } => "command-add-terminals",
            Command::RenumberTerminals { .. } => "command-renumber-terminals",
            Command::SetBridge { .. } => "command-set-bridge",
            Command::RenameTerminal { .. } => "command-rename-terminal",
            Command::MoveTerminal { .. } => "command-move-terminal",
            Command::UpdateCable { .. } => "command-update-cable",
            Command::AllocateTerminals { .. } => "command-allocate-terminals",
            Command::Revert { .. } => "command-revert",
            Command::CreateCableType { .. } => "command-create-cable-type",
            Command::CreateCable { .. } => "command-create-cable",
            Command::Connect { .. } => "command-connect",
            Command::AssignCore { .. } => "command-assign-core",
            Command::UpdateConnection { .. } => "command-update-connection",
            Command::NamePotential { .. } => "command-name-potential",
            Command::Delete { .. } => "command-delete",
            Command::CreateSheet { .. } => "command-create-sheet",
            Command::PlaceSymbol { .. } => "command-place-symbol",
            Command::MoveSymbol { .. } => "command-move-symbol",
            Command::RotateSymbol { .. } => "command-rotate-symbol",
            Command::DrawWire { .. } => "command-draw-wire",
            Command::SaveSymbol { .. } => "command-save-symbol",
            Command::UpdateSheet { .. } => "command-update-sheet",
            Command::SetWireVertices { .. } => "command-set-wire-vertices",
            Command::Batch { commands } => {
                commands.last().map_or("command-batch", Command::label_id)
            }
        }
    }
}

fn not_found(kind: ObjectKind, id: impl ToString) -> Error {
    Error::NotFound {
        kind: kind.key(),
        id: id.to_string(),
    }
}

fn invalid(field: &'static str, value: impl Into<String>) -> Error {
    Error::InvalidValue {
        field,
        value: value.into(),
    }
}

fn require_code(field: &'static str, code: &str) -> Result<()> {
    if designation::is_valid_code(code) {
        Ok(())
    } else {
        Err(invalid(field, code))
    }
}

fn require_names(names: &[String]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for name in names {
        if !designation::is_valid_name(name) {
            return Err(invalid("name", name.as_str()));
        }
        if !seen.insert(name.as_str()) {
            return Err(Error::Duplicate {
                kind: "pin",
                value: name.clone(),
            });
        }
    }
    Ok(())
}

fn require_text(field: &'static str, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        Err(invalid(field, text))
    } else {
        Ok(())
    }
}

fn require_cross_section(value: Option<f64>) -> Result<()> {
    match value {
        Some(cs) if !cs.is_finite() || cs <= 0.0 => Err(invalid("value", cs.to_string())),
        _ => Ok(()),
    }
}

fn ensure_core_free(model: &Model, core: CoreId, except: Option<ConnectionId>) -> Result<()> {
    let c = model
        .cores
        .get(&core)
        .ok_or_else(|| not_found(ObjectKind::Core, core))?;
    let used = model
        .connections
        .values()
        .any(|conn| conn.core == Some(core) && Some(conn.id) != except);
    if used {
        Err(Error::InUse {
            kind: ObjectKind::Core.key(),
            id: designation::core(model, c),
        })
    } else {
        Ok(())
    }
}

fn pin_edits(owner: PinOwner, names: &[impl AsRef<str>]) -> impl Iterator<Item = Edit> + '_ {
    names.iter().map(move |name| {
        Edit::Put(Object::Pin(Pin {
            id: PinId::generate(),
            rev: 0,
            owner,
            name: name.as_ref().to_owned(),
        }))
    })
}

/// Translates a command into edits, validating it against the current model.
pub(crate) fn plan(model: &Model, command: &Command) -> Result<Vec<Edit>> {
    match command {
        Command::CreateNode {
            id,
            aspect,
            code,
            parent,
            description,
        } => {
            require_code("code", code)?;
            let sibling_exists = model
                .child_nodes(*parent, *aspect)
                .iter()
                .any(|n| &n.code == code);
            if sibling_exists {
                let prefix = parent
                    .map(|p| designation::node(model, p))
                    .unwrap_or_default();
                return Err(Error::Duplicate {
                    kind: ObjectKind::Node.key(),
                    value: format!("{prefix}{}{code}", aspect.prefix()),
                });
            }
            Ok(vec![Edit::Put(Object::Node(StructureNode {
                id: *id,
                rev: 0,
                aspect: *aspect,
                code: code.clone(),
                description: description.clone(),
                parent: *parent,
            }))])
        }

        Command::CreateArticle {
            id,
            part_number,
            manufacturer,
            description,
            pin_names,
        } => {
            require_text("name", part_number)?;
            if model.article_by_part_number(part_number).is_some() {
                return Err(Error::Duplicate {
                    kind: ObjectKind::Article.key(),
                    value: part_number.clone(),
                });
            }
            require_names(pin_names)?;
            Ok(vec![Edit::Put(Object::Article(Article {
                id: *id,
                rev: 0,
                part_number: part_number.clone(),
                manufacturer: manufacturer.clone(),
                description: description.clone(),
                pin_names: pin_names.clone(),
            }))])
        }

        Command::DefineAttribute {
            id,
            key,
            value_type,
            unit,
            description,
        } => {
            if !designation::is_valid_name(key) {
                return Err(invalid("name", key.as_str()));
            }
            if model.attribute_def(key).is_some() {
                return Err(Error::Duplicate {
                    kind: ObjectKind::AttributeDef.key(),
                    value: key.clone(),
                });
            }
            Ok(vec![Edit::Put(Object::AttributeDef(AttributeDef {
                id: *id,
                rev: 0,
                key: key.clone(),
                value_type: *value_type,
                unit: unit.clone(),
                description: description.clone(),
            }))])
        }

        Command::CreateDevice {
            id,
            tag,
            placement,
            article,
            description,
        } => {
            require_code("tag", tag)?;
            designation::ensure_unique(model, &designation::product(model, placement, tag), None)?;
            let pin_names = match article {
                Some(a) => model
                    .articles
                    .get(a)
                    .ok_or_else(|| not_found(ObjectKind::Article, a))?
                    .pin_names
                    .clone(),
                None => Vec::new(),
            };
            let mut edits = vec![Edit::Put(Object::Device(Device {
                id: *id,
                rev: 0,
                tag: tag.clone(),
                placement: *placement,
                article: *article,
                description: description.clone(),
                attributes: Default::default(),
            }))];
            edits.extend(pin_edits(PinOwner::Device(*id), &pin_names));
            Ok(edits)
        }

        Command::RenameDevice { device, tag } => {
            require_code("tag", tag)?;
            let mut d = model
                .devices
                .get(device)
                .ok_or_else(|| not_found(ObjectKind::Device, device))?
                .clone();
            designation::ensure_unique(
                model,
                &designation::product(model, &d.placement, tag),
                Some(ObjectRef::new(ObjectKind::Device, device.as_uuid())),
            )?;
            d.tag = tag.clone();
            Ok(vec![Edit::Put(Object::Device(d))])
        }

        Command::SetDeviceDescription {
            device,
            description,
        } => {
            let mut d = model
                .devices
                .get(device)
                .ok_or_else(|| not_found(ObjectKind::Device, device))?
                .clone();
            d.description = description.clone();
            Ok(vec![Edit::Put(Object::Device(d))])
        }

        Command::AddPin { id, device, name } => {
            if !designation::is_valid_name(name) {
                return Err(invalid("name", name.as_str()));
            }
            let owner = PinOwner::Device(*device);
            if model.pins_of(owner).any(|p| &p.name == name) {
                return Err(Error::Duplicate {
                    kind: ObjectKind::Pin.key(),
                    value: name.clone(),
                });
            }
            Ok(vec![Edit::Put(Object::Pin(Pin {
                id: *id,
                rev: 0,
                owner,
                name: name.clone(),
            }))])
        }

        Command::SetAttribute { device, key, value } => {
            let mut d = model
                .devices
                .get(device)
                .ok_or_else(|| not_found(ObjectKind::Device, device))?
                .clone();
            match value {
                Some(v) => {
                    d.attributes.insert(key.clone(), v.clone());
                }
                None => {
                    if d.attributes.remove(key).is_none() {
                        return Err(not_found(ObjectKind::AttributeDef, key));
                    }
                }
            }
            Ok(vec![Edit::Put(Object::Device(d))])
        }

        Command::CreateStrip {
            id,
            tag,
            placement,
            description,
        } => {
            require_code("tag", tag)?;
            designation::ensure_unique(model, &designation::product(model, placement, tag), None)?;
            Ok(vec![Edit::Put(Object::Strip(TerminalStrip {
                id: *id,
                rev: 0,
                tag: tag.clone(),
                placement: *placement,
                description: description.clone(),
            }))])
        }

        Command::AddTerminals { strip, count } => {
            if !model.strips.contains_key(strip) {
                return Err(not_found(ObjectKind::Strip, strip));
            }
            if *count == 0 || *count > MAX_TERMINALS_PER_COMMAND {
                return Err(invalid("count", count.to_string()));
            }
            let mut edits = Vec::new();
            for (name, position) in numbering::next_terminal_slots(model, *strip, *count) {
                let id = TerminalId::generate();
                edits.push(Edit::Put(Object::Terminal(Terminal {
                    id,
                    rev: 0,
                    strip: *strip,
                    name,
                    position,
                    bridge: None,
                })));
                edits.extend(pin_edits(PinOwner::Terminal(id), &TERMINAL_PIN_NAMES));
            }
            Ok(edits)
        }

        Command::RenumberTerminals { strip, start } => {
            if !model.strips.contains_key(strip) {
                return Err(not_found(ObjectKind::Strip, strip));
            }
            Ok(numbering::renumber_terminals(model, *strip, *start)
                .into_iter()
                .filter(|(id, name)| &model.terminals[id].name != name)
                .map(|(id, name)| {
                    let mut t = model.terminals[&id].clone();
                    t.name = name;
                    Edit::Put(Object::Terminal(t))
                })
                .collect())
        }

        Command::SetBridge { terminal, bridge } => {
            let mut t = model
                .terminals
                .get(terminal)
                .ok_or_else(|| not_found(ObjectKind::Terminal, terminal))?
                .clone();
            t.bridge = *bridge;
            Ok(vec![Edit::Put(Object::Terminal(t))])
        }

        Command::RenameTerminal { terminal, name } => {
            let mut t = model
                .terminals
                .get(terminal)
                .ok_or_else(|| not_found(ObjectKind::Terminal, terminal))?
                .clone();
            if !designation::is_valid_name(name) {
                return Err(invalid("name", name.as_str()));
            }
            if model
                .terminals_of(t.strip)
                .iter()
                .any(|o| o.id != t.id && o.name == *name)
            {
                return Err(Error::Duplicate {
                    kind: ObjectKind::Terminal.key(),
                    value: name.clone(),
                });
            }
            t.name = name.clone();
            Ok(vec![Edit::Put(Object::Terminal(t))])
        }

        Command::MoveTerminal { terminal, position } => {
            let t = model
                .terminals
                .get(terminal)
                .ok_or_else(|| not_found(ObjectKind::Terminal, terminal))?;
            let mut order: Vec<TerminalId> =
                model.terminals_of(t.strip).iter().map(|t| t.id).collect();
            if *position == 0 || *position as usize > order.len() {
                return Err(invalid("position", position.to_string()));
            }
            order.retain(|id| id != terminal);
            order.insert(*position as usize - 1, *terminal);
            Ok(order
                .into_iter()
                .zip(1u32..)
                .filter(|(id, p)| model.terminals[id].position != *p)
                .map(|(id, p)| {
                    let mut t = model.terminals[&id].clone();
                    t.position = p;
                    Edit::Put(Object::Terminal(t))
                })
                .collect())
        }

        Command::Revert { expect, edits } => {
            for e in expect {
                if model.get(e.target).map(|o| o.rev()) != e.rev {
                    return Err(Error::Stale {
                        kind: e.target.kind.key(),
                        id: designation::object(model, e.target),
                    });
                }
            }
            Ok(edits.clone())
        }

        Command::AllocateTerminals { strip, connections } => {
            if !model.strips.contains_key(strip) {
                return Err(not_found(ObjectKind::Strip, strip));
            }
            if connections.is_empty() || connections.len() > MAX_TERMINALS_PER_COMMAND as usize {
                return Err(invalid("count", connections.len().to_string()));
            }
            let free = allocation::free_terminals(model, *strip);
            let missing = connections.len().saturating_sub(free.len()) as u32;
            let mut free = free.into_iter();
            let mut slots = numbering::next_terminal_slots(model, *strip, missing).into_iter();
            let mut seen = BTreeSet::new();
            let mut edits = Vec::new();
            for id in connections {
                let c = model
                    .connections
                    .get(id)
                    .ok_or_else(|| not_found(ObjectKind::Connection, id))?;
                let label = || {
                    let pin = |p| {
                        model
                            .pins
                            .get(&p)
                            .map(|p| designation::pin(model, p))
                            .unwrap_or_default()
                    };
                    format!("{} – {}", pin(c.from), pin(c.to))
                };
                if model.wires_of(*id).next().is_some() {
                    return Err(Error::ConnectionDrawn {
                        connection: label(),
                    });
                }
                if !seen.insert(*id) || !allocation::routable(model, c) {
                    return Err(invalid("connection", label()));
                }
                let (external_pin, internal_pin) = match free.next() {
                    Some(t) => {
                        let mut pins: Vec<&Pin> = model.pins_of(PinOwner::Terminal(t)).collect();
                        pins.sort_by(|a, b| designation::natural_cmp(&a.name, &b.name));
                        match (pins.first(), pins.last()) {
                            (Some(a), Some(b)) if pins.len() >= 2 => (a.id, b.id),
                            _ => {
                                return Err(invalid(
                                    "pin",
                                    designation::terminal(model, &model.terminals[&t]),
                                ));
                            }
                        }
                    }
                    None => {
                        let Some((name, position)) = slots.next() else {
                            return Err(invalid("count", missing.to_string()));
                        };
                        let terminal = TerminalId::generate();
                        edits.push(Edit::Put(Object::Terminal(Terminal {
                            id: terminal,
                            rev: 0,
                            strip: *strip,
                            name,
                            position,
                            bridge: None,
                        })));
                        let pins: Vec<PinId> = TERMINAL_PIN_NAMES
                            .iter()
                            .map(|name| {
                                let pin = PinId::generate();
                                edits.push(Edit::Put(Object::Pin(Pin {
                                    id: pin,
                                    rev: 0,
                                    owner: PinOwner::Terminal(terminal),
                                    name: (*name).to_owned(),
                                })));
                                pin
                            })
                            .collect();
                        (pins[0], pins[1])
                    }
                };
                let (external, internal) = allocation::orient(model, *strip, c);
                let mut field = c.clone();
                field.from = external;
                field.to = external_pin;
                edits.push(Edit::Put(Object::Connection(field)));
                edits.push(Edit::Put(Object::Connection(Connection {
                    id: ConnectionId::generate(),
                    rev: 0,
                    from: internal_pin,
                    to: internal,
                    core: None,
                    cross_section_mm2: c.cross_section_mm2,
                    color: c.color.clone(),
                    potential_name: c.potential_name.clone(),
                })));
            }
            Ok(edits)
        }

        Command::UpdateCable {
            cable,
            cable_type,
            length_m,
        } => {
            let mut c = model
                .cables
                .get(cable)
                .ok_or_else(|| not_found(ObjectKind::Cable, cable))?
                .clone();
            if let Some(len) = length_m
                && (!len.is_finite() || *len < 0.0)
            {
                return Err(invalid("value", len.to_string()));
            }
            let mut edits = Vec::new();
            if c.cable_type != *cable_type {
                let core_names = match cable_type {
                    Some(t) => model
                        .cable_types
                        .get(t)
                        .ok_or_else(|| not_found(ObjectKind::CableType, t))?
                        .core_names
                        .clone(),
                    None => Vec::new(),
                };
                for core in model.cores_of(c.id) {
                    ensure_core_free(model, core.id, None)?;
                    edits.push(Edit::Delete(ObjectRef::new(
                        ObjectKind::Core,
                        core.id.as_uuid(),
                    )));
                }
                edits.extend(core_names.into_iter().map(|name| {
                    Edit::Put(Object::Core(Core {
                        id: CoreId::generate(),
                        rev: 0,
                        cable: c.id,
                        name,
                    }))
                }));
            }
            c.cable_type = *cable_type;
            c.length_m = *length_m;
            edits.insert(0, Edit::Put(Object::Cable(c)));
            Ok(edits)
        }

        Command::CreateCableType {
            id,
            name,
            cross_section_mm2,
            shielded,
            core_names,
        } => {
            require_text("name", name)?;
            if model.cable_type_by_name(name).is_some() {
                return Err(Error::Duplicate {
                    kind: ObjectKind::CableType.key(),
                    value: name.clone(),
                });
            }
            require_names(core_names)?;
            require_cross_section(*cross_section_mm2)?;
            Ok(vec![Edit::Put(Object::CableType(CableType {
                id: *id,
                rev: 0,
                name: name.clone(),
                cross_section_mm2: *cross_section_mm2,
                shielded: *shielded,
                core_names: core_names.clone(),
            }))])
        }

        Command::CreateCable {
            id,
            tag,
            placement,
            cable_type,
            length_m,
        } => {
            require_code("tag", tag)?;
            designation::ensure_unique(model, &designation::product(model, placement, tag), None)?;
            if let Some(len) = length_m
                && (!len.is_finite() || *len < 0.0)
            {
                return Err(invalid("value", len.to_string()));
            }
            let core_names = match cable_type {
                Some(t) => model
                    .cable_types
                    .get(t)
                    .ok_or_else(|| not_found(ObjectKind::CableType, t))?
                    .core_names
                    .clone(),
                None => Vec::new(),
            };
            let mut edits = vec![Edit::Put(Object::Cable(Cable {
                id: *id,
                rev: 0,
                tag: tag.clone(),
                placement: *placement,
                cable_type: *cable_type,
                length_m: *length_m,
            }))];
            edits.extend(core_names.into_iter().map(|name| {
                Edit::Put(Object::Core(Core {
                    id: CoreId::generate(),
                    rev: 0,
                    cable: *id,
                    name,
                }))
            }));
            Ok(edits)
        }

        Command::Connect {
            id,
            from,
            to,
            core,
            cross_section_mm2,
            color,
        } => {
            require_cross_section(*cross_section_mm2)?;
            if let Some(core) = core {
                ensure_core_free(model, *core, None)?;
            }
            Ok(vec![Edit::Put(Object::Connection(Connection {
                id: *id,
                rev: 0,
                from: *from,
                to: *to,
                core: *core,
                cross_section_mm2: *cross_section_mm2,
                color: color.clone(),
                potential_name: None,
            }))])
        }

        Command::AssignCore { connection, core } => {
            let mut c = model
                .connections
                .get(connection)
                .ok_or_else(|| not_found(ObjectKind::Connection, connection))?
                .clone();
            if let Some(core) = core {
                ensure_core_free(model, *core, Some(*connection))?;
            }
            c.core = *core;
            Ok(vec![Edit::Put(Object::Connection(c))])
        }

        Command::UpdateConnection {
            connection,
            cross_section_mm2,
            color,
        } => {
            let mut c = model
                .connections
                .get(connection)
                .ok_or_else(|| not_found(ObjectKind::Connection, connection))?
                .clone();
            if let Some(v) = cross_section_mm2
                && (!v.is_finite() || *v <= 0.0)
            {
                return Err(invalid("value", v.to_string()));
            }
            c.cross_section_mm2 = *cross_section_mm2;
            c.color = color
                .as_ref()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
            Ok(vec![Edit::Put(Object::Connection(c))])
        }

        Command::NamePotential { pin, name } => {
            if !model.pins.contains_key(pin) {
                return Err(not_found(ObjectKind::Pin, pin));
            }
            if let Some(n) = name {
                require_text("name", n)?;
            }
            let p = potential::of_pin(model, *pin).ok_or_else(|| Error::NotFound {
                kind: "potential",
                id: designation::pin(model, &model.pins[pin]),
            })?;
            Ok(p.connections
                .iter()
                .map(|id| &model.connections[id])
                .filter(|c| c.potential_name != *name)
                .map(|c| {
                    let mut c = c.clone();
                    c.potential_name = name.clone();
                    Edit::Put(Object::Connection(c))
                })
                .collect())
        }

        Command::Delete { target } => plan_delete(model, *target),

        Command::CreateSheet {
            id,
            number,
            title,
            function,
            width_mm,
            height_mm,
            columns,
        } => schematic::create_sheet(
            model, *id, *number, title, *function, *width_mm, *height_mm, *columns,
        ),
        Command::PlaceSymbol {
            id,
            sheet,
            device,
            symbol,
            x,
            y,
            rotation,
        } => schematic::place_symbol(model, *id, *sheet, *device, symbol, *x, *y, *rotation),
        Command::MoveSymbol { instance, x, y } => schematic::move_symbol(model, *instance, *x, *y),
        Command::RotateSymbol { instance, rotation } => {
            schematic::rotate_symbol(model, *instance, *rotation)
        }
        Command::DrawWire {
            id,
            second_id,
            connection,
            from,
            to,
        } => schematic::draw_wire(model, *id, *second_id, *connection, *from, *to),
        Command::SaveSymbol { id, symbol } => schematic::save_symbol(model, *id, symbol),
        Command::UpdateSheet {
            sheet,
            number,
            title,
            function,
        } => schematic::update_sheet(model, *sheet, *number, title, *function),
        Command::SetWireVertices { wire, vertices } => {
            schematic::set_wire_vertices(model, *wire, vertices)
        }
        Command::Batch { .. } => Err(Error::InvalidValue {
            field: "value",
            value: "nested batch".into(),
        }),
    }
}
