//! After the walls, put the Archers behind them within reach of an upgrade.
//! The wartime continuity rule keeps a Machinery path already started, but
//! waiting for the declaration leaves little time to start it. This looks
//! only at an idle research slot and a hostile neighbour the live seat knows.

use super::*;
use crate::ai::advanced::border_cities_wall_against_the_stronger::BORDER_TILES;
use crate::ai::advanced::capital_walls_before_the_surprise::{
    CAPITAL_DOOR_RATIO, CAPITAL_WATCH_TILES,
};

/// Price the full path, including Iron Working. An upgrade more than 25
/// Online turns away is too distant to displace the seat's own plan.
/// Use the research cost scale. A 50-turn timer would last 33 turns online.
#[allow(non_snake_case)]
#[inline(always)]
fn MAX_STANDARD_TURNS() -> f64 { crate::ai::knobs::f(997, 50.0) }

impl AdvancedAi {
    pub(super) fn frontier_archers_goal(&self, g: &Game, pid: usize) -> Option<Name> {
        let goal = crate::name!("machinery");
        let apprenticeship = crate::name!("apprenticeship");
        let player = g.players.get(pid)?;
        if !self.frontier_walls_before_the_surprise
            || !self.plays_planning_rules()
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || crate::mirror::modeled_major_player_count(g) < 3
            || player.research.is_some()
            || player.techs.contains(&goal)
            // After Apprenticeship the Men-at-Arms tier is open, and
            // Education or Gunpowder can be the better defence.
            || player.techs.contains(&apprenticeship)
            || !player.techs.contains(&crate::name!("masonry"))
            || !player.techs.contains(&crate::name!("currency"))
            || !player.techs.contains(&crate::name!("archery"))
            || g.at_war_with_a_major(pid)
            || Self::archers_for_crossbows(g, pid) < 2
        {
            return None;
        }
        let cities = g.player_city_ids(pid);
        if cities.len() < 2 || g.host_remaining_research_cost(pid, goal)? <= 0.0 {
            return None;
        }
        // An unobserved strength estimate is not enough to divert research.
        let ours = *g.observed_military_power.get(&pid)?;
        if !(ours.is_finite() && ours > 0.0) {
            return None;
        }
        let hostile = |other| {
            Self::border_rival(g, pid, other)
                && Self::border_rival_hostile(g, pid, other)
                && !self.four_faces_spares(g, pid, other)
                && g.observed_military_power
                    .get(&other)
                    .is_some_and(|power| power.is_finite() && *power >= CAPITAL_DOOR_RATIO() * ours)
        };
        let watched = cities.into_iter().any(|cid| {
            let city = &g.cities[&cid];
            if g.city_max_wall_hp(city) == 0 {
                return false;
            }
            let near = |pos| g.wdist_capped(city.pos, pos, BORDER_TILES()) <= BORDER_TILES();
            g.cities.values().any(|other| {
                other.owner != pid
                    && near(other.pos)
                    && g.host_observed.contains(&other.pos)
                    && hostile(other.owner)
            }) || player
                .remembered_cities
                .values()
                .any(|other| near(other.pos) && hostile(other.owner))
                || Self::capital_watch_seen(g, pid, city.pos, CAPITAL_WATCH_TILES)
                    .any(|unit| !g.is_embarked(unit) && hostile(unit.owner))
        });
        if !watched {
            return None;
        }
        let science = Self::war_science_per_turn(g, pid);
        // Leave a close Apprenticeship finish or a usable Iron supply to
        // the regular research plan. Crossbows can wait for a melee upgrade.
        if g.host_can_research(pid, apprenticeship) == Some(true)
            && (g.strategic_stockpile(pid, crate::name!("iron")) > 0.0
                || g.host_remaining_research_cost(pid, apprenticeship)
                    .is_some_and(|left| left <= 2.0 * science))
        {
            return None;
        }
        let turns = (Self::war_remaining_research_cost(g, pid, goal) / science).ceil();
        (turns > 0.0
            && turns <= g.game_speed.scale(MAX_STANDARD_TURNS())
            && turns < f64::from(g.max_turns.saturating_sub(g.turn)))
        .then_some(goal)
    }
}

#[cfg(test)]
mod tests;
