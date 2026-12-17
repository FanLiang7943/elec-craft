use std::collections::{BTreeSet, HashMap};

use ec_model::*;
use proptest::prelude::*;

use crate::fixture::Fixture;
use crate::{Issue, allocation, check, designation, lookup, numbering, potential};

fn placement(function: Option<NodeId>, location: Option<NodeId>) -> Placement {
    Placement {
        function,
        location,
        product: None,
    }
}

#[test]
fn designations_follow_the_structure_tree() {
    let mut f = Fixture::new();
    let a1 = f.node(Aspect::Function, "A1", None);
    let b2 = f.node(Aspect::Function, "B2", Some(a1));
    let l1 = f.node(Aspect::Location, "L1", None);
    let k1 = f.device("K1", placement(Some(b2), Some(l1)), &["13"]);
    let x1 = f.strip("X1");
    let t3 = f.terminal(x1, "3", 1);

    let m = &f.model;
    assert_eq!(designation::node(m, b2), "=A1=B2");
    assert_eq!(designation::device(m, &m.devices[&k1]), "=A1=B2+L1-K1");
    assert_eq!(designation::terminal(m, &m.terminals[&t3]), "-X1:3");
    let pin = &m.pins[&f.device_pin(k1, "13")];
    assert_eq!(designation::pin(m, pin), "=A1=B2+L1-K1:13");
    assert_eq!(
        designation::pin(m, &m.pins[&f.terminal_pin(t3, "2")]),
        "-X1:3:2"
    );
}

#[test]
fn designations_sort_naturally() {
    let mut list = vec![
        "=A1-K10", "=A10-K1", "=A1-K2", "=A2-K1", "=A1-K02", "=A1:1", "=A1-K1",
    ];
    list.sort_by(|a, b| designation::natural_cmp(a, b));
    assert_eq!(
        list,
        [
            "=A1-K1", "=A1-K2", "=A1-K02", "=A1-K10", "=A1:1", "=A2-K1", "=A10-K1"
        ]
    );
}

#[test]
fn codes_reject_separator_signs() {
    assert!(designation::is_valid_code("K1"));
    for bad in ["", "K 1", "K-1", "=A", "X:1", "A.1"] {
        assert!(!designation::is_valid_code(bad), "{bad}");
    }
    assert!(designation::is_valid_name("L+"));
    assert!(!designation::is_valid_name("1:2"));
}

#[test]
fn duplicate_designations_are_detected() {
    let mut f = Fixture::new();
    f.device("K1", Placement::default(), &[]);
    f.strip("K1");
    let unique = f.device("K2", Placement::default(), &[]);
    assert_eq!(designation::duplicates(&f.model), vec!["-K1".to_owned()]);
    assert!(designation::ensure_unique(&f.model, "-K1", None).is_err());
    let own = ObjectRef::new(ObjectKind::Device, unique.as_uuid());
    assert!(designation::ensure_unique(&f.model, "-K2", Some(own)).is_ok());
    assert_eq!(
        check::run(&f.model),
        vec![Issue::DuplicateDesignation {
            designation: "-K1".into()
        }]
    );
}

#[test]
fn lookup_resolves_designations_and_checks_aspects() {
    let mut f = Fixture::new();
    let a1 = f.node(Aspect::Function, "A1", None);
    let k1 = f.device("K1", placement(Some(a1), None), &["A1"]);
    let m = &f.model;
    assert_eq!(lookup::device(m, "=A1-K1").unwrap(), k1);
    assert_eq!(lookup::pin(m, "=A1-K1:A1").unwrap(), f.device_pin(k1, "A1"));
    assert_eq!(lookup::node(m, "=A1", Some(Aspect::Function)).unwrap(), a1);
    assert!(lookup::node(m, "=A1", Some(Aspect::Location)).is_err());
    assert!(lookup::device(m, "-K1").is_err());
    assert_eq!(lookup::any(m, "=A1-K1").unwrap().kind, ObjectKind::Device);
}

#[test]
fn terminals_and_bridges_join_potentials() {
    let mut f = Fixture::new();
    let k1 = f.device("K1", Placement::default(), &["13"]);
    let k2 = f.device("K2", Placement::default(), &["13"]);
    let x1 = f.strip("X1");
    let t1 = f.terminal(x1, "1", 1);
    let t2 = f.terminal(x1, "2", 2);
    let t3 = f.terminal(x1, "3", 3);
    let c1 = f.connect(f.device_pin(k1, "13"), f.terminal_pin(t1, "1"));
    let c2 = f.connect(f.device_pin(k2, "13"), f.terminal_pin(t2, "2"));

    let potentials = potential::compute(&f.model);
    assert_eq!(potentials.len(), 2, "unbridged terminals are separate");
    assert!(potentials.iter().all(|p| p.pins.len() == 3));

    for t in [t1, t2] {
        let mut terminal = f.model.terminals[&t].clone();
        terminal.bridge = Some(7);
        f.model.put(Object::Terminal(terminal));
    }
    let potentials = potential::compute(&f.model);
    assert_eq!(potentials.len(), 1);
    assert_eq!(potentials[0].connections, vec![c1, c2]);
    assert_eq!(potentials[0].pins.len(), 6);
    assert!(
        potential::of_pin(&f.model, f.terminal_pin(t3, "1")).is_none(),
        "a terminal without wires has no potential"
    );
}

#[test]
fn conflicting_potential_names_are_reported() {
    let mut f = Fixture::new();
    let k1 = f.device("K1", Placement::default(), &["1", "2", "3"]);
    let (p1, p2, p3) = (
        f.device_pin(k1, "1"),
        f.device_pin(k1, "2"),
        f.device_pin(k1, "3"),
    );
    for (id, name) in [(f.connect(p1, p2), "L+"), (f.connect(p2, p3), "24V")] {
        let mut c = f.model.connections[&id].clone();
        c.potential_name = Some(name.into());
        f.model.put(Object::Connection(c));
    }
    let p = potential::of_pin(&f.model, p1).unwrap();
    assert!(p.has_name_conflict());
    assert_eq!(p.name(), None);
    assert_eq!(
        check::run(&f.model),
        vec![Issue::PotentialNameConflict {
            names: vec!["24V".into(), "L+".into()]
        }]
    );
}

#[test]
fn next_device_tag_skips_used_numbers() {
    let mut f = Fixture::new();
    let a1 = f.node(Aspect::Function, "A1", None);
    f.device("K1", placement(Some(a1), None), &[]);
    f.device("K2", placement(Some(a1), None), &[]);
    assert_eq!(
        numbering::next_device_tag(&f.model, &placement(Some(a1), None), "K"),
        "K3"
    );
    assert_eq!(
        numbering::next_device_tag(&f.model, &Placement::default(), "K"),
        "K1"
    );
}

#[test]
fn terminal_numbering_continues_after_the_highest_number() {
    let mut f = Fixture::new();
    let x1 = f.strip("X1");
    f.terminal(x1, "PE", 1);
    f.terminal(x1, "7", 2);
    assert_eq!(
        numbering::next_terminal_slots(&f.model, x1, 2),
        vec![("8".to_owned(), 3), ("9".to_owned(), 4)]
    );
}

/// Reference implementation: breadth-first search over an explicit adjacency list.
fn reference_potentials(model: &Model) -> BTreeSet<BTreeSet<PinId>> {
    let mut adjacent: HashMap<PinId, Vec<PinId>> = HashMap::new();
    let mut link = |a: PinId, b: PinId| {
        adjacent.entry(a).or_default().push(b);
        adjacent.entry(b).or_default().push(a);
    };
    for c in model.connections.values() {
        link(c.from, c.to);
    }
    for t in model.terminals.values() {
        let pins: Vec<_> = model
            .pins_of(PinOwner::Terminal(t.id))
            .map(|p| p.id)
            .collect();
        for w in pins.windows(2) {
            link(w[0], w[1]);
        }
        for other in model.terminals.values() {
            if t.strip == other.strip && t.bridge.is_some() && t.bridge == other.bridge {
                let a = model.pins_of(PinOwner::Terminal(t.id)).next().unwrap().id;
                let b = model
                    .pins_of(PinOwner::Terminal(other.id))
                    .next()
                    .unwrap()
                    .id;
                link(a, b);
            }
        }
    }
    let wired: BTreeSet<PinId> = model
        .connections
        .values()
        .flat_map(|c| [c.from, c.to])
        .collect();
    let mut seen = BTreeSet::new();
    let mut groups = BTreeSet::new();
    for start in wired {
        if seen.contains(&start) {
            continue;
        }
        let mut group = BTreeSet::new();
        let mut stack = vec![start];
        while let Some(p) = stack.pop() {
            if group.insert(p) {
                stack.extend(adjacent.get(&p).into_iter().flatten().copied());
            }
        }
        seen.extend(group.iter().copied());
        groups.insert(group);
    }
    groups
}

proptest! {
    #[test]
    fn potentials_match_reference(
        device_pins in 1usize..12,
        terminals in proptest::collection::vec(proptest::option::of(0u32..3), 0..8),
        wires in proptest::collection::vec((0usize..64, 0usize..64), 0..20),
    ) {
        let mut f = Fixture::new();
        let names: Vec<String> = (0..device_pins).map(|i| i.to_string()).collect();
        let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
        f.device("K1", Placement::default(), &name_refs);
        let x1 = f.strip("X1");
        for (i, bridge) in terminals.iter().enumerate() {
            let t = f.terminal(x1, &(i + 1).to_string(), i as u32 + 1);
            let mut terminal = f.model.terminals[&t].clone();
            terminal.bridge = *bridge;
            f.model.put(Object::Terminal(terminal));
        }
        let pins: Vec<PinId> = f.model.pins.keys().copied().collect();
        for (a, b) in wires {
            let (a, b) = (pins[a % pins.len()], pins[b % pins.len()]);
            if a != b {
                f.connect(a, b);
            }
        }

        let computed: BTreeSet<BTreeSet<PinId>> = potential::compute(&f.model)
            .into_iter()
            .map(|p| p.pins.into_iter().collect())
            .collect();
        prop_assert_eq!(computed, reference_potentials(&f.model));
    }

    #[test]
    fn renumbering_is_sequential_in_position_order(
        positions in proptest::collection::btree_set(0u32..1000, 0..30),
        start in 0u32..100,
    ) {
        let mut f = Fixture::new();
        let x1 = f.strip("X1");
        for (i, position) in positions.iter().rev().enumerate() {
            f.terminal(x1, &format!("old{i}"), *position);
        }
        let renumbered = numbering::renumber_terminals(&f.model, x1, start);
        let in_order: Vec<TerminalId> = f.model.terminals_of(x1).iter().map(|t| t.id).collect();
        prop_assert_eq!(renumbered.iter().map(|(id, _)| *id).collect::<Vec<_>>(), in_order);
        for (i, (_, name)) in renumbered.iter().enumerate() {
            prop_assert_eq!(name.clone(), (start + i as u32).to_string());
        }
    }
}

#[test]
fn allocation_picks_connections_leaving_the_strip_location() {
    let mut f = Fixture::new();
    let cabinet = f.node(Aspect::Location, "L1", None);
    let field = f.node(Aspect::Location, "L2", None);
    let k1 = f.device("K1", placement(None, Some(cabinet)), &["1", "2", "3"]);
    let m1 = f.device("M1", placement(None, Some(field)), &["U", "V"]);
    let strip = f.strip("X1");
    if let Some(Object::Strip(mut s)) = f
        .model
        .get(ObjectRef::new(ObjectKind::Strip, strip.as_uuid()))
    {
        s.placement.location = Some(cabinet);
        f.model.put(Object::Strip(s));
    }
    let t1 = f.terminal(strip, "1", 1);
    let t2 = f.terminal(strip, "2", 2);

    let leaving = f.connect(f.device_pin(k1, "1"), f.device_pin(m1, "U"));
    f.connect(f.device_pin(k1, "2"), f.device_pin(k1, "3"));
    f.connect(f.device_pin(m1, "V"), f.terminal_pin(t1, "1"));

    assert_eq!(allocation::candidates(&f.model, strip), [leaving]);
    let c = &f.model.connections[&leaving];
    assert_eq!(
        allocation::orient(&f.model, strip, c),
        (f.device_pin(m1, "U"), f.device_pin(k1, "1"))
    );
    assert_eq!(allocation::free_terminals(&f.model, strip), [t2]);
}
