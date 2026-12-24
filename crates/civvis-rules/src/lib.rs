//! CIVVIS ruleset catalog, game setup options, mod overlays, data validation,
//! Civilopedia entries, city-state/leader rosters, Civilization VI reference
//! tables, and historical scenario definitions.
#![allow(rustdoc::private_intra_doc_links)]

pub(crate) use civvis_foundation::{effect_map, name, rng, shared_sort, specmap, sphere};

pub mod city_states;
pub mod civ6;
pub mod historical_scenarios;
pub mod leader_roster;
pub mod mods;
pub mod pedia;
pub mod rules;
pub mod setup;
pub mod validate;
