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
    #[serde(default)]
    pub updated_turn: u32,
}

impl BeliefState {
    pub fn new() -> BeliefState {
        BeliefState::default()
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty() && self.cities.is_empty() && self.updated_turn == 0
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
}
