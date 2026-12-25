//! CIVVIS procedural map generation, Civilization VI shipped map-script ports,
//! True Start Earth, historical battlefield terrain plans, and the Battle of
//! Trafalgar chart.
#![allow(rustdoc::private_intra_doc_links)]

pub(crate) use civvis_foundation::{fractal, hex, name, rng, shared_sort, sphere, Pos};
pub(crate) use civvis_rules::{historical_scenarios, leader_roster, rules, setup};
pub(crate) use civvis_world::world;

/// The directory this crate was compiled in. See `civvis::engine_compiled_in`.
pub const COMPILED_IN: &str = env!("CARGO_MANIFEST_DIR");

pub mod historical_terrain;
pub mod mapgen;
pub mod trafalgar;
