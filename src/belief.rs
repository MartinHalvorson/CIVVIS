//! Belief state: what a fog-honest agent remembers about what it can no
//! longer see.
//!
//! `obs_tensor` shows only what is visible *right now*, so an enemy army
//! that steps behind the fog vanishes from the observation entirely. Human
//! players do not forget it — they track its last known position and reason
//! about how stale that information is. `BeliefState` is that memory:
//! updated only from tiles the player can actually see, so it never invents
//! knowledge the fog should be hiding.
//!
//! This is the first rung of AI_GAPS item 5. It supplies the memory; using
//! it to value scouting as information gain is the next step.
use std::cell::RefCell;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::world::TileBits;
use crate::Pos;

thread_local! {
    static SEEN_NOW_SCRATCH: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sighting {
    pub pos: Pos,
    pub turn: u32,
    pub owner: usize,
    pub kind: String,
    /// Strength when last seen, not current strength: the memory ages.
    pub strength: f64,
}

/// Last combat-relevant state confirmed at a foreign City Center.
///
/// A city keeps its map position, but its owner, defenses, and durability can
/// all change behind fog.  Retaining the values seen at the City Center gives
/// a controller a useful campaign memory without letting a hidden heal,
/// bombardment, or garrison rewrite its plan.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CitySighting {
    pub pos: Pos,
    pub turn: u32,
    pub owner: usize,
    pub hp: i32,
    pub wall_hp: i32,
    /// City combat strength at the last observation, including its then-live
    /// garrison and defense modifiers.
    pub strength: f64,
}

/// Fog-honest empire-level intelligence for a met major rival, reconciling
/// public World Rankings / ribbon totals against confirmed unit and city
/// sightings held in [`BeliefState`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RivalBelief {
    /// Public army strength (excluding treasury Gold where only the ribbon
    /// figure is shown).
    pub public_military_strength: f64,
    /// Sum of currently visible and staleness-discounted remembered military
    /// sightings attributed to this rival.
    pub accounted_military_strength: f64,
    /// Unseen military strength not explained by live or remembered sightings.
    pub unaccounted_military_strength: f64,
    pub public_city_count: usize,
    pub known_city_count: usize,
    /// Cities announced in public standings that this seat has not yet located.
    pub unseen_city_count: usize,
    pub tech_era: usize,
    /// Whether public World Rankings show active Science Victory points or
    /// Exoplanet movement per turn for this rival.
    pub space_race_active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BeliefState {
    /// Last confirmed sighting per enemy unit id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub units: BTreeMap<u32, Sighting>,
    /// Last confirmed combat state per foreign city id. Cities do not move,
    /// but they change hands and heal under fog, and a stale report is exactly
    /// the kind of mistake a fog-honest agent should be able to make.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cities: BTreeMap<u32, CitySighting>,
    /// Public-vs-seen military, city, and space-race belief per met major rival.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rivals: BTreeMap<usize, RivalBelief>,
    #[serde(default)]
    pub updated_turn: u32,
}

impl BeliefState {
    pub fn new() -> BeliefState {
        BeliefState::default()
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
            && self.cities.is_empty()
            && self.rivals.is_empty()
            && self.updated_turn == 0
    }

    /// Fold this turn's observations into memory. Units seen now are
    /// refreshed; a unit whose last known tile is currently visible and
    /// empty of it is forgotten, because the player can see it left.
    pub fn observe(&mut self, g: &Game, pid: usize) {
        let vis = g.player_visibility_bits(pid);
        self.updated_turn = g.turn;

        SEEN_NOW_SCRATCH.with(|cell| {
            let mut seen_now = cell.borrow_mut();
            seen_now.clear();
            for unit in g.units.values() {
                if unit.owner == pid || !g.sees(&vis, unit.pos) {
                    continue;
                }
                if !g.unit_detected_by(unit, pid) {
                    continue;
                }
                seen_now.push(unit.id);
                let strength =
                    crate::game::effective_strength(g.unit_strength(unit, false), unit.hp);
                let kind_str = unit.kind.as_str();
                if let Some(existing) = self.units.get_mut(&unit.id) {
                    existing.pos = unit.pos;
                    existing.turn = g.turn;
                    existing.owner = unit.owner;
                    if !crate::specmap::same_bytes(existing.kind.as_bytes(), kind_str.as_bytes()) {
                        existing.kind.clear();
                        existing.kind.push_str(kind_str);
                    }
                    existing.strength = strength;
                } else {
                    self.units.insert(
                        unit.id,
                        Sighting {
                            pos: unit.pos,
                            turn: g.turn,
                            owner: unit.owner,
                            kind: kind_str.to_string(),
                            strength,
                        },
                    );
                }
            }
            debug_assert!(seen_now.windows(2).all(|w| w[0] < w[1]));
            // Forget what we can see is gone: a remembered tile now in view and
            // no longer holding that unit is positive evidence it moved (or
            // died). Both `self.units` and `seen_now` are strictly ascending,
            // so a linear cursor replaces `binary_search`, and any unit kept
            // via `seen_now` is live while any unit kept outside `seen_now` is
            // already out of view (`!g.sees(&vis, sighting.pos)`), making a
            // second dead-unit retain pass redundant.
            let mut cursor = 0usize;
            let seen_slice = seen_now.as_slice();
            self.units.retain(|&id, sighting| {
                while cursor < seen_slice.len() && seen_slice[cursor] < id {
                    cursor += 1;
                }
                if cursor < seen_slice.len() && seen_slice[cursor] == id {
                    cursor += 1;
                    return true;
                }
                !g.sees(&vis, sighting.pos)
            });
            seen_now.clear();
        });

        for city in g.cities.values() {
            if city.owner == pid || !g.sees(&vis, city.pos) {
                continue;
            }
            let strength = g.city_strength(city.id);
            if let Some(existing) = self.cities.get_mut(&city.id) {
                existing.pos = city.pos;
                existing.turn = g.turn;
                existing.owner = city.owner;
                existing.hp = city.hp;
                existing.wall_hp = city.wall_hp;
                existing.strength = strength;
            } else {
                self.cities.insert(
                    city.id,
                    CitySighting {
                        pos: city.pos,
                        turn: g.turn,
                        owner: city.owner,
                        hp: city.hp,
                        wall_hp: city.wall_hp,
                        strength,
                    },
                );
            }
        }

        self.observe_rival_standings(g, pid, &vis);
    }

    fn observe_rival_standings(&mut self, g: &Game, pid: usize, vis: &TileBits) {
        if g.observed_military_power.is_empty() && g.observed_public_empire_stats.is_empty() {
            if !self.rivals.is_empty() {
                self.rivals.clear();
            }
            return;
        }
        const MAX_SEATS: usize = 64;
        let seat_cap = g.players.len().min(MAX_SEATS);
        let mut accounted = [0.0_f64; MAX_SEATS];
        for sighting in self.units.values() {
            if sighting.owner == pid || sighting.owner >= seat_cap {
                continue;
            }
            if !g
                .rules
                .units
                .get(sighting.kind.as_str())
                .is_some_and(|spec| spec.class == "military")
            {
                continue;
            }
            let age = self.updated_turn.saturating_sub(sighting.turn) as f64;
            accounted[sighting.owner] += sighting.strength / (1.0 + 0.05 * age);
        }
        let remembered = &g.players[pid].remembered_cities;
        let explored = &g.players[pid].explored;
        let mut known_cities = [0usize; MAX_SEATS];
        for city in g.cities.values() {
            if city.owner == pid || city.owner >= seat_cap {
                continue;
            }
            if g.sees(vis, city.pos)
                || remembered.contains_key(&city.id)
                || explored.contains(&city.pos)
            {
                known_cities[city.owner] += 1;
            }
        }
        self.rivals.retain(|&other, _| {
            other != pid
                && other < seat_cap
                && g.players[other].alive
                && g.players[other].is_major()
                && g.has_met(pid, other)
        });
        for other in 0..seat_cap {
            if other == pid
                || !g.players[other].alive
                || !g.players[other].is_major()
                || !g.has_met(pid, other)
            {
                continue;
            }
            let stats = g.observed_public_empire_stats.get(&other);
            let public_military_strength = stats
                .and_then(|s| s.military_no_treasury)
                .or_else(|| {
                    g.observed_military_power.get(&other).copied().map(|power| {
                        let gold_share =
                            g.players[other].gold.max(0.0) * crate::game::MILITARY_TREASURY_SHARE;
                        (power - gold_share).max(0.0)
                    })
                })
                .unwrap_or(0.0);
            let accounted_military_strength = accounted[other];
            let unaccounted_military_strength =
                (public_military_strength - accounted_military_strength).max(0.0);
            let known_city_count = known_cities[other];
            let public_city_count = stats
                .and_then(|s| s.city_count)
                .unwrap_or(known_city_count)
                .max(known_city_count);
            let unseen_city_count = public_city_count.saturating_sub(known_city_count);
            let tech_era = stats.and_then(|s| s.tech_era).unwrap_or(0);
            let space_race_active = stats.is_some_and(|s| {
                s.science_victory_points.unwrap_or(0.0) > 0.0
                    || s.science_victory_points_per_turn.unwrap_or(0.0) > 0.0
            });
            let belief = RivalBelief {
                public_military_strength,
                accounted_military_strength,
                unaccounted_military_strength,
                public_city_count,
                known_city_count,
                unseen_city_count,
                tech_era,
                space_race_active,
            };
            self.rivals
                .entry(other)
                .and_modify(|slot| *slot = belief)
                .or_insert(belief);
        }
    }

    /// Unseen military strength of `rival` implied by public standings minus
    /// currently visible and remembered sightings (`0.0` if unmet or fully seen).
    #[inline]
    pub fn unaccounted_military_of(&self, rival: usize) -> f64 {
        self.rivals
            .get(&rival)
            .map_or(0.0, |r| r.unaccounted_military_strength)
    }

    /// Number of public cities owned by `rival` that this seat has not yet located.
    #[inline]
    pub fn unseen_cities_of(&self, rival: usize) -> usize {
        self.rivals.get(&rival).map_or(0, |r| r.unseen_city_count)
    }

    /// Fog-honest Value-of-Information (VoI) score for scouting `target`.
    ///
    /// Combines immediate uncharted / fogged tile coverage at `target` and its
    /// adjacent hexes with tactical uncertainty reduction: refreshing stale
    /// hostile unit sightings near `target` and probing frontier approaches
    /// toward met rivals with large unaccounted military strength, unlocated
    /// cities, or active space-race projects. Reads zero hidden board state.
    pub fn scout_information_value(&self, g: &Game, pid: usize, target: Pos) -> f64 {
        let vis = g.player_visibility_bits(pid);
        let explored = &g.players[pid].explored;
        let tile_gain = |pos: Pos| -> f64 {
            if !g.map.tiles.contains_key(&pos) || g.sees(&vis, pos) {
                0.0
            } else if !explored.contains(&pos) {
                2.0
            } else {
                0.75
            }
        };
        let mut base_gain = tile_gain(target);
        for n in g.nbrs(target) {
            base_gain += tile_gain(n);
        }
        if base_gain <= 0.0 {
            return 0.0;
        }
        let war_mask = g.war_mask_cached(pid);
        let at_war_with = |other: usize| -> bool {
            match war_mask {
                Some(mask) if other < 64 => (mask & (1u64 << other)) != 0,
                _ => g.is_at_war(pid, other),
            }
        };
        let mut bonus = 0.0;
        for sighting in self.units.values() {
            if sighting.owner == pid || g.sees(&vis, sighting.pos) {
                continue;
            }
            if g.wdist(sighting.pos, target) > 3 {
                continue;
            }
            let age = self.staleness(sighting).min(15) as f64;
            if age <= 0.0 {
                continue;
            }
            let war_mult = if at_war_with(sighting.owner) {
                2.0
            } else {
                1.0
            };
            bonus += age * (sighting.strength * 0.05) * war_mult;
        }
        let remembered_cities = &g.players[pid].remembered_cities;
        for (&rival, rb) in &self.rivals {
            if rb.unaccounted_military_strength <= 0.0
                && rb.unseen_city_count == 0
                && !rb.space_race_active
            {
                continue;
            }
            let mut min_dist: Option<i32> = None;
            for city in g.cities.values() {
                if city.owner != rival {
                    continue;
                }
                if !g.sees(&vis, city.pos)
                    && !remembered_cities.contains_key(&city.id)
                    && !explored.contains(&city.pos)
                {
                    continue;
                }
                let d = g.wdist(city.pos, target);
                min_dist = Some(min_dist.map_or(d, |prev| prev.min(d)));
            }
            for city_sighting in self.cities.values() {
                if city_sighting.owner == rival {
                    let d = g.wdist(city_sighting.pos, target);
                    min_dist = Some(min_dist.map_or(d, |prev| prev.min(d)));
                }
            }
            let proximity = match min_dist {
                Some(d) => 1.0 / (1.0 + 0.15 * d.max(0) as f64),
                None => 0.35,
            };
            let war_mult = if at_war_with(rival) { 1.75 } else { 1.0 };
            let demand = rb.unaccounted_military_strength * 0.08
                + rb.unseen_city_count as f64 * 3.0
                + if rb.space_race_active { 4.0 } else { 0.0 };
            bonus += demand * war_mult * proximity;
        }
        base_gain + bonus
    }

    /// How many turns old a sighting is.
    pub fn staleness(&self, sighting: &Sighting) -> u32 {
        self.updated_turn.saturating_sub(sighting.turn)
    }

    /// Last-seen, now-hidden hostile military strength near a tile, discounted
    /// by staleness. Only hidden sightings count: callers that already account
    /// for live contacts must not count a refreshed sighting a second time. The
    /// calculation reads only a sighting's observed owner, kind, position, and
    /// strength; it never looks up that unit's current position, health, or
    /// existence.
    pub fn remembered_hidden_military_threat(
        &self,
        g: &Game,
        pid: usize,
        at: Pos,
        radius: i32,
        horizon: u32,
    ) -> f64 {
        let visible = g.player_vision_frame(pid);
        self.remembered_hidden_military_threat_in_view(g, pid, &visible, at, radius, horizon)
    }

    /// As [`Self::remembered_hidden_military_threat`], but using an already
    /// captured visibility frame.  A turn-level planner can retain this frame
    /// so a movement action does not retroactively alter which sightings were
    /// hidden when the plan was formed.
    pub fn remembered_hidden_military_threat_in_view(
        &self,
        g: &Game,
        pid: usize,
        visible: &TileBits,
        at: Pos,
        radius: i32,
        horizon: u32,
    ) -> f64 {
        if self.units.is_empty() || g.war_mask_cached(pid) == Some(0) {
            return 0.0;
        }
        let war_mask = g.war_mask_cached(pid);
        let inv_horizon = horizon.max(1) as f64;
        let mut total = 0.0;
        for sighting in self.units.values() {
            if sighting.owner == pid {
                continue;
            }
            let at_war = match war_mask {
                Some(mask) if sighting.owner < 64 => (mask & (1u64 << sighting.owner)) != 0,
                _ => g.is_at_war(pid, sighting.owner),
            };
            if !at_war || g.sees(visible, sighting.pos) || g.wdist(sighting.pos, at) > radius {
                continue;
            }
            if !g
                .rules
                .units
                .get(sighting.kind.as_str())
                .is_some_and(|spec| spec.class == "military")
            {
                continue;
            }
            let age = self.staleness(sighting).min(horizon) as f64;
            let decay = 1.0 - age / inv_horizon;
            total += sighting.strength * decay;
        }
        total
    }

    /// Enemy units we remember but cannot currently see.
    pub fn unseen_sightings(&self, g: &Game, pid: usize) -> Vec<&Sighting> {
        let vis = g.player_visibility_bits(pid);
        self.units
            .values()
            .filter(|s| s.owner != pid && !g.sees(&vis, s.pos))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::BeliefState;
    use crate::game::{Action, Game};

    fn two_player_game() -> Game {
        let mut g = Game::new_full(2, 30, 18, 4_101, 200, 0, false);
        for pid in 0..2 {
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|u| g.units[u].kind == "settler")
                .unwrap();
            g.current = pid;
            g.apply(pid, &Action::FoundCity { unit: settler }).unwrap();
        }
        g.current = 0;
        g
    }

    /// A unit seen once and then hidden stays in memory at its last known
    /// tile, and its staleness grows — that is the whole point. The sighting
    /// must happen away from our cities, or the tile stays permanently in
    /// view and we would simply watch the unit leave.
    #[test]
    fn remembers_a_unit_after_it_leaves_sight() {
        let mut g = two_player_game();
        let capital = g.player_city_ids(0)[0];
        let home = g.cities[&capital].pos;
        // A scout far from home is our only eye on the frontier.
        let frontier = g
            .map
            .tiles
            .keys()
            .copied()
            .find(|p| {
                g.wdist(*p, home) > 10
                    && g.map
                        .get(*p)
                        .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
            })
            .expect("a frontier tile");
        let scout = g.spawn_test_unit("scout", 0, frontier);
        let enemy_tile = g
            .nbrs(frontier)
            .into_iter()
            .find(|p| g.map.get(*p).is_some())
            .unwrap();
        let enemy = g.spawn_test_unit("warrior", 1, enemy_tile);

        let mut belief = BeliefState::new();
        belief.observe(&g, 0);
        assert!(belief.units.contains_key(&enemy), "the scout sees it");

        // The scout goes home and the enemy moves on: nobody can see the
        // frontier any more, so the last known tile must be remembered.
        g.units.get_mut(&scout).unwrap().pos = home;
        let far = g
            .map
            .tiles
            .keys()
            .copied()
            .find(|p| g.wdist(*p, home) > 10 && g.wdist(*p, enemy_tile) > 6)
            .expect("a distant tile");
        g.units.get_mut(&enemy).unwrap().pos = far;
        g.turn += 5;
        belief.observe(&g, 0);

        let remembered = belief.units.get(&enemy).expect("memory survives the fog");
        assert_eq!(
            remembered.pos, enemy_tile,
            "memory holds the LAST KNOWN tile"
        );
        assert_eq!(belief.staleness(remembered), 5);
        assert_eq!(belief.unseen_sightings(&g, 0).len(), 1);
    }

    /// Memory must not become omniscience: seeing the old tile empty is
    /// evidence the unit left, so the stale sighting is dropped.
    #[test]
    fn forgets_when_the_remembered_tile_is_seen_empty() {
        let mut g = two_player_game();
        let capital = g.player_city_ids(0)[0];
        let near = g.cities[&capital].pos;
        let enemy = g.spawn_test_unit("warrior", 1, near);
        let mut belief = BeliefState::new();
        belief.observe(&g, 0);
        assert!(belief.units.contains_key(&enemy));

        // It steps one tile — still inside our city's sight, so we watch it
        // go and must not keep believing it sits on the old tile.
        let neighbor = g
            .nbrs(near)
            .into_iter()
            .find(|p| g.map.get(*p).is_some())
            .unwrap();
        g.units.get_mut(&enemy).unwrap().pos = neighbor;
        belief.observe(&g, 0);
        let remembered = belief.units.get(&enemy).expect("still visible nearby");
        assert_eq!(remembered.pos, neighbor, "memory tracks the new tile");
    }

    #[test]
    fn rival_belief_and_scout_voi_are_fog_honest_and_prioritize_dark_threats() {
        let mut g = Game::new_full(3, 36, 22, 4_207, 200, 0, false);
        for pid in 0..3 {
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|u| g.units[u].kind == "settler")
                .unwrap();
            g.current = pid;
            g.apply(pid, &Action::FoundCity { unit: settler }).unwrap();
        }
        g.current = 0;
        g.set_fog_memory(true);
        g.record_contact(0, 1);
        g.record_contact(0, 2);
        g.at_war.insert((0, 1));

        // Let seat 0 discover seat 1's capital once, while seat 1's second city
        // and heavy army stay hidden in unexplored fog.
        let p1_cap = g.player_city_ids(1)[0];
        let p1_cap_pos = g.cities[&p1_cap].pos;
        let look_tile = g
            .nbrs(p1_cap_pos)
            .into_iter()
            .find(|&p| {
                g.map
                    .get(p)
                    .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
                    && g.unit_ids_at(p).is_empty()
            })
            .unwrap();
        let eye = g.spawn_test_unit("scout", 0, look_tile);
        g.apply(0, &Action::Fortify { unit: eye }).unwrap();
        g.apply(0, &Action::DisbandUnit { unit: eye }).unwrap();

        let hidden_site = g
            .map
            .tiles
            .keys()
            .copied()
            .find(|&p| {
                g.wdist(p, p1_cap_pos) >= 6
                    && !g.player_can_see(0, p)
                    && !g.players[0].explored.contains(&p)
                    && g.map
                        .get(p)
                        .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
                    && g.city_at(p).is_none()
            })
            .expect("hidden land site");
        let _hidden_city = g.found_city_for(1, hidden_site, None);
        let h1 = g.spawn_test_unit("knight", 1, hidden_site);
        let h2 = g.spawn_test_unit("knight", 1, hidden_site);

        let view = g.player_decision_view(0);
        let mut belief = BeliefState::new();
        belief.observe(&view, 0);

        let rb1 = belief.rivals.get(&1).expect("met rival 1 tracked");
        assert_eq!(rb1.public_city_count, 1);
        assert_eq!(rb1.known_city_count, 1);
        assert_eq!(rb1.unseen_city_count, 0);
        assert!(
            rb1.unaccounted_military_strength > 50.0,
            "two hidden Knights must register as unaccounted public military strength: {rb1:?}"
        );

        // Frontier fog near threatening rival 1 scores strictly higher VoI than
        // an equally unexplored tile far from rival 1.
        let near_front = view
            .nbrs(p1_cap_pos)
            .into_iter()
            .find(|&p| !view.players[0].explored.contains(&p))
            .unwrap_or_else(|| {
                view.map
                    .tiles
                    .keys()
                    .copied()
                    .filter(|&p| !view.players[0].explored.contains(&p))
                    .min_by_key(|&p| view.wdist(p, p1_cap_pos))
                    .unwrap()
            });
        let far_quiet = view
            .map
            .tiles
            .keys()
            .copied()
            .filter(|&p| {
                !view.players[0].explored.contains(&p)
                    && view.wdist(p, p1_cap_pos) > view.wdist(near_front, p1_cap_pos) + 8
            })
            .max_by_key(|&p| view.wdist(p, p1_cap_pos))
            .expect("distant unexplored tile");
        let voi_front = belief.scout_information_value(&view, 0, near_front);
        let voi_quiet = belief.scout_information_value(&view, 0, far_quiet);
        assert!(
            voi_front > voi_quiet,
            "frontier toward dark wartime army ({voi_front:.2}) must outrank quiet corner ({voi_quiet:.2})"
        );

        // Relocating the hidden Knights under unexplored fog must not change
        // either `RivalBelief` or `scout_information_value` (strict fog honesty).
        let other_hidden = g
            .map
            .tiles
            .keys()
            .copied()
            .find(|&p| {
                p != hidden_site
                    && !g.player_can_see(0, p)
                    && !g.players[0].explored.contains(&p)
                    && g.map
                        .get(p)
                        .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
            })
            .unwrap();
        g.units.get_mut(&h1).unwrap().pos = other_hidden;
        g.units.get_mut(&h2).unwrap().pos = other_hidden;
        let view_moved = g.player_decision_view(0);
        let mut belief_moved = BeliefState::new();
        belief_moved.observe(&view_moved, 0);
        assert_eq!(belief.rivals, belief_moved.rivals);
        assert_eq!(
            voi_front.to_bits(),
            belief_moved
                .scout_information_value(&view_moved, 0, near_front)
                .to_bits()
        );
    }
}
