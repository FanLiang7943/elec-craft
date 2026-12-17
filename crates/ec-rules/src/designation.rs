//! Reference designations according to IEC 81346 / GB/T 5094.
//!
//! Each structure level carries its own prefix sign, e.g. `=A1=B2+L1-K1`.
//! Pins, terminals and cores are addressed by appending `:<name>` to their owner.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use ec_model::{
    Aspect, Cable, Device, Model, NodeId, ObjectKind, ObjectRef, Pin, PinOwner, Placement,
    Terminal, TerminalStrip,
};

/// Designation of a structure node including all of its ancestors, e.g. `=A1=B2`.
pub fn node(model: &Model, id: NodeId) -> String {
    let mut codes: Vec<_> = model
        .node_ancestors(id)
        .filter_map(|n| model.nodes.get(&n))
        .map(|n| format!("{}{}", n.aspect.prefix(), n.code))
        .collect();
    codes.reverse();
    codes.concat()
}

/// Structure prefix of a placement in the order function, location, product.
pub fn placement(model: &Model, placement: &Placement) -> String {
    Aspect::ALL
        .into_iter()
        .filter_map(|a| placement.get(a))
        .map(|n| node(model, n))
        .collect()
}

/// Designation of a product object from its placement and tag.
pub fn product(model: &Model, place: &Placement, tag: &str) -> String {
    format!(
        "{}{}{}",
        placement(model, place),
        Aspect::Product.prefix(),
        tag
    )
}

pub fn device(model: &Model, device: &Device) -> String {
    product(model, &device.placement, &device.tag)
}

pub fn strip(model: &Model, strip: &TerminalStrip) -> String {
    product(model, &strip.placement, &strip.tag)
}

pub fn cable(model: &Model, cable: &Cable) -> String {
    product(model, &cable.placement, &cable.tag)
}

pub fn terminal(model: &Model, terminal: &Terminal) -> String {
    let strip = model
        .strips
        .get(&terminal.strip)
        .map(|s| self::strip(model, s))
        .unwrap_or_default();
    format!("{strip}:{}", terminal.name)
}

pub fn pin(model: &Model, pin: &Pin) -> String {
    let owner = match pin.owner {
        PinOwner::Device(d) => model.devices.get(&d).map(|d| device(model, d)),
        PinOwner::Terminal(t) => model.terminals.get(&t).map(|t| terminal(model, t)),
    };
    format!("{}:{}", owner.unwrap_or_default(), pin.name)
}

pub fn core(model: &Model, core: &ec_model::Core) -> String {
    let cable = model
        .cables
        .get(&core.cable)
        .map(|c| self::cable(model, c))
        .unwrap_or_default();
    format!("{cable}:{}", core.name)
}

/// A user-facing label of any object: its designation where it has one,
/// `/n` for sheets, otherwise its ID.
pub fn object(model: &Model, r: ObjectRef) -> String {
    use ec_model::Object;
    match model.get(r) {
        Some(Object::Device(d)) => device(model, &d),
        Some(Object::Strip(s)) => strip(model, &s),
        Some(Object::Cable(c)) => cable(model, &c),
        Some(Object::Terminal(t)) => terminal(model, &t),
        Some(Object::Pin(p)) => pin(model, &p),
        Some(Object::Core(c)) => core(model, &c),
        Some(Object::Node(n)) => node(model, n.id),
        Some(Object::Sheet(s)) => format!("/{}", s.number),
        Some(Object::Article(a)) => a.part_number,
        Some(Object::CableType(t)) => t.name,
        Some(Object::SymbolDef(d)) => d.symbol.name,
        _ => r.id.to_string(),
    }
}

/// Designations of all product objects (devices, strips, cables).
pub fn products(model: &Model) -> Vec<(String, ObjectRef)> {
    let devices = model.devices.values().map(|d| {
        (
            device(model, d),
            ObjectRef::new(ObjectKind::Device, d.id.as_uuid()),
        )
    });
    let strips = model.strips.values().map(|s| {
        (
            strip(model, s),
            ObjectRef::new(ObjectKind::Strip, s.id.as_uuid()),
        )
    });
    let cables = model.cables.values().map(|c| {
        (
            cable(model, c),
            ObjectRef::new(ObjectKind::Cable, c.id.as_uuid()),
        )
    });
    devices.chain(strips).chain(cables).collect()
}

/// Ensures `candidate` is not used by any product object other than `except`.
pub fn ensure_unique(
    model: &Model,
    candidate: &str,
    except: Option<ObjectRef>,
) -> ec_core::Result<()> {
    let taken = products(model)
        .into_iter()
        .any(|(d, r)| d == candidate && Some(r) != except);
    if taken {
        Err(ec_core::Error::Duplicate {
            kind: "designation",
            value: candidate.to_owned(),
        })
    } else {
        Ok(())
    }
}

/// Product designations used more than once.
pub fn duplicates(model: &Model) -> Vec<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (d, _) in products(model) {
        *counts.entry(d).or_default() += 1;
    }
    counts
        .into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(d, _)| d)
        .collect()
}

/// Validates a user-entered code or tag: non-empty, no prefix signs, separators or spaces.
pub fn is_valid_code(code: &str) -> bool {
    !code.is_empty()
        && code
            .chars()
            .all(|c| !c.is_whitespace() && !matches!(c, '=' | '+' | '-' | ':' | '.'))
}

/// Validates a pin, terminal or core name: non-empty, no `:` separator or spaces.
pub fn is_valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| !c.is_whitespace() && c != ':')
}

/// Natural order for designations: digit runs compare numerically, so `-K2`
/// sorts before `-K10`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        match (a.chars().next(), b.chars().next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let da = a.len() - a.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                let db = b.len() - b.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                let (na, nb) = (
                    a[..da].trim_start_matches('0'),
                    b[..db].trim_start_matches('0'),
                );
                let order = na.len().cmp(&nb.len()).then_with(|| na.cmp(nb));
                if order != Ordering::Equal {
                    return order;
                }
                (a, b) = (&a[da..], &b[db..]);
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                (a, b) = (&a[x.len_utf8()..], &b[y.len_utf8()..]);
            }
        }
    }
}
