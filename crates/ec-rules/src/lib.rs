//! L2 rules: reference designations, automatic numbering, potential
//! calculation and consistency checks. Pure functions over `ec_model::Model`.
#![forbid(unsafe_code)]

pub mod allocation;
pub mod check;
pub mod designation;
pub mod lookup;
pub mod numbering;
pub mod potential;

pub use check::Issue;
pub use potential::Potential;

#[cfg(test)]
mod fixture;
#[cfg(test)]
mod tests;
