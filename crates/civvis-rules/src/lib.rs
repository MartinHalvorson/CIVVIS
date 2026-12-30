//! CIVVIS ruleset catalog, game setup options, mod overlays, data validation,
//! Civilopedia entries, city-state/leader rosters, Civilization VI reference
//! tables, and historical scenario definitions.
#![allow(rustdoc::private_intra_doc_links)]

pub(crate) use civvis_foundation::{effect_map, name, name_set, rng, shared_sort, specmap, sphere};

/// The directory this crate was compiled in. See `civvis::engine_compiled_in`.
pub const COMPILED_IN: &str = env!("CARGO_MANIFEST_DIR");

pub mod city_states;
pub mod civ6;
pub mod great_person_words;
pub mod historical_scenarios;
pub mod leader_roster;
pub mod leaders;
pub mod mods;
pub mod pedia;
pub mod per_rules;
pub mod premier;
pub mod rules;
pub mod setup;
pub mod shown_names;
pub mod validate;
