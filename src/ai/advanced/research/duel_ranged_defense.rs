//! A close ranged upgrade for an Archer line facing a native duel invasion.

use super::super::capital_crossbow_watch::NATIVE_DUEL_RANGED_RESEARCH_TURNS;
use super::*;

const WATCH_TILES: i32 = 7;
const MIN_ARCHERS: usize = 3;

impl AdvancedAi {
    /// In Montezuma's native duel with France (20261203T010940Z), Machinery
    /// was already boosted, but the Archer line waited through Military
    /// Tactics and Buttress while a French gun and escort approached. The
    /// first upgrade landed five turns into the war with a frontier city gone.
    pub(super) fn native_duel_ranged_defense_goal(&self, g: &Game, pid: usize) -> Option<Name> {
        let victory = &g.victory_conditions;
        let duel_profile = g.game_speed == crate::setup::GameSpeed::Online
            && victory.domination
            && victory.score
            && !victory.science
            && !victory.culture
            && !victory.diplomatic
            && !victory.religious
            && crate::mirror::modeled_major_player_count(g) == 2;
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || (!self.plays_planning_rules() && !duel_profile)
        {
            return None;
        }
        // Price and count the same Archer line the capital upgrade watch
        // uses. Nubia fields Pitati Archers, not the generic unit.
        let from = Self::native_duel_archer_kind(g, pid);
        let target = g.player_unit_replacement(pid, crate::name!("crossbowman"));
        let target_spec = g.rules.units.get(target.as_str())?;
        let tech = Name::new(target_spec.tech.as_deref()?);
        let player = &g.players[pid];
        if player.techs.contains(&tech)
            || player.research.as_deref() == Some(tech.as_str())
            || g.host_can_research(pid, tech) != Some(true)
            || !g.available_techs(pid).contains(&tech)
        {
            return None;
        }
        let science = Self::war_science_per_turn(g, pid);
        let turns = (g.host_remaining_research_cost(pid, tech)? / science)
            .ceil()
            .max(1.0);
        let max_turns = if self.plays_planning_rules() {
            g.game_speed
                .scale(NATIVE_DUEL_RANGED_RESEARCH_TURNS * 2.0)
                .ceil()
                .max(NATIVE_DUEL_RANGED_RESEARCH_TURNS)
        } else {
            NATIVE_DUEL_RANGED_RESEARCH_TURNS
        };
        if turns > max_turns || turns >= f64::from(g.max_turns.saturating_sub(g.turn)) {
            return None;
        }
        // The native policy banks interrupted work. Give an incumbent
        // already within one science tick the chance to finish first.
        if let Some(current) = player.research.as_deref() {
            if g.host_remaining_research_cost(pid, Name::new(current))? <= science {
                return None;
            }
        }
        let (gold, materials) = g.unit_upgrade_price_to(pid, from, target)?;
        if materials != 0.0 || player.gold < gold {
            return None;
        }
        let archers: Vec<_> = g
            .units
            .values()
            .filter(|unit| {
                unit.owner == pid
                    && unit.kind == from
                    && unit.hp >= 40
                    && !g.is_embarked(unit)
                    && g.map
                        .get(unit.pos)
                        .and_then(|tile| tile.owner_city)
                        .and_then(|city| g.cities.get(&city))
                        .is_some_and(|city| city.owner == pid)
            })
            .collect();
        let our_power = g.military_power(pid);
        // With one rival its column can only be meant for us. Among several, a
        // neighbour's border garrison is no column: ask for a war, or for one
        // that may be declared on us.
        let one_rival = crate::mirror::modeled_major_player_count(g) == 2;
        let hostile = |rival: usize| {
            one_rival
                || g.is_at_war(pid, rival)
                || (g.peace_treaty_until(pid, rival).is_none()
                    && g.players[rival]
                        .observed_diplomatic_state
                        .get(&pid)
                        .is_some_and(|s| matches!(s.as_str(), "UNFRIENDLY" | "DENOUNCED")))
        };
        let rivals: Vec<usize> = if self.plays_planning_rules() {
            g.players
                .iter()
                .filter(|other| {
                    other.id != pid
                        && other.alive
                        && other.is_major()
                        && !g.are_friends(pid, other.id)
                        && !g.are_allied(pid, other.id)
                        && g.military_power(other.id) >= 0.9 * our_power
                        && hostile(other.id)
                })
                .map(|other| other.id)
                .collect()
        } else if !g.are_friends(pid, 1)
            && !g.are_allied(pid, 1)
            && g.military_power(1) >= 0.9 * our_power
        {
            vec![1]
        } else {
            Vec::new()
        };
        if archers.len() < MIN_ARCHERS || rivals.is_empty() {
            return None;
        }

        let ranged_power = target_spec.ranged_attack_strength();
        g.player_city_ids(pid)
            .into_iter()
            .any(|id| {
                let center = g.cities[&id].pos;
                let near = |p| g.wdist_capped(center, p, WATCH_TILES) <= WATCH_TILES;
                if !archers.iter().any(|unit| near(unit.pos)) {
                    return false;
                }
                rivals.iter().any(|&rival| {
                    let mut gun = false;
                    let mut taker = false;
                    for unit in g.units.values().filter(|u| {
                        u.owner == rival
                            && u.hp >= 40
                            && near(u.pos)
                            && !g.is_embarked(u)
                            && g.host_observed.contains(&u.pos)
                    }) {
                        let spec = &g.rules.units[unit.kind];
                        if spec.class != "military"
                            || !matches!(spec.domain.as_deref(), None | Some("land"))
                        {
                            continue;
                        }
                        if spec.ranged_attack_strength().max(spec.bombard_strength) >= ranged_power
                        {
                            gun = true;
                        } else if spec.is_melee_capable() && spec.strength >= ranged_power {
                            taker = true;
                        }
                        if gun && taker {
                            return true;
                        }
                    }
                    false
                })
            })
            .then_some(tech)
    }
}

#[cfg(test)]
mod tests;
