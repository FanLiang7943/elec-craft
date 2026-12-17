//! Project consistency checks.

use std::collections::BTreeMap;

use ec_core::{Localizable, Message};
use ec_model::Model;

use crate::{designation, potential};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Issue {
    /// Several product objects share one reference designation.
    DuplicateDesignation { designation: String },
    /// Connections of one potential carry different potential names.
    PotentialNameConflict { names: Vec<String> },
    /// A cable core carries more than one connection.
    CoreUsedTwice { core: String, count: usize },
}

impl Localizable for Issue {
    fn message(&self) -> Message {
        match self {
            Issue::DuplicateDesignation { designation } => {
                Message::new("issue-duplicate-designation").arg("designation", designation.as_str())
            }
            Issue::PotentialNameConflict { names } => {
                Message::new("issue-potential-name-conflict").arg("names", names.join(", "))
            }
            Issue::CoreUsedTwice { core, count } => Message::new("issue-core-used-twice")
                .arg("core", core.as_str())
                .arg("count", *count),
        }
    }
}

pub fn run(model: &Model) -> Vec<Issue> {
    let mut issues: Vec<Issue> = designation::duplicates(model)
        .into_iter()
        .map(|designation| Issue::DuplicateDesignation { designation })
        .collect();

    issues.extend(
        potential::compute(model)
            .into_iter()
            .filter(potential::Potential::has_name_conflict)
            .map(|p| Issue::PotentialNameConflict {
                names: p.names.into_iter().collect(),
            }),
    );

    let mut core_use: BTreeMap<_, usize> = BTreeMap::new();
    for core in model.connections.values().filter_map(|c| c.core) {
        *core_use.entry(core).or_default() += 1;
    }
    issues.extend(
        core_use
            .into_iter()
            .filter(|(_, n)| *n > 1)
            .filter_map(|(core, count)| {
                model.cores.get(&core).map(|c| Issue::CoreUsedTwice {
                    core: designation::core(model, c),
                    count,
                })
            }),
    );
    issues
}
