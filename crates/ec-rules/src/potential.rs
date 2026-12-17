//! Potential (electrical net) calculation.
//!
//! Pins are joined by connections, by the internal link between all pins of
//! one terminal, and by bridges between terminals of the same strip that share
//! a bridge group. Every connected group that contains at least one connection
//! is a potential.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ec_model::{ConnectionId, Model, PinId, PinOwner, StripId, TerminalId};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Potential {
    /// Member pins in creation order.
    pub pins: Vec<PinId>,
    pub connections: Vec<ConnectionId>,
    /// Distinct user-assigned names found on the member connections.
    pub names: BTreeSet<String>,
}

impl Potential {
    /// The user-assigned name, if exactly one is set.
    pub fn name(&self) -> Option<&str> {
        match self.names.len() {
            1 => self.names.iter().next().map(String::as_str),
            _ => None,
        }
    }

    pub fn has_name_conflict(&self) -> bool {
        self.names.len() > 1
    }
}

struct UnionFind {
    parent: Vec<usize>,
    rank: Vec<u8>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
            rank: vec![0; n],
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra == rb {
            return;
        }
        match self.rank[ra].cmp(&self.rank[rb]) {
            std::cmp::Ordering::Less => self.parent[ra] = rb,
            std::cmp::Ordering::Greater => self.parent[rb] = ra,
            std::cmp::Ordering::Equal => {
                self.parent[rb] = ra;
                self.rank[ra] += 1;
            }
        }
    }
}

/// Computes all potentials, ordered by their first pin.
pub fn compute(model: &Model) -> Vec<Potential> {
    let pins: Vec<PinId> = model.pins.keys().copied().collect();
    let index: HashMap<PinId, usize> = pins.iter().enumerate().map(|(i, p)| (*p, i)).collect();
    let mut uf = UnionFind::new(pins.len());

    let mut first_pin_of_terminal: HashMap<TerminalId, usize> = HashMap::new();
    for (i, pin) in model.pins.values().enumerate() {
        if let PinOwner::Terminal(t) = pin.owner {
            match first_pin_of_terminal.get(&t) {
                Some(&first) => uf.union(first, i),
                None => {
                    first_pin_of_terminal.insert(t, i);
                }
            }
        }
    }

    let mut bridge_anchor: HashMap<(StripId, u32), usize> = HashMap::new();
    for terminal in model.terminals.values() {
        let (Some(group), Some(&pin)) = (terminal.bridge, first_pin_of_terminal.get(&terminal.id))
        else {
            continue;
        };
        match bridge_anchor.get(&(terminal.strip, group)) {
            Some(&anchor) => uf.union(anchor, pin),
            None => {
                bridge_anchor.insert((terminal.strip, group), pin);
            }
        }
    }

    let mut wired = Vec::new();
    for connection in model.connections.values() {
        if let (Some(&a), Some(&b)) = (index.get(&connection.from), index.get(&connection.to)) {
            uf.union(a, b);
            wired.push((a, connection));
        }
    }

    let mut groups: BTreeMap<usize, Potential> = BTreeMap::new();
    for (pin, connection) in wired {
        let root = uf.find(pin);
        let entry = groups.entry(root).or_insert_with(|| Potential {
            pins: Vec::new(),
            connections: Vec::new(),
            names: BTreeSet::new(),
        });
        entry.connections.push(connection.id);
        if let Some(name) = &connection.potential_name {
            entry.names.insert(name.clone());
        }
    }
    for (i, pin) in pins.iter().enumerate() {
        let root = uf.find(i);
        if let Some(p) = groups.get_mut(&root) {
            p.pins.push(*pin);
        }
    }

    let mut potentials: Vec<Potential> = groups.into_values().collect();
    for p in &mut potentials {
        p.connections.sort();
    }
    potentials.sort_by_key(|p| p.pins.first().copied());
    potentials
}

/// Display labels of all potentials: the user-assigned names joined by ` / `,
/// or `#n` (position in [`compute`] order) for unnamed potentials.
pub struct Labels {
    pub potentials: Vec<(String, Potential)>,
    pub by_pin: HashMap<PinId, String>,
}

impl Labels {
    pub fn of_pin(&self, pin: PinId) -> Option<&str> {
        self.by_pin.get(&pin).map(String::as_str)
    }
}

pub fn labels(model: &Model) -> Labels {
    let potentials: Vec<(String, Potential)> = compute(model)
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let label = if p.names.is_empty() {
                format!("#{}", i + 1)
            } else {
                p.names.iter().cloned().collect::<Vec<_>>().join(" / ")
            };
            (label, p)
        })
        .collect();
    let by_pin = potentials
        .iter()
        .flat_map(|(label, p)| p.pins.iter().map(move |pin| (*pin, label.clone())))
        .collect();
    Labels { potentials, by_pin }
}

/// The potential containing `pin`, if the pin is wired.
pub fn of_pin(model: &Model, pin: PinId) -> Option<Potential> {
    compute(model).into_iter().find(|p| p.pins.contains(&pin))
}
