//! `walls-rise-before-the-siege`: at Deity, while a major that is no friend
//! of ours fields at least our military power, a city of ours that can build
//! its next wall tier builds it ahead of routine work, before the siege.
//!
//! **Why.** `war-learns-the-castle` researches Castles and Siege Tactics and
//! left the building to `war-front-walls-climb-the-tiers`, which was cut on
//! 2026-12-17 (#8209) on games against milder rivals. Since then the higher
//! tiers are ordered once a city is under fire, when its damaged walls can no
//! longer be raised (`Game::can_produce`, as in the game), or as routine work
//! at a median turn 124. In 48 live Deity games against RHAI v5 to 2026-12-26,
//! 59 cities fell at war from turn 90 on behind Ancient Walls, 39 of them
//! while the seat knew Castles.
//!
//! **What it does.** From turn [`RISE_FIRST_TURN`], once the seat knows
//! Castles, each turn, for every city whose next tier (Ancient, Medieval,
//! Renaissance Walls, its civ's own version included) is on its menu and at
//! most [`RISE_MAX_TURNS`] turns away, that wall takes the head of the queue.
//! A wall already begun is finished. The head stays when it is a wall, a
//! wonder, a Settler, a project that pays Diplomatic points, repairs or
//! launches, a build done next turn, or a land soldier done within
//! [`RISE_SOLDIER_TURNS`]. The head that gives way keeps its progress, and
//! the defence handoffs that run after this claim keep the last word.
//!
//! Before that nothing runs. From turn 75 the same walls won as often (102
//! games against 103 of 169) and cost growth by turn 100, and Ancient Walls
//! ahead of routine work did not pay
//! (`border-cities-wall-against-the-stronger`, 97 wins against 94 of 192).
//! Deity at Online speed with more than two majors only: nothing else is
//! measured. Off, nothing runs. Journal: "walls-rise-before-the-siege:".

use super::*;

/// The first turn the walls rise, at Online speed.
const RISE_FIRST_TURN: u32 = 90;

/// The longest build, in turns, a city takes on for its next wall tier.
const RISE_MAX_TURNS: f64 = 12.0;

/// A land soldier this close to done keeps the queue.
const RISE_SOLDIER_TURNS: f64 = 2.0;

/// A rival's military power, as a share of ours, that makes the walls rise.
const RISE_POWER_RATIO: f64 = 1.0;

impl AdvancedAi {
    /// The strongest living major we have met that is no friend, ally or team
    /// mate, when it fields at least [`RISE_POWER_RATIO`] of our power: the
    /// major and its power over ours.
    fn rising_walls_rival(g: &Game, pid: usize) -> Option<(usize, f64)> {
        let ours = g.military_power(pid).max(1.0);
        g.players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && g.has_met(pid, other.id)
                    && !g.same_team(pid, other.id)
                    && !g.are_friends(pid, other.id)
                    && g.alliance_with(pid, other.id).is_none()
            })
            .map(|other| (other.id, g.military_power(other.id) / ours))
            .filter(|(_, ratio)| *ratio >= RISE_POWER_RATIO)
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
    }

    /// Whether `item` keeps the head of a queue the next wall tier asks for.
    fn rising_walls_leave(g: &Game, item: &Item, turns: f64) -> bool {
        let kept = match item {
            Item::Wonder { .. } | Item::Repair { .. } => true,
            Item::Building { building } => g.rules.is_wall(*building),
            Item::Unit { unit } => *unit == crate::name!("settler"),
            Item::Project { project } => {
                let name = project.as_str();
                ["send_aid", "train_", "repair_", "launch_", "exoplanet", "laser"]
                    .iter()
                    .any(|part| name.contains(part))
            }
            _ => false,
        };
        kept || turns <= 1.0
            || (Self::war_front_defender(g, item) && turns <= RISE_SOLDIER_TURNS)
    }

    /// See the module. Exact no-op with the gene off.
    pub(super) fn claim_walls_rise_before_the_siege(&self, g: &mut Game, pid: usize) {
        if !self.walls_rise_before_the_siege
            || !self.plays_planning_rules()
            || g.difficulty != "deity"
            || crate::mirror::modeled_major_player_count(g) <= 2
            || !g.players[pid].techs.contains(&crate::name!("castles"))
            || g.game_speed != crate::setup::GameSpeed::Online
            || g.turn < RISE_FIRST_TURN
        {
            return;
        }
        let Some((rival, ratio)) = Self::rising_walls_rival(g, pid) else {
            return;
        };
        for cid in g.player_city_ids(pid) {
            let Some(wall) = ["walls", "medieval_walls", "renaissance_walls"]
                .iter()
                .find_map(|family| BasicAi::civ_building(g, pid, cid, family))
            else {
                continue;
            };
            let production = g.city_yields(cid).production.max(0.1);
            let turns_for = |g: &Game, item: &Item| {
                g.host_production_turns(cid, item)
                    .filter(|turns| turns.is_finite() && *turns > 0.0)
                    .unwrap_or_else(|| g.item_remaining_cost_for_city(pid, cid, item) / production)
            };
            let turns = turns_for(g, &wall);
            if turns > RISE_MAX_TURNS && g.item_invested_production(cid, &wall) <= 0.0 {
                continue;
            }
            let head = g.cities[&cid].queue.first().cloned();
            if head
                .as_ref()
                .is_some_and(|item| Self::rising_walls_leave(g, item, turns_for(g, item)))
            {
                continue;
            }
            let order = Action::Produce {
                city: cid,
                item: wall.clone(),
            };
            if g.apply(pid, &order).is_err() {
                continue;
            }
            think!(self.journal(), Military, Decision,
                "{} raises its {} before the siege", g.cities[&cid].name, Self::plain_item(&wall);
                "walls-rise-before-the-siege: {} fields {ratio:.1}x our power; {turns:.1} turns{}",
                g.players[rival].civ,
                head.map_or(String::new(), |item| format!(
                    "; {} keeps its progress", Self::plain_item(&item))));
        }
    }
}

#[cfg(test)]
mod tests;
