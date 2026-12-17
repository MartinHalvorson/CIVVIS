//! `capital-founds-before-it-flees`: a seat with no city founds its capital
//! where its Settler stands instead of retreating, detouring or walking far.
//!
//! **The finding** (hotseat check game `crash-p4-fa`, 2026-11-28, seat p1,
//! Greece, agent jack, `--genome live`). The first Settler walked two turns
//! toward a better plot (177.4 against 151.7 where it began) and stood on it
//! on turn 3 with its full movement. A barbarian Scout three tiles off put
//! the tile's risk at 38 against `SETTLER_STEP_RISK_LIMIT` (30), so the
//! formationless retreat in `advanced_settler_step_inner` stepped it off the
//! site and the threat detour set the approach aside. On turns 4 to 8 the
//! capture lessons fled that Scout, seen on turns 3 and 5 and never again,
//! whose remembered envelope grows a tile a turn (`HOSTILE_MEMORY_TURNS`):
//! each turn the Settler stepped a tile or two outside it, eight tiles from
//! where it began, and gave up its site on turn 6. On turn 9 the memory
//! lapsed and it turned back toward a site "? turn(s) away"; on turn 10 that
//! walk uncovered a barbarian camp two tiles off, the camp's Warrior took
//! the Settler on the barbarian turn, and the seat, which had never held a
//! city, was eliminated (`DEFEAT_DEFAULT`). No other major was ever in sight.
//!
//! Every rule that moved it is right for a Settler of an empire that has a
//! city. For a seat with none, a capture ends the game, while a city cannot
//! be taken by stepping onto it: yet the opening branch refuses to found on
//! a tile whose risk passes the limit, and the shelter founding
//! (`settler_founds_for_shelter`) leaves a cityless seat out.
//!
//! **The gene** (opt-in, off). For a Settler of a seat that holds no city,
//! with movement left:
//!
//! 1. *Threat.* Before any retreat, detour or walk: when a known hostile (in
//!    sight or remembered, the reach every flee reads) could take its tile
//!    next turn and nothing guards it there, or the tile's risk passes the
//!    step limit, it founds where it stands, unless the visible attackers in
//!    reach would break the new city (`raiders_spare_the_city`).
//! 2. *Deadline.* From [`CAPITAL_DEADLINE_TURNS`] turns after the seat first
//!    stepped a Settler without a city, it founds where it stands.
//! 3. *Walk.* In the opening branch, a walk longer than
//!    [`CAPITAL_WALK_TURNS`] turns (or of unknown length), a detour around a
//!    threat, or no site at all gives way to founding where it stands.
//!
//! Where the engine refuses the plot it stands on (a city-state three tiles
//! off, say), each rule takes the best neighbouring plot it can still found
//! this turn: one step with movement left and the city, the pair the agent's
//! one-step founding hand-off (`allowImmediateFoundingShelterLegs`) sends
//! together. With none, the old rules play on.
//!
//! A seat with a city, a Settler at sea and every board with the gene off
//! are untouched. A person's soldier counts as the threat it already is
//! under `person-units-threaten-civilians`: parking a Scout beside the first
//! Settler now gets the capital founded, not chased off.
use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
