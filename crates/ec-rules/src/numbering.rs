//! Automatic numbering of device tags and terminals.

use ec_model::{Model, Placement, StripId, TerminalId};

use crate::designation;

/// The first tag `<letters><n>` (n ≥ 1) whose designation is still free.
pub fn next_device_tag(model: &Model, placement: &Placement, letters: &str) -> String {
    let taken: std::collections::HashSet<String> = designation::products(model)
        .into_iter()
        .map(|(d, _)| d)
        .collect();
    (1u32..)
        .map(|n| format!("{letters}{n}"))
        .find(|tag| !taken.contains(&designation::product(model, placement, tag)))
        .unwrap_or_else(|| letters.to_owned())
}

/// Names and positions for `count` new terminals appended to a strip.
///
/// Numbering continues after the highest numeric terminal name.
pub fn next_terminal_slots(model: &Model, strip: StripId, count: u32) -> Vec<(String, u32)> {
    let terminals = model.terminals_of(strip);
    let last_number = terminals
        .iter()
        .filter_map(|t| t.name.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    let last_position = terminals.iter().map(|t| t.position).max().unwrap_or(0);
    (1..=count)
        .map(|i| ((last_number + i).to_string(), last_position + i))
        .collect()
}

/// New names for all terminals of a strip: `start`, `start + 1`, … in position order.
pub fn renumber_terminals(model: &Model, strip: StripId, start: u32) -> Vec<(TerminalId, String)> {
    model
        .terminals_of(strip)
        .into_iter()
        .zip(start..)
        .map(|(t, n)| (t.id, n.to_string()))
        .collect()
}
