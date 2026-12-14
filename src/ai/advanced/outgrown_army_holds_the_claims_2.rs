//! `outgrown-army-holds-the-claims-2`: version 2 of
//! `outgrown-army-holds-the-claims`. Everything version 1 does, plus the
//! alarm (and the deterrent it opens) also reaches a neighbour whose cities
//! we cannot see within ten tiles. A met major at peace that out-guns us
//! [`OUTGROWN_HIDDEN_RATIO`] times or more, and whose buildup latch holds,
//! counts as near when either:
//!
//! - one of its known cities stands within [`OUTGROWN_FAR_CITY_TILES`] of
//!   one of ours, or
//! - one of its land soldiers was seen within [`OUTGROWN_DOOR_TILES`] of one
//!   of our cities in the buildup latch's span (a sighting memory, so the
//!   reading survives the soldier stepping back into the fog).
//!
//! Version 1's own test (a known city within `DETERRENCE_NEAR_TILES`) still
//! counts as before at any ratio below 0.8. Under such an alarm the
//! deterrent (`near-rival-deterrence`, and its late claim) may also name
//! that neighbour, so the idle queues the claims leave go to a defender
//! against the rival that is actually coming.
//!
//! **Why (tourney, 8 of the last 40 reviewed games on 2026-12-11, mistake
//! `early-cities-lost-to-rush`).** Version 1 was on in all four 2026-12-11
//! Lv 8 games checked and read the buildup 4-20 turns before the war, yet
//! its alarm fired in only one of them, because the neighbour test needs a
//! KNOWN rival city within ten tiles:
//!
//! - civvis-t11-20261211T003041Z (Greece, Deity 6P): "Japan is outgrowing
//!   our army" at t28 (221 against 32). No Japanese city was known at any
//!   turn before the war (the state's rival city list was empty), but
//!   Japanese soldiers stood 1-4 tiles from our cities from t34. Japan
//!   declared at t39 at 4.8x; Mycenae (t41) and Pharsalos (t46) fell
//!   unwalled. The cities built Settlers, Monuments, Granaries and an
//!   Acropolis in t28-t39, "ahead of archer" twice, and no deterrent came
//!   until t49.
//! - civvis-t11-20261211T042110Z (Mali, Deity duel): Babylon read at t25
//!   (237 against 61); its nearest known city stood 12 tiles from ours
//!   until t38, its soldiers 2-4 tiles off. The first deterrent came at t38,
//!   the turn a Babylonian city came within ten tiles.
//! - civvis-t11-20261211T025803Z (Germany, Deity duel): the control. Brazil
//!   read at t30; no Brazilian city known until t33, and the alarm fired
//!   that very turn (Belém, 6 tiles).
//!
//! Off: nothing changes (with version 1 on, version 1 runs exactly). Grep
//! the journal for `outgrown-army-holds-the-claims-2:`.

use super::near_rival_deterrence::DETERRENCE_NEAR_TILES;
use super::near_rival_deterrence_holds_late_2::BUILDUP_LATCH_STANDARD;
use super::*;

/// How close to one of our cities the neighbour's soldier must have stood.
pub(crate) const OUTGROWN_DOOR_TILES: i32 = 6;

/// How far a known city of the neighbour may stand from ours.
pub(crate) const OUTGROWN_FAR_CITY_TILES: i32 = 14;

/// The least multiple of our power the hidden neighbour must field. Below
/// it only version 1's known-city test makes a neighbour, so a far, even
/// rival does not take our queues.
pub(crate) const OUTGROWN_HIDDEN_RATIO: f64 = 3.0;

/// Why version 2 made `rival` a neighbour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum HiddenNeighbour {
    /// Its nearest known city, this many tiles from ours.
    FarCity(i32),
    /// The last turn one of its soldiers stood at our door.
    Soldier(u32),
}

impl AdvancedAi {
    /// Version 1 or 2 is on: every read of version 1's flag.
    pub(super) fn outgrown_army_on(&self) -> bool {
        self.outgrown_army_holds_the_claims || self.outgrown_army_holds_the_claims_2
    }

    /// Once a turn, from the turn-start frame: the turn each met major at
    /// peace last had a land soldier in sight within [`OUTGROWN_DOOR_TILES`]
    /// of one of our cities. Exact no-op (and the memory cleared) with
    /// version 2 off.
    #[cfg(test)]
    pub(super) fn remember_outgrown_door_sightings(&mut self, g: &Game, pid: usize) {
        let mut visible = None;
        self.remember_outgrown_door_sightings_with_vision(g, pid, &mut visible);
    }

    pub(super) fn remember_outgrown_door_sightings_with_vision(
        &mut self,
        g: &Game,
        pid: usize,
        visible: &mut Option<std::sync::Arc<TileBits>>,
    ) {
        if !self.outgrown_army_holds_the_claims_2 {
            self.outgrown_door_sightings.clear();
            return;
        }
        let homes: Vec<Pos> = g
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| city.pos)
            .collect();
        if homes.is_empty() {
            return;
        }
        for unit in g.units.values() {
            if unit.owner == pid
                || !g.players.get(unit.owner).is_some_and(|other| {
                    other.alive
                        && !other.is_minor
                        && !other.is_barbarian
                        && !other.is_free_city
                        && g.has_met(pid, other.id)
                        && !g.is_at_war(pid, other.id)
                })
                || !Self::outgrown_door_soldier(g, unit)
                || !homes
                    .iter()
                    .any(|home| g.wdist(*home, unit.pos) <= OUTGROWN_DOOR_TILES)
            {
                continue;
            }
            let visible_ref = visible.get_or_insert_with(|| g.player_vision_frame(pid));
            if g.sees(visible_ref, unit.pos) && g.unit_visible_to(unit.id, pid) {
                self.outgrown_door_sightings.insert(unit.owner, g.turn);
            }
        }
    }

    /// A land combat unit that is not a scout.
    fn outgrown_door_soldier(g: &Game, unit: &crate::game::Unit) -> bool {
        g.rules.units.get(unit.kind).is_some_and(|spec| {
            spec.class == "military"
                && spec.domain.as_deref().is_none_or(|domain| domain == "land")
                && spec.promotion_class != "recon"
                && (spec.is_melee_capable() || spec.has_ranged_attack())
        })
    }

    /// Version 2's neighbour test for `rival` against our cities `homes`:
    /// why it counts as near though none of its known cities stands within
    /// `DETERRENCE_NEAR_TILES`. `None` with version 2 off, below
    /// [`OUTGROWN_HIDDEN_RATIO`] of our power, and with no such sign. Does
    /// not read the buildup latch; callers do.
    pub(super) fn outgrown_hidden_neighbour(
        &self,
        g: &Game,
        pid: usize,
        homes: &[Pos],
        rival: usize,
    ) -> Option<HiddenNeighbour> {
        if !self.outgrown_army_holds_the_claims_2 || homes.is_empty() {
            return None;
        }
        if g.military_power(rival) < OUTGROWN_HIDDEN_RATIO * g.military_power(pid).max(1.0) {
            return None;
        }
        let nearest = g
            .cities
            .values()
            .filter(|city| city.owner == rival)
            .flat_map(|city| homes.iter().map(move |home| g.wdist(*home, city.pos)))
            .min();
        if let Some(gap) = nearest {
            if gap <= DETERRENCE_NEAR_TILES {
                // Version 1's own neighbour, not this one's.
                return None;
            }
            if gap <= OUTGROWN_FAR_CITY_TILES {
                return Some(HiddenNeighbour::FarCity(gap));
            }
        }
        let span = g.standard_duration(BUILDUP_LATCH_STANDARD).max(1);
        self.outgrown_door_sightings
            .get(&rival)
            .filter(|seen| **seen <= g.turn && g.turn - **seen < span)
            .map(|seen| HiddenNeighbour::Soldier(*seen))
    }

    /// Whether version 2 makes `rival` the deterrent's neighbour this turn:
    /// its buildup latch holds and [`Self::outgrown_hidden_neighbour`] reads
    /// it near. False with version 2 off.
    pub(super) fn outgrown_hidden_deterrence_neighbour(
        &self,
        g: &Game,
        pid: usize,
        homes: &[Pos],
        rival: usize,
    ) -> bool {
        if !self.outgrown_army_holds_the_claims_2 {
            return false;
        }
        let latch = g.standard_duration(BUILDUP_LATCH_STANDARD).max(1);
        self.deterrence_buildup_latch
            .get(&rival)
            .is_some_and(|seen| *seen <= g.turn && g.turn - *seen < latch)
            && self
                .outgrown_hidden_neighbour(g, pid, homes, rival)
                .is_some()
    }

    /// The journal's reason when this version, not a known city within ten
    /// tiles, made `rival` the deterrent's neighbour. `None` otherwise and
    /// with version 2 off.
    pub(super) fn outgrown_hidden_deterrence_reason(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
    ) -> Option<String> {
        if !self.outgrown_army_holds_the_claims_2 {
            return None;
        }
        let homes: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if !self.outgrown_hidden_deterrence_neighbour(g, pid, &homes, rival) {
            return None;
        }
        self.outgrown_hidden_neighbour(g, pid, &homes, rival)
            .map(|why| Self::outgrown_hidden_reason(g, why))
    }

    /// The journal's words for a hidden neighbour.
    pub(super) fn outgrown_hidden_reason(g: &Game, why: HiddenNeighbour) -> String {
        match why {
            HiddenNeighbour::FarCity(gap) => format!(
                "its nearest known city stands {gap} tiles from ours, past the \
                 {DETERRENCE_NEAR_TILES}-tile neighbour test"
            ),
            HiddenNeighbour::Soldier(seen) => format!(
                "none of its cities is known within {DETERRENCE_NEAR_TILES} tiles, but its \
                 soldier stood within {OUTGROWN_DOOR_TILES} tiles of our cities {} turn(s) ago",
                g.turn.saturating_sub(seen)
            ),
        }
    }
}

#[cfg(test)]
mod tests;
