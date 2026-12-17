//! Turning worksheet edits into commands. A fill or replace over several
//! rows becomes one batch command, so it applies (and undoes) as a whole.

use ec_command::Command;
use ec_core::{Error, Result};
use ec_model::{
    AttrValue, CableId, ConnectionId, DeviceId, Model, ObjectKind, ObjectRef, TerminalId,
};

use crate::table::{Field, Table};

fn invalid(field: &'static str, value: &str) -> Error {
    Error::InvalidValue {
        field,
        value: value.to_owned(),
    }
}

fn not_found(target: ObjectRef) -> Error {
    Error::NotFound {
        kind: target.kind.key(),
        id: target.id.to_string(),
    }
}

/// An optional non-negative number; a comma is accepted as decimal separator.
fn optional_number(value: &str) -> Result<Option<f64>> {
    let text = value.trim().replace(',', ".");
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(Some)
        .ok_or_else(|| invalid("value", value))
}

fn optional_text(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn not_editable(value: &str) -> Error {
    invalid("value", value)
}

/// The command that sets `field` of `target` to `value`, or `None` if the
/// value is unchanged.
pub fn set(
    model: &Model,
    target: ObjectRef,
    field: &Field,
    value: &str,
) -> Result<Option<Command>> {
    match target.kind {
        ObjectKind::Device => set_device(model, DeviceId(target.id), target, field, value),
        ObjectKind::Terminal => set_terminal(model, TerminalId(target.id), target, field, value),
        ObjectKind::Cable => set_cable(model, CableId(target.id), target, field, value),
        ObjectKind::Connection => {
            set_connection(model, ConnectionId(target.id), target, field, value)
        }
        _ => Err(not_editable(value)),
    }
}

fn set_device(
    model: &Model,
    id: DeviceId,
    target: ObjectRef,
    field: &Field,
    value: &str,
) -> Result<Option<Command>> {
    let d = model.devices.get(&id).ok_or_else(|| not_found(target))?;
    Ok(match field {
        Field::Tag => {
            let tag = value.trim();
            if tag.is_empty() {
                return Err(invalid("tag", value));
            }
            (tag != d.tag).then(|| Command::RenameDevice {
                device: id,
                tag: tag.to_owned(),
            })
        }
        Field::Description => (value != d.description).then(|| Command::SetDeviceDescription {
            device: id,
            description: value.to_owned(),
        }),
        Field::Attribute(key) => {
            let def = model
                .attribute_defs
                .values()
                .find(|a| &a.key == key)
                .ok_or_else(|| Error::NotFound {
                    kind: "attribute",
                    id: key.clone(),
                })?;
            let parsed: Option<AttrValue> = if value.trim().is_empty() {
                None
            } else {
                Some(
                    def.value_type
                        .parse(value)
                        .ok_or_else(|| Error::TypeMismatch {
                            key: key.clone(),
                            expected: def.value_type.key(),
                        })?,
                )
            };
            (parsed.as_ref() != d.attributes.get(key)).then(|| Command::SetAttribute {
                device: id,
                key: key.clone(),
                value: parsed,
            })
        }
        _ => return Err(not_editable(value)),
    })
}

fn set_terminal(
    model: &Model,
    id: TerminalId,
    target: ObjectRef,
    field: &Field,
    value: &str,
) -> Result<Option<Command>> {
    let t = model.terminals.get(&id).ok_or_else(|| not_found(target))?;
    Ok(match field {
        Field::Terminal => {
            let name = value.trim();
            if name.is_empty() {
                return Err(invalid("name", value));
            }
            (name != t.name).then(|| Command::RenameTerminal {
                terminal: id,
                name: name.to_owned(),
            })
        }
        Field::Bridge => {
            let bridge = match value.trim() {
                "" => None,
                text => Some(
                    text.parse::<u32>()
                        .ok()
                        .filter(|b| *b > 0)
                        .ok_or_else(|| invalid("value", value))?,
                ),
            };
            (bridge != t.bridge).then_some(Command::SetBridge {
                terminal: id,
                bridge,
            })
        }
        _ => return Err(not_editable(value)),
    })
}

fn set_cable(
    model: &Model,
    id: CableId,
    target: ObjectRef,
    field: &Field,
    value: &str,
) -> Result<Option<Command>> {
    let c = model.cables.get(&id).ok_or_else(|| not_found(target))?;
    match field {
        Field::Length => {
            let length_m = optional_number(value)?;
            Ok((length_m != c.length_m).then_some(Command::UpdateCable {
                cable: id,
                cable_type: c.cable_type,
                length_m,
            }))
        }
        _ => Err(not_editable(value)),
    }
}

fn set_connection(
    model: &Model,
    id: ConnectionId,
    target: ObjectRef,
    field: &Field,
    value: &str,
) -> Result<Option<Command>> {
    let c = model
        .connections
        .get(&id)
        .ok_or_else(|| not_found(target))?;
    let (cross_section_mm2, color) = match field {
        Field::CrossSection => {
            let v = optional_number(value)?;
            if v == Some(0.0) {
                return Err(invalid("value", value));
            }
            (v, c.color.clone())
        }
        Field::Color => (c.cross_section_mm2, optional_text(value)),
        _ => return Err(not_editable(value)),
    };
    Ok(
        (cross_section_mm2 != c.cross_section_mm2 || color != c.color).then_some(
            Command::UpdateConnection {
                connection: id,
                cross_section_mm2,
                color,
            },
        ),
    )
}

/// One command for several changes: the command itself, or a batch.
fn combine(mut commands: Vec<Command>) -> Option<Command> {
    match commands.len() {
        0 => None,
        1 => commands.pop(),
        _ => Some(Command::Batch { commands }),
    }
}

/// Sets `field` of every target to `value`; `None` if nothing changes.
pub fn fill(
    model: &Model,
    targets: &[ObjectRef],
    field: &Field,
    value: &str,
) -> Result<Option<Command>> {
    let mut commands = Vec::new();
    for target in targets {
        commands.extend(set(model, *target, field, value)?);
    }
    Ok(combine(commands))
}

/// Replaces `find` with `with` in column `column` of the given rows.
/// Returns the command (if anything changes) and the number of replacements.
pub fn replace(
    model: &Model,
    table: &Table,
    rows: &[usize],
    column: usize,
    find: &str,
    with: &str,
    match_case: bool,
) -> Result<(Option<Command>, usize)> {
    if find.is_empty() {
        return Ok((None, 0));
    }
    let field = &table.columns[column].field;
    let mut commands = Vec::new();
    let mut count = 0;
    for &r in rows {
        let row = &table.rows[r];
        let (replaced, n) = replace_in(&row.cells[column], find, with, match_case);
        if n == 0 {
            continue;
        }
        count += n;
        commands.extend(set(model, row.target, field, &replaced)?);
    }
    Ok((combine(commands), count))
}

/// Replaces all occurrences; case-insensitive matching compares lowercase
/// characters one by one, so character positions stay aligned.
pub(crate) fn replace_in(text: &str, find: &str, with: &str, match_case: bool) -> (String, usize) {
    if match_case {
        let n = text.matches(find).count();
        return (text.replace(find, with), n);
    }
    let fold = |s: &str| -> Vec<char> {
        s.chars()
            .map(|c| c.to_lowercase().next().unwrap_or(c))
            .collect()
    };
    let (chars, needle): (Vec<char>, Vec<char>) = (text.chars().collect(), fold(find));
    let folded = fold(text);
    let mut out = String::new();
    let mut count = 0;
    let mut i = 0;
    while i < chars.len() {
        if folded[i..].starts_with(&needle) {
            out.push_str(with);
            i += needle.len();
            count += 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    (out, count)
}
