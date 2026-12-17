//! Texts shown on a sheet: designations, pin names and cross-references.
//! Texts are derived from the model and never stored.

use std::collections::HashMap;

use ec_model::{DeviceId, Model, SheetId, SymbolInstance, SymbolInstanceId, SymbolRole, WireEnd};
use ec_rules::designation;
use ec_symbol::Point;

use crate::frame::frame;
use crate::geometry::{end_point, instance_bounds, pin_point};
use crate::xref::{contact_images_among, location, off_sheet_target};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anchor {
    LeftCenter,
    Center,
    RightCenter,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextRole {
    Frame,
    Designation,
    PinName,
    CrossReference,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Text {
    pub position: Point,
    /// Character height in millimetres.
    pub height: f32,
    pub text: String,
    pub anchor: Anchor,
    pub role: TextRole,
    /// The symbol the text belongs to and moves with.
    pub owner: Option<SymbolInstanceId>,
}

const DESIGNATION_HEIGHT: f32 = 2.5;
const PIN_NAME_HEIGHT: f32 = 1.8;
const XREF_HEIGHT: f32 = 2.0;

pub fn sheet_texts(model: &Model, sheet_id: SheetId) -> Vec<Text> {
    let Some(sheet) = model.sheets.get(&sheet_id) else {
        return Vec::new();
    };
    let mut texts = frame(model, sheet).texts;
    let mut by_device: HashMap<DeviceId, Vec<&SymbolInstance>> = HashMap::new();
    for i in model.symbol_instances.values() {
        by_device.entry(i.device).or_default().push(i);
    }
    for instance in model.instances_on(sheet_id) {
        let siblings = by_device
            .get(&instance.device)
            .map_or(&[][..], Vec::as_slice);
        let Some(device) = model.devices.get(&instance.device) else {
            continue;
        };
        let bounds = instance_bounds(model, instance);
        let x = bounds.max.x + 1.5;
        let mut y = bounds.center().y;
        texts.push(Text {
            position: Point::new(x, y),
            height: DESIGNATION_HEIGHT,
            text: designation::device(model, device),
            anchor: Anchor::LeftCenter,
            role: TextRole::Designation,
            owner: Some(instance.id),
        });
        let references: Vec<String> = match instance.role {
            SymbolRole::Main => contact_images_among(model, siblings)
                .into_iter()
                .map(|c| format!("{} {}", c.pins, c.location))
                .collect(),
            SymbolRole::Auxiliary => siblings
                .iter()
                .find(|i| i.role == SymbolRole::Main)
                .and_then(|main| location(model, main))
                .map(|l| l.to_string())
                .into_iter()
                .collect(),
        };
        for reference in references {
            y += XREF_HEIGHT * 1.4;
            texts.push(Text {
                position: Point::new(x, y),
                height: XREF_HEIGHT,
                text: reference,
                anchor: Anchor::LeftCenter,
                role: TextRole::CrossReference,
                owner: Some(instance.id),
            });
        }
        for (index, pin) in instance.pins.iter().enumerate() {
            let (Some(pin), Some((at, dir))) = (pin, pin_point(model, instance, index as u32))
            else {
                continue;
            };
            let Some(pin) = model.pins.get(pin) else {
                continue;
            };
            let inward = dir.vector();
            texts.push(Text {
                position: Point::new(at.x - 0.8 - inward.x * 2.0, at.y - inward.y * 2.0),
                height: PIN_NAME_HEIGHT,
                text: pin.name.clone(),
                anchor: Anchor::RightCenter,
                role: TextRole::PinName,
                owner: Some(instance.id),
            });
        }
    }
    for wire in model.wires_on(sheet_id) {
        let Some(target) = off_sheet_target(model, wire) else {
            continue;
        };
        for end in wire.ends() {
            if let WireEnd::OffSheet { .. } = end
                && let Some((p, _)) = end_point(model, &end)
            {
                texts.push(Text {
                    position: Point::new(p.x + 1.5, p.y + 2.5),
                    height: XREF_HEIGHT,
                    text: target.to_string(),
                    anchor: Anchor::LeftCenter,
                    role: TextRole::CrossReference,
                    owner: None,
                });
            }
        }
    }
    texts
}
