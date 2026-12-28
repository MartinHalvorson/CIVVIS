//! Finish a short, legal native frontier wall before a visible armored attack.

use super::super::CITY_MAX_HP;
use super::{Action, AdvancedAi, Game, Item};
use std::collections::BTreeMap;

const APPROACH: i32 = 5;
const DRY_STEPS: usize = 4;
const MAX_BUILD_TURNS: f64 = 4.0;

impl AdvancedAi {
    fn frontier_wall_profile(&self, g: &Game, pid: usize) -> bool {
        if self.plays_planning_rules() {
            return pid == crate::game::MIRRORED_SEAT
                && !g.host_observed.is_empty()
                && g.at_war_with_a_major(pid);
        }
        g.difficulty == "deity"
            && g.map_script == crate::setup::MapScript::Pangaea
            && self.native_duel_wall_profile(g, pid)
            && g.is_at_war(pid, 1)
    }

    fn frontier_armor_contact(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let center = g.cities[&cid].pos;
        let Some(defense) = g.observed_city_strength.get(&cid).copied() else {
            return false;
        };
        if !defense.is_finite() || defense <= 0.0 {
            return false;
        }
        let mut armor = false;
        let mut attackers = 0;
        let general = self.plays_planning_rules();
        for unit in g.units.values().filter(|unit| {
            if general {
                unit.owner != pid
                    && g.players[unit.owner].alive
                    && g.players[unit.owner].is_major()
                    && g.is_at_war(pid, unit.owner)
            } else {
                unit.owner == 1
            }
        }) {
            let spec = &g.rules.units[unit.kind];
            if unit.hp < 60
                || spec.class != "military"
                || spec.promotion_class == "recon"
                || !spec.is_melee_capable()
                || !matches!(spec.domain.as_deref(), None | Some("land"))
                || g.is_embarked(unit)
                || g.wdist_capped(unit.pos, center, APPROACH) > APPROACH
                || !g.host_observed.contains(&unit.pos)
                || !g.unit_visible_to(unit.id, pid)
            {
                continue;
            }
            let strength = g.unit_strength(unit, false);
            if strength < defense + 4.0
                || !g
                    .dry_road_steps(unit.id, center, 1, DRY_STEPS)
                    .contains_key(&unit.pos)
            {
                continue;
            }
            attackers += 1;
            armor |= spec.promotion_class == "heavy_cavalry" && strength >= defense + 8.0;
            if armor && attackers >= 2 {
                return true;
            }
        }
        false
    }

    /// Whether the armor that asks for this frontier city's wall is still
    /// there: the wall it began keeps the queue until it is done.
    pub(in crate::ai::advanced) fn frontier_wall_still_wanted(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> bool {
        self.frontier_wall_profile(g, pid)
            && g.cities
                .get(&cid)
                .is_some_and(|city| !city.is_capital && city.original_owner == pid)
            && self.frontier_armor_contact(g, pid, cid)
    }

    fn frontier_wall_production_hold(&self, g: &Game, pid: usize, cid: u32) -> Option<f64> {
        let item = g.cities[&cid].queue.first()?;
        // A Spaceport or a launch is the game itself, and its own holds would
        // put it back over the wall next turn.
        let launch = match item {
            Item::District { district, .. } => {
                g.district_family(*district) == crate::name!("spaceport")
            }
            Item::Project { project } => Game::is_space_race_project(project.as_str()),
            _ => false,
        };
        if launch
            && self.plays_planning_rules()
            && Self::production_commitment_is_legal(g, pid, cid, item)
        {
            return Some(0.0);
        }
        if g.item_invested_production(cid, item) <= 0.0
            || !Self::production_commitment_is_legal(g, pid, cid, item)
        {
            return None;
        }
        let eta = g
            .host_production_turns(cid, item)
            .filter(|eta| eta.is_finite() && *eta > 0.0);
        // This city is still undamaged, unlike the emergency siege handoff.
        // Its two-turn Trebuchet or three-turn Bombard can finish before a
        // new wall. Protect paid land guns here as well as local defenders.
        let field_gun = match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                let spec = &g.rules.units[unit];
                spec.siege && matches!(spec.domain.as_deref(), None | Some("land"))
            }
            _ => false,
        };
        if field_gun || Self::active_queue_answers_siege(g, item) {
            return Some(eta.unwrap_or(0.0));
        }
        eta.filter(|eta| *eta <= 1.0)
    }

    fn frontier_wall_production_observation(&self, g: &Game, pid: usize) -> BTreeMap<u32, f64> {
        if !self.frontier_wall_profile(g, pid) {
            return BTreeMap::new();
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                self.frontier_wall_production_hold(g, pid, cid)
                    .map(|eta| (cid, eta))
            })
            .collect()
    }

    /// Pin paid queues on the authoritative host frame. The live adapter may
    /// pause a different queue on the clone when its last requested item is
    /// not the host's actual item. Aksu's 2-turn Keshig and 3-turn Bombard
    /// then looked idle despite their paid work on the native board.
    pub fn observe_native_frontier_wall_production(&mut self, g: &Game, pid: usize) {
        self.native_frontier_production_observation = self
            .frontier_wall_profile(g, pid)
            .then(|| (g.turn, self.frontier_wall_production_observation(g, pid)));
    }

    /// Only reconcile a discrepant wall request in a city that meets the
    /// armored frontier rule and still has host-quoted faster paid work.
    pub fn native_frontier_wall_should_keep_host_queue(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> bool {
        let Some((_, holds)) = self
            .native_frontier_production_observation
            .as_ref()
            .filter(|(turn, _)| *turn == g.turn)
        else {
            return false;
        };
        let Some((held, city)) = holds.get(&cid).zip(g.cities.get(&cid)) else {
            return false;
        };
        city.owner == pid
            && !city.is_capital
            && city.original_owner == pid
            && city.hp == CITY_MAX_HP
            && g.observed_city_max_wall_hp.get(&cid).copied() == Some(city.wall_hp)
            && Self::native_duel_next_wall(g, cid).is_some_and(|(_, wall, _)| {
                g.host_production_turns(cid, &wall)
                    .is_some_and(|eta| 0.0 < eta && eta <= MAX_BUILD_TURNS && *held <= eta)
            })
            && self.frontier_armor_contact(g, pid, cid)
    }

    pub(in crate::ai::advanced) fn take_frontier_wall_production(
        &mut self,
        g: &Game,
        pid: usize,
    ) -> BTreeMap<u32, f64> {
        self.native_frontier_production_observation
            .take()
            .filter(|(turn, _)| *turn == g.turn)
            .map_or_else(
                || self.frontier_wall_production_observation(g, pid),
                |(_, queues)| queues,
            )
    }

    /// Native Spain first hit fully intact Teotihuacán after t136. Its
    /// three-turn Medieval Walls started that turn but disappeared from the
    /// legal menu after the hit. The visible Tanks and Infantry approached
    /// several turns earlier while the city could still build its walls.
    pub(in crate::ai::advanced) fn claim_native_duel_frontier_wall(
        &self,
        g: &mut Game,
        pid: usize,
        confirmed_city: Option<u32>,
        observed_holds: &BTreeMap<u32, f64>,
    ) -> Option<(u32, Item)> {
        if !self.frontier_wall_profile(g, pid) {
            return None;
        }
        let mut best: Option<((i32, u32, u32), Item)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if Some(cid) == confirmed_city
                || city.is_capital
                || city.original_owner != pid
                || city.hp < CITY_MAX_HP
                || g.observed_city_max_wall_hp.get(&cid).copied() != Some(city.wall_hp)
            {
                continue;
            }
            let Some((_, wall, tech)) = Self::native_duel_next_wall(g, cid) else {
                continue;
            };
            let held = city.queue.first();
            // An upgrade already running is not a new reservation. At
            // Teotihuacán, already-started walls at Tenochtitlan and
            // Xochicalco hid the open three-turn quote until the first hit.
            if held == Some(&wall) {
                continue;
            }
            let Some(turns) = g.host_production_turns(cid, &wall) else {
                continue;
            };
            if !(0.0 < turns && turns <= MAX_BUILD_TURNS)
                || turns >= f64::from(g.max_turns.saturating_sub(g.turn))
                || !g.players[pid].techs.contains(&tech)
                || !g.can_produce(pid, cid, &wall)
                || observed_holds.get(&cid).is_some_and(|eta| *eta <= turns)
                || self
                    .frontier_wall_production_hold(g, pid, cid)
                    .is_some_and(|eta| eta <= turns)
                // One or two turns from done, and `claim_paused_district_finishes`
                // would take the queue back for it.
                || (self.plays_planning_rules()
                    && self.paused_district_finish_item(g, pid, cid).is_some())
                || !self.frontier_armor_contact(g, pid, cid)
            {
                continue;
            }
            let key = (-city.pop, turns.ceil() as u32, cid);
            if best.as_ref().is_none_or(|(old, _)| key < *old) {
                best = Some((key, wall));
            }
        }
        let ((_, turns, cid), wall) = best?;
        if g.cities[&cid].queue.first() != Some(&wall) {
            g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: wall.clone(),
                },
            )
            .ok()?;
            crate::think!(self.journal(), Military, Decision,
                "{} raises {} before the armor reaches it", g.cities[&cid].name, Self::plain_item(&wall);
                "two visible takers have a short dry approach including armor; the undamaged city's host offers a {turns}-turn wall");
        }
        Some((cid, wall))
    }
}

#[cfg(test)]
#[path = "frontier_wall_tests.rs"]
mod tests;
