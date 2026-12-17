//! Column mapping of model objects. Column names are identical in all dialects.

use ec_core::Uuid;
use ec_model::{
    Article, ArticleId, Aspect, AttrType, AttributeDef, AttributeDefId, Cable, CableId, CableType,
    CableTypeId, Connection, ConnectionId, Core, CoreId, Device, DeviceId, NodeId, Object,
    ObjectKind, Pin, PinId, PinOwner, Placement, Sheet, SheetId, StripId, StructureNode, SymbolDef,
    SymbolDefId, SymbolInstance, SymbolInstanceId, SymbolRole, Terminal, TerminalId, TerminalStrip,
    Wire, WireId,
};
use ec_store::Result;

use crate::{Value, corrupt};

/// A table holding one object kind; every table also has a `project_id` column.
#[derive(Debug)]
pub struct TableDef {
    pub name: &'static str,
    /// Columns in the order produced by [`encode`] and expected by [`decode`].
    pub columns: &'static [&'static str],
}

pub fn table(kind: ObjectKind) -> &'static TableDef {
    match kind {
        ObjectKind::Node => &TableDef {
            name: "structure_nodes",
            columns: &["id", "rev", "aspect", "code", "description", "parent_id"],
        },
        ObjectKind::Article => &TableDef {
            name: "articles",
            columns: &[
                "id",
                "rev",
                "part_number",
                "manufacturer",
                "description",
                "pin_names",
            ],
        },
        ObjectKind::AttributeDef => &TableDef {
            name: "attribute_defs",
            columns: &["id", "rev", "attr_key", "value_type", "unit", "description"],
        },
        ObjectKind::Device => &TableDef {
            name: "devices",
            columns: &[
                "id",
                "rev",
                "tag",
                "function_id",
                "location_id",
                "product_id",
                "article_id",
                "description",
                "attributes",
            ],
        },
        ObjectKind::Pin => &TableDef {
            name: "pins",
            columns: &["id", "rev", "device_id", "terminal_id", "name"],
        },
        ObjectKind::Strip => &TableDef {
            name: "terminal_strips",
            columns: &[
                "id",
                "rev",
                "tag",
                "function_id",
                "location_id",
                "product_id",
                "description",
            ],
        },
        ObjectKind::Terminal => &TableDef {
            name: "terminals",
            columns: &[
                "id",
                "rev",
                "strip_id",
                "name",
                "sort_position",
                "bridge_group",
            ],
        },
        ObjectKind::CableType => &TableDef {
            name: "cable_types",
            columns: &[
                "id",
                "rev",
                "name",
                "cross_section_mm2",
                "shielded",
                "core_names",
            ],
        },
        ObjectKind::Cable => &TableDef {
            name: "cables",
            columns: &[
                "id",
                "rev",
                "tag",
                "function_id",
                "location_id",
                "product_id",
                "cable_type_id",
                "length_m",
            ],
        },
        ObjectKind::Core => &TableDef {
            name: "cores",
            columns: &["id", "rev", "cable_id", "name"],
        },
        ObjectKind::Connection => &TableDef {
            name: "connections",
            columns: &[
                "id",
                "rev",
                "from_pin_id",
                "to_pin_id",
                "core_id",
                "cross_section_mm2",
                "color",
                "potential_name",
            ],
        },
        ObjectKind::Sheet => &TableDef {
            name: "sheets",
            columns: &[
                "id",
                "rev",
                "number",
                "title",
                "function_id",
                "width_mm",
                "height_mm",
                "column_count",
            ],
        },
        ObjectKind::SymbolInstance => &TableDef {
            name: "symbol_instances",
            columns: &[
                "id",
                "rev",
                "sheet_id",
                "device_id",
                "symbol",
                "x",
                "y",
                "rotation",
                "role",
                "pin_map",
            ],
        },
        ObjectKind::SymbolDef => &TableDef {
            name: "symbol_defs",
            columns: &["id", "rev", "name", "definition"],
        },
        ObjectKind::Wire => &TableDef {
            name: "wires",
            columns: &[
                "id",
                "rev",
                "sheet_id",
                "connection_id",
                "from_end",
                "to_end",
                "vertices",
            ],
        },
    }
}

fn uuid(id: Uuid) -> Value {
    Value::Bytes(id.as_bytes().to_vec())
}

fn opt_uuid(id: Option<Uuid>) -> Value {
    id.map_or(Value::Null, uuid)
}

fn text(s: &str) -> Value {
    Value::Text(s.to_owned())
}

fn opt_text(s: &Option<String>) -> Value {
    s.as_deref().map_or(Value::Null, text)
}

fn opt_real(v: Option<f64>) -> Value {
    v.map_or(Value::Null, Value::Real)
}

fn json<T: serde::Serialize>(value: &T) -> Result<Value> {
    serde_json::to_string(value)
        .map(Value::Text)
        .map_err(corrupt)
}

fn placement(p: &Placement) -> [Value; 3] {
    [
        opt_uuid(p.function.map(|n| n.as_uuid())),
        opt_uuid(p.location.map(|n| n.as_uuid())),
        opt_uuid(p.product.map(|n| n.as_uuid())),
    ]
}

/// Column values of an object, without `project_id`.
pub fn encode(object: &Object) -> Result<Vec<Value>> {
    let mut v = vec![
        uuid(object.id()),
        Value::Int(i64::try_from(object.rev()).map_err(corrupt)?),
    ];
    match object {
        Object::Node(n) => v.extend([
            text(n.aspect.key()),
            text(&n.code),
            text(&n.description),
            opt_uuid(n.parent.map(|p| p.as_uuid())),
        ]),
        Object::Article(a) => v.extend([
            text(&a.part_number),
            text(&a.manufacturer),
            text(&a.description),
            json(&a.pin_names)?,
        ]),
        Object::AttributeDef(d) => v.extend([
            text(&d.key),
            text(d.value_type.key()),
            opt_text(&d.unit),
            text(&d.description),
        ]),
        Object::Device(d) => {
            v.push(text(&d.tag));
            v.extend(placement(&d.placement));
            v.extend([
                opt_uuid(d.article.map(|a| a.as_uuid())),
                text(&d.description),
                json(&d.attributes)?,
            ]);
        }
        Object::Pin(p) => {
            let (device, terminal) = match p.owner {
                PinOwner::Device(d) => (uuid(d.as_uuid()), Value::Null),
                PinOwner::Terminal(t) => (Value::Null, uuid(t.as_uuid())),
            };
            v.extend([device, terminal, text(&p.name)]);
        }
        Object::Strip(s) => {
            v.push(text(&s.tag));
            v.extend(placement(&s.placement));
            v.push(text(&s.description));
        }
        Object::Terminal(t) => v.extend([
            uuid(t.strip.as_uuid()),
            text(&t.name),
            Value::Int(i64::from(t.position)),
            t.bridge.map_or(Value::Null, |b| Value::Int(i64::from(b))),
        ]),
        Object::CableType(t) => v.extend([
            text(&t.name),
            opt_real(t.cross_section_mm2),
            Value::Int(i64::from(t.shielded)),
            json(&t.core_names)?,
        ]),
        Object::Cable(c) => {
            v.push(text(&c.tag));
            v.extend(placement(&c.placement));
            v.extend([
                opt_uuid(c.cable_type.map(|t| t.as_uuid())),
                opt_real(c.length_m),
            ]);
        }
        Object::Core(c) => v.extend([uuid(c.cable.as_uuid()), text(&c.name)]),
        Object::Connection(c) => v.extend([
            uuid(c.from.as_uuid()),
            uuid(c.to.as_uuid()),
            opt_uuid(c.core.map(|k| k.as_uuid())),
            opt_real(c.cross_section_mm2),
            opt_text(&c.color),
            opt_text(&c.potential_name),
        ]),
        Object::Sheet(s) => v.extend([
            Value::Int(i64::from(s.number)),
            text(&s.title),
            opt_uuid(s.function.map(|f| f.as_uuid())),
            Value::Real(f64::from(s.width_mm)),
            Value::Real(f64::from(s.height_mm)),
            Value::Int(i64::from(s.columns)),
        ]),
        Object::SymbolInstance(i) => v.extend([
            uuid(i.sheet.as_uuid()),
            uuid(i.device.as_uuid()),
            text(&i.symbol),
            Value::Real(f64::from(i.x)),
            Value::Real(f64::from(i.y)),
            Value::Int(i64::from(i.rotation)),
            text(i.role.key()),
            json(&i.pins)?,
        ]),
        Object::SymbolDef(d) => v.extend([text(&d.symbol.name), json(&d.symbol)?]),
        Object::Wire(w) => v.extend([
            uuid(w.sheet.as_uuid()),
            uuid(w.connection.as_uuid()),
            json(&w.from)?,
            json(&w.to)?,
            json(&w.vertices)?,
        ]),
    }
    Ok(v)
}

/// Sequential reader over the values of one result row.
pub(crate) struct Row(std::vec::IntoIter<Value>);

impl Row {
    pub fn new(values: Vec<Value>) -> Self {
        Self(values.into_iter())
    }

    fn next(&mut self) -> Result<Value> {
        self.0.next().ok_or_else(|| corrupt("missing column"))
    }

    pub fn opt_uuid(&mut self) -> Result<Option<Uuid>> {
        match self.next()? {
            Value::Null => Ok(None),
            Value::Bytes(b) => Uuid::from_slice(&b).map(Some).map_err(corrupt),
            other => Err(corrupt(format!("expected UUID, found {other:?}"))),
        }
    }

    pub fn uuid(&mut self) -> Result<Uuid> {
        self.opt_uuid()?.ok_or_else(|| corrupt("unexpected NULL"))
    }

    pub fn opt_text(&mut self) -> Result<Option<String>> {
        match self.next()? {
            Value::Null => Ok(None),
            Value::Text(t) => Ok(Some(t)),
            Value::Bytes(b) => String::from_utf8(b).map(Some).map_err(corrupt),
            other => Err(corrupt(format!("expected text, found {other:?}"))),
        }
    }

    pub fn text(&mut self) -> Result<String> {
        self.opt_text()?.ok_or_else(|| corrupt("unexpected NULL"))
    }

    pub fn opt_int(&mut self) -> Result<Option<i64>> {
        crate::int(&self.next()?)
    }

    pub fn int(&mut self) -> Result<i64> {
        self.opt_int()?.ok_or_else(|| corrupt("unexpected NULL"))
    }

    pub fn rev(&mut self) -> Result<u64> {
        u64::try_from(self.int()?).map_err(corrupt)
    }

    pub fn u32(&mut self) -> Result<u32> {
        u32::try_from(self.int()?).map_err(corrupt)
    }

    pub fn opt_real(&mut self) -> Result<Option<f64>> {
        match self.next()? {
            Value::Null => Ok(None),
            Value::Real(r) => Ok(Some(r)),
            Value::Int(i) => Ok(Some(i as f64)),
            Value::Text(t) => t.parse().map(Some).map_err(corrupt),
            Value::Bytes(b) => std::str::from_utf8(&b)
                .map_err(corrupt)?
                .parse()
                .map(Some)
                .map_err(corrupt),
        }
    }

    pub fn f32(&mut self) -> Result<f32> {
        self.opt_real()?
            .map(|v| v as f32)
            .ok_or_else(|| corrupt("unexpected NULL"))
    }

    pub fn json<T: serde::de::DeserializeOwned>(&mut self) -> Result<T> {
        serde_json::from_str(&self.text()?).map_err(corrupt)
    }

    fn placement(&mut self) -> Result<Placement> {
        Ok(Placement {
            function: self.opt_uuid()?.map(NodeId),
            location: self.opt_uuid()?.map(NodeId),
            product: self.opt_uuid()?.map(NodeId),
        })
    }
}

/// Reconstructs an object from the columns listed in [`table`].
pub fn decode(kind: ObjectKind, values: Vec<Value>) -> Result<Object> {
    let mut r = Row::new(values);
    let id = r.uuid()?;
    let rev = r.rev()?;
    Ok(match kind {
        ObjectKind::Node => Object::Node(StructureNode {
            id: NodeId(id),
            rev,
            aspect: Aspect::from_key(&r.text()?).ok_or_else(|| corrupt("aspect"))?,
            code: r.text()?,
            description: r.text()?,
            parent: r.opt_uuid()?.map(NodeId),
        }),
        ObjectKind::Article => Object::Article(Article {
            id: ArticleId(id),
            rev,
            part_number: r.text()?,
            manufacturer: r.text()?,
            description: r.text()?,
            pin_names: r.json()?,
        }),
        ObjectKind::AttributeDef => Object::AttributeDef(AttributeDef {
            id: AttributeDefId(id),
            rev,
            key: r.text()?,
            value_type: AttrType::from_key(&r.text()?).ok_or_else(|| corrupt("value type"))?,
            unit: r.opt_text()?,
            description: r.text()?,
        }),
        ObjectKind::Device => Object::Device(Device {
            id: DeviceId(id),
            rev,
            tag: r.text()?,
            placement: r.placement()?,
            article: r.opt_uuid()?.map(ArticleId),
            description: r.text()?,
            attributes: r.json()?,
        }),
        ObjectKind::Pin => {
            let owner = match (r.opt_uuid()?, r.opt_uuid()?) {
                (Some(d), None) => PinOwner::Device(DeviceId(d)),
                (None, Some(t)) => PinOwner::Terminal(TerminalId(t)),
                _ => return Err(corrupt("pin must have exactly one owner")),
            };
            Object::Pin(Pin {
                id: PinId(id),
                rev,
                owner,
                name: r.text()?,
            })
        }
        ObjectKind::Strip => Object::Strip(TerminalStrip {
            id: StripId(id),
            rev,
            tag: r.text()?,
            placement: r.placement()?,
            description: r.text()?,
        }),
        ObjectKind::Terminal => Object::Terminal(Terminal {
            id: TerminalId(id),
            rev,
            strip: StripId(r.uuid()?),
            name: r.text()?,
            position: r.u32()?,
            bridge: r
                .opt_int()?
                .map(|b| u32::try_from(b).map_err(corrupt))
                .transpose()?,
        }),
        ObjectKind::CableType => Object::CableType(CableType {
            id: CableTypeId(id),
            rev,
            name: r.text()?,
            cross_section_mm2: r.opt_real()?,
            shielded: r.int()? != 0,
            core_names: r.json()?,
        }),
        ObjectKind::Cable => Object::Cable(Cable {
            id: CableId(id),
            rev,
            tag: r.text()?,
            placement: r.placement()?,
            cable_type: r.opt_uuid()?.map(CableTypeId),
            length_m: r.opt_real()?,
        }),
        ObjectKind::Core => Object::Core(Core {
            id: CoreId(id),
            rev,
            cable: CableId(r.uuid()?),
            name: r.text()?,
        }),
        ObjectKind::Connection => Object::Connection(Connection {
            id: ConnectionId(id),
            rev,
            from: PinId(r.uuid()?),
            to: PinId(r.uuid()?),
            core: r.opt_uuid()?.map(CoreId),
            cross_section_mm2: r.opt_real()?,
            color: r.opt_text()?,
            potential_name: r.opt_text()?,
        }),
        ObjectKind::Sheet => Object::Sheet(Sheet {
            id: SheetId(id),
            rev,
            number: r.u32()?,
            title: r.text()?,
            function: r.opt_uuid()?.map(NodeId),
            width_mm: r.f32()?,
            height_mm: r.f32()?,
            columns: r.u32()?,
        }),
        ObjectKind::SymbolInstance => Object::SymbolInstance(SymbolInstance {
            id: SymbolInstanceId(id),
            rev,
            sheet: SheetId(r.uuid()?),
            device: DeviceId(r.uuid()?),
            symbol: r.text()?,
            x: r.f32()?,
            y: r.f32()?,
            rotation: u16::try_from(r.int()?).map_err(corrupt)?,
            role: SymbolRole::from_key(&r.text()?).ok_or_else(|| corrupt("symbol role"))?,
            pins: r.json()?,
        }),
        ObjectKind::SymbolDef => {
            let _name = r.text()?;
            Object::SymbolDef(SymbolDef {
                id: SymbolDefId(id),
                rev,
                symbol: r.json()?,
            })
        }
        ObjectKind::Wire => Object::Wire(Wire {
            id: WireId(id),
            rev,
            sheet: SheetId(r.uuid()?),
            connection: ConnectionId(r.uuid()?),
            from: r.json()?,
            to: r.json()?,
            vertices: r.json()?,
        }),
    })
}
