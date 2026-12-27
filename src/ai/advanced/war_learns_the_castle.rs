//! `war-learns-the-castle`: at war with a major fielding at least our power,
//! research the next wall tier (Castles, then Siege Tactics) for the capital
//! or a front city that stands behind the tier below.
//!
//! **Why (T11/T12 6-player games, 2026-12-05..11).** `duel-war-learns-the-castle`
//! fixed this for native duels only (`native_duel_wall_profile`: two majors,
//! Domination and Score alone). The 6-player seats show the same hole. Of the
//! 45 cities stormed from turn 70 on, 20 fell before the seat knew Castles,
//! behind Ancient Walls (100 wall points) or none. Two were capitals:
//! - `civvis-t11-20261211T222952Z` (Deity, Vietnam): the Cree (1548 power
//!   against our 882) declared at t129. Research went to Sanitation,
//!   Chemistry and Rocketry (`rival-launch-outranks-the-army-upgrade`) while
//!   our cities built Archers. Thăng Long (pop 14, the capital) fell at t138
//!   behind Ancient Walls. Castles came at t148, and the armed
//!   `war-front-walls-climb-the-tiers` ordered Medieval Walls in four cities
//!   that turn; three more fell by t164. Machinery came at t147, yet Flight
//!   had come at t129.
//! - `civvis-t11-20261211T060828Z` (Deity, Egypt): Cairo fell at t140 and the
//!   seat never learned Castles; Medina and Jeddah fell at 116 and 135.
//!
//! Castles costs 390 Science and needs only Construction (`techs.json`): a
//! few turns for a seat making 150 a turn.
//!
//! **What the gene does.** At war with a living major whose military power is
//! at least [`WAR_CASTLE_POWER_RATIO`] times ours, the wall city is chosen:
//! - our capital, if it stands behind a tier with a next one (Ancient Walls →
//!   Castles, Medieval Walls → Siege Tactics), or else
//! - the most populous such city with a visible land soldier of that rival
//!   within [`WAR_CASTLE_FRONT_TILES`].
//!
//! Its unlock becomes a research goal when:
//! - the tech is unknown and legal (the host's eligibility, or every ancestor
//!   known);
//! - it is at most [`WAR_CASTLE_RESEARCH_TURNS`] of research away;
//! - the walls are at most [`WAR_CASTLE_BUILD_TURNS`] of the city's
//!   Production;
//! - the game has the turns left;
//! - and the current research does not finish this turn.
//!
//! The goal takes the duel goal's slot in `research.rs` (behind the Masonry
//! goals) when the duel goal is silent. `war-front-walls-climb-the-tiers`
//! builds the walls once the tech lands. Off: unchanged.

use super::*;

/// Most turns of research the war allows the next wall tier (the duel gene's
/// `DUEL_WAR_CASTLE_RESEARCH_TURNS`).
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn WAR_CASTLE_RESEARCH_TURNS() -> f64 { crate::ai::knobs::f(1846, 8.0) }

/// Most turns the wall city may need to build the walls after (the cap
/// `war-front-walls-climb-the-tiers` builds under).
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn WAR_CASTLE_BUILD_TURNS() -> f64 { crate::ai::knobs::f(1843, 8.0) }

/// The rival's military power, as a share of ours, at which the war calls
/// for the next tier.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn WAR_CASTLE_POWER_RATIO() -> f64 { crate::ai::knobs::f(1845, 1.0) }

/// Tiles from a city within which a soldier of the rival makes it a front
/// city.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn WAR_CASTLE_FRONT_TILES() -> i32 { crate::ai::knobs::i(1844, 8) }

impl AdvancedAi {
    /// The next wall tier `city` can raise and its unlock, when it stands
    /// behind a lower tier: Ancient Walls → Medieval Walls (Castles),
    /// Medieval Walls → Renaissance Walls (Siege Tactics).
    pub(crate) fn war_castle_next_wall(city: &crate::game::City) -> Option<(Item, Name)> {
        let has = |building: Name| city.buildings.contains(&building);
        let (building, tech) = if has(crate::name!("renaissance_walls")) {
            return None;
        } else if has(crate::name!("medieval_walls")) {
            (
                crate::name!("renaissance_walls"),
                crate::name!("siege_tactics"),
            )
        } else if has(crate::name!("walls")) {
            (crate::name!("medieval_walls"), crate::name!("castles"))
        } else {
            return None;
        };
        Some((Item::Building { building }, tech))
    }

    /// The majors at war with us fielding at least
    /// [`WAR_CASTLE_POWER_RATIO`] times our military power.
    fn war_castle_rivals(g: &Game, pid: usize) -> Vec<usize> {
        let ours = g.military_power(pid).max(1.0);
        g.players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && g.is_at_war(pid, other.id)
                    && g.military_power(other.id) >= WAR_CASTLE_POWER_RATIO() * ours
            })
            .map(|other| other.id)
            .collect()
    }

    /// `war-learns-the-castle`: the city whose walls the war calls to raise,
    /// with the wall item and its unlock: the capital if it has a next tier,
    /// else the most populous such city with a land soldier of a stronger
    /// rival at war within [`WAR_CASTLE_FRONT_TILES`]. `None` with the gene
    /// off or no such war.
    pub(crate) fn war_castle_city(&self, g: &Game, pid: usize) -> Option<(u32, Item, Name)> {
        if !self.war_learns_the_castle {
            return None;
        }
        let rivals = Self::war_castle_rivals(g, pid);
        if rivals.is_empty() {
            return None;
        }
        let ours: Vec<&crate::game::City> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| g.cities.get(&cid))
            .filter(|city| city.hp > 0)
            .collect();
        if let Some(capital) = ours.iter().find(|city| city.is_capital) {
            if let Some((wall, tech)) = Self::war_castle_next_wall(capital) {
                return Some((capital.id, wall, tech));
            }
        }
        let visible = g.player_vision_frame(pid);
        let soldiers: Vec<Pos> = g
            .units
            .values()
            .filter(|unit| {
                rivals.contains(&unit.owner)
                    && !g.is_embarked(unit)
                    && g.sees(&visible, unit.pos)
                    && g.unit_visible_to(unit.id, pid)
            })
            .filter(|unit| {
                g.rules.units.get(unit.kind).is_some_and(|spec| {
                    spec.class == "military"
                        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                })
            })
            .map(|unit| unit.pos)
            .collect();
        ours.iter()
            .filter(|city| {
                soldiers
                    .iter()
                    .any(|pos| g.wdist(*pos, city.pos) <= WAR_CASTLE_FRONT_TILES())
            })
            .filter_map(|city| {
                Self::war_castle_next_wall(city).map(|(wall, tech)| (city.pop, city.id, wall, tech))
            })
            .max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, cid, wall, tech)| (cid, wall, tech))
    }

    /// `war-learns-the-castle`: the wall tier's unlock as a research goal, or
    /// `None` (always with the gene off). See the module.
    pub(crate) fn war_castle_research(&self, g: &Game, pid: usize) -> Option<Name> {
        let (cid, wall, tech) = self.war_castle_city(g, pid)?;
        let player = &g.players[pid];
        if player.techs.contains(&tech) {
            return None;
        }
        let legal = g.host_can_research(pid, tech).unwrap_or_else(|| {
            g.rules
                .tech_ancestors
                .get(tech.as_str())
                .is_some_and(|ancestors| {
                    ancestors
                        .iter()
                        .all(|ancestor| player.techs.contains(&Name::new(ancestor)))
                })
        });
        if !legal {
            return None;
        }
        let science = Self::war_science_per_turn(g, pid);
        if let Some(current) = player.research.as_deref() {
            if current == tech.as_str() {
                return None;
            }
            let left = g
                .host_remaining_research_cost(pid, Name::new(current))
                .unwrap_or_else(|| (g.tech_cost(current) - player.research_progress).max(0.0));
            if left <= science {
                return None;
            }
        }
        let research = (Self::war_remaining_research_cost(g, pid, tech) / science)
            .ceil()
            .max(1.0);
        let production = g.city_yields(cid).production;
        let build = if production > 0.0 {
            (g.item_cost_for_city(pid, cid, &wall) / production).ceil()
        } else {
            f64::INFINITY
        };
        (research <= WAR_CASTLE_RESEARCH_TURNS()
            && build.is_finite()
            && build > 0.0
            && build <= WAR_CASTLE_BUILD_TURNS()
            && f64::from(g.max_turns.saturating_sub(g.turn)) > research + build)
            .then_some(tech)
    }
}

#[cfg(test)]
mod tests;
