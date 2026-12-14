//! Research the missing wall-breaking capability before an expedition stalls.
//!
//! A Conquest target with observed walls is a concrete technology debt. This
//! opt-in unlocks the cheapest missing land siege technology only while the
//! empire has neither a siege unit committed nor an unlocked siege design.
//! Production, strategic materials and later modernization remain separate
//! decisions. Existing defensive and appointed breakthrough goals run first.

use super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};

/// `domination-siege-research-2`: the target's wall pool, current or full,
/// from which a stronger buildable land siege design is worth researching
/// although one is already fielded. 300 is the Medieval tier. Live King
/// 2026-10-03T072557Z: the Cree held 400-HP walls from t123, our siege train
/// stayed on Trebuchets (Bombard 45) until a single Bombard at t142, and the
/// siege of Mistahi-Sipihk sat in Stage from t108 to t154 at "7.9 turns to
/// breach vs 5.2 endurance"; Metal Casting came at t142.
const SIEGE_UPGRADE_WALL_HP: i32 = 300;
use crate::game::{Game, Item};
use crate::name::Name;

impl AdvancedAi {
    /// `campus-unlock-before-the-luxury` moves this goal ahead of the
    /// Astrology (Prophet race) and luxury-connection arms. Live Emperor,
    /// 2026-10-18/19 (114 games): the research order ran Mining t7, Animal
    /// Husbandry t11, Astrology t20, Archery t20, Pottery t27, Sailing t29,
    /// Masonry t31, Irrigation t34 and Writing t34.5; the first Campus
    /// finished at a median t50 and the first Library at t62, while our
    /// Science stood at 8 against the best rival's 25 at t40 and 17 against
    /// 61 at t60, and we trailed by 10 technologies at t100 and 13 at t140.
    ///
    /// An expanding conquest economy needs campuses before optional branches
    /// consume its early research. Military commitments and urgent defenses
    /// retain their earlier slots in the research chooser.
    pub(super) fn domination_campus_unlock_goal(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        (self.active_victory_target(g) == Some(VictoryTarget::Domination)
            && g.player_city_ids(pid).len() >= 2
            && !g.players[pid].techs.contains(&crate::name!("writing")))
        .then_some("writing")
    }

    /// `campus-unlock-every-lane`: the Domination Campus unlock above, for
    /// every lane. Live King 2026-11-01/02, 28 games of the random-leader 6p
    /// Continents lane: Writing landed at a median t37 on Domination seats,
    /// which hold this goal, but t45 on Religion seats, t50 on adaptive seats
    /// and t69 on Culture seats (t31, t69, t75), which hold no Writing goal and
    /// reach it through bargains and the generic argmax behind Sailing,
    /// Irrigation, Masonry, Bronze Working, Shipbuilding and Horseback Riding.
    /// The first Campus finished at a median t64 (t38 to t98), and its turn
    /// correlates -0.59 with Science at t100; at Immortal our Science stood at
    /// 8.5 against the rival median's 29 at t40.
    ///
    /// The goal takes the Domination goal's slot in the research chooser:
    /// behind the military, barbarian, Astrology and luxury-connection
    /// contracts, ahead of bargains and the lane's own beeline. `None` with
    /// the gene off, before the second city, or once Writing is known.
    pub(super) fn every_lane_campus_unlock_goal(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        (self.campus_unlock_every_lane
            && g.player_city_ids(pid).len() >= 2
            && !g.players[pid].techs.contains(&crate::name!("writing")))
        .then_some("writing")
    }

    pub(super) fn domination_siege_research_goal(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<Name> {
        if !(self.domination_siege_research || self.domination_siege_research_2)
            || plan.strategy != GrandStrategy::Conquest
        {
            return None;
        }
        let city = g.cities.get(&plan.target_city?)?;
        if Some(city.owner) != plan.target_player
            || city.owner == pid
            || g.same_team(pid, city.owner)
            || !self.campaign_target_legal(g, pid, city.owner)
        {
            return None;
        }
        let walls = if self.battlefront_observation {
            let report = self.remembered_city(city.id)?;
            if report.owner != city.owner {
                return None;
            }
            report.wall_hp
        } else {
            city.wall_hp
        };
        if walls <= 0 {
            return None;
        }
        let land_siege = |kind: Name| {
            let spec = &g.rules.units[kind];
            spec.class == "military"
                && spec.siege
                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
        };
        let fielded = g
            .units
            .values()
            .any(|unit| unit.owner == pid && land_siege(unit.kind))
            || g.cities
                .values()
                .filter(|city| city.owner == pid)
                .any(|city| {
                    city.queue
                        .iter()
                        .any(|item| matches!(item, Item::Unit { unit } if land_siege(*unit)))
                });
        if fielded && !self.domination_siege_research_2 {
            return None;
        }
        let designs: Vec<_> = g
            .rules
            .units
            .iter()
            .filter(|(kind, spec)| {
                land_siege(**kind)
                    && spec.buildable
                    && g.player_unit_replacement(pid, **kind) == **kind
                    && spec
                        .unique_to
                        .as_deref()
                        .is_none_or(|civ| civ == g.players[pid].civ)
                    && spec
                        .obsolete_tech
                        .is_none_or(|tech| !g.players[pid].techs.contains(&tech))
            })
            .collect();
        // If the design is already unlocked, another technology does not fix
        // a production or strategic-resource shortage. Give those systems time
        // to field it instead of escalating the research goal every turn.
        let unlocked = |spec: &crate::rules::UnitSpec| {
            spec.tech
                .is_none_or(|tech| g.players[pid].techs.contains(&tech))
        };
        let cheapest = |techs: Vec<Name>| {
            techs.into_iter().min_by(|left, right| {
                Self::war_remaining_research_cost(g, pid, *left)
                    .total_cmp(&Self::war_remaining_research_cost(g, pid, *right))
                    .then_with(|| left.cmp(right))
            })
        };
        if !fielded && !designs.iter().any(|(_, spec)| unlocked(spec)) {
            return cheapest(designs.iter().filter_map(|(_, spec)| spec.tech).collect());
        }
        if !self.domination_siege_research_2
            || walls.max(g.city_max_wall_hp(city)) < SIEGE_UPGRADE_WALL_HP
        {
            return None;
        }
        // `domination-siege-research-2`: walls of the Medieval tier or better
        // against our best buildable gun. The next design only helps if the
        // empire can feed it, so one whose strategic resource we neither
        // stock nor own a deposit of (Artillery's Oil in live King games 23
        // and 26) is not a goal.
        let best = designs
            .iter()
            .filter(|(_, spec)| unlocked(spec))
            .map(|(_, spec)| spec.ranged_attack_strength())
            .fold(0.0_f64, f64::max);
        let has_supply = |resource: Name| {
            g.strategic_stockpile(pid, resource) > 0.0
                || g.player_city_ids(pid).into_iter().any(|cid| {
                    g.cities[&cid].owned_tiles.iter().any(|pos| {
                        g.map
                            .tiles
                            .get(pos)
                            .is_some_and(|tile| tile.resource == Some(resource))
                    })
                })
        };
        let fed = |spec: &crate::rules::UnitSpec| spec.requires_resource.is_none_or(has_supply);
        if let Some(tech) = cheapest(
            designs
                .iter()
                .filter(|(_, spec)| {
                    !unlocked(spec) && spec.ranged_attack_strength() > best && fed(spec)
                })
                .filter_map(|(_, spec)| spec.tech)
                .collect(),
        ) {
            return Some(tech);
        }
        // An unrevealed late strategic resource (Oil for Artillery / Rocket
        // Artillery before Refining) cannot show up on owned tiles or in the
        // stockpile, so `fed` alone deadlocks Bombard-era sieges against high
        // walls. Once Bombards or Industrial-era techs are in hand, research
        // the resource's reveal technology so the seat can check and field the
        // next siege tier.
        let ready_for_modern_reveal = best >= 55.0
            || g.players[pid]
                .techs
                .contains(&crate::name!("metal_casting"))
            || g.players[pid]
                .techs
                .contains(&crate::name!("industrialization"))
            || g.players[pid].techs.contains(&crate::name!("rifling"))
            || g.players[pid].techs.contains(&crate::name!("steel"));
        if !ready_for_modern_reveal {
            return None;
        }
        let best_fieldable = designs
            .iter()
            .filter(|(_, spec)| unlocked(spec) && fed(spec))
            .map(|(_, spec)| spec.ranged_attack_strength())
            .fold(0.0_f64, f64::max);
        cheapest(
            designs
                .iter()
                .filter(|(_, spec)| spec.ranged_attack_strength() > best_fieldable)
                .filter_map(|(_, spec)| {
                    let resource = spec.requires_resource?;
                    if g.resource_visible_to(pid, resource.as_str()) {
                        return None;
                    }
                    let reveal = g.rules.resources.get(resource.as_str())?.tech?;
                    (!g.players[pid].techs.contains(&reveal)).then_some(reveal)
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod campus_unlock_tests;
