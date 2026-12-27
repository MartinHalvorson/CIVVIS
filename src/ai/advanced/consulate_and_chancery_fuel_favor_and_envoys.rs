//! `consulate-and-chancery-fuel-favor-and-envoys`: claim `consulate` and
//! `chancery` in the city holding our Diplomatic Quarter so every lane turns
//! that already-built district into City-State Envoys (`+2`/`+3` Influence
//! Points/turn), `-1` enemy Spy level on core districts, and `+50` Science per
//! captured/killed Spy.
//!
//! Live Series 3 and Deity benches show that most seats already build a
//! Diplomatic Quarter by the midgame, yet `production_first` values Influence
//! Points and Spy defense at zero and later routine builds bury both tier
//! buildings indefinitely. This opt-in gene adds one bounded claim on the
//! Diplomatic Quarter city when safe, without displacing repairs, defenses,
//! Spaceports, Wonders, Settlers, core specialty districts, or held queues.

use super::*;

/// Maximum turns we will spend claiming a Diplomatic Quarter tier building.
const DIPLO_BUILDING_MAX_TURNS: f64 = 14.0;
/// Turns after an attack during which the city keeps its queue for defense.
const DIPLO_BUILDING_ATTACK_MEMORY: u32 = 4;

impl AdvancedAi {
    /// Whether the current queue head in `cid` should be spared by the
    /// Diplomatic Quarter tier-building claim.
    fn diplo_quarter_building_spares_head(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        head: &Item,
    ) -> bool {
        if self.near_done_head_holds(g, pid, cid, plan, head)
            || self.capital_door_defender_holds(g, pid, cid, head)
            || self.post_peace_defender_holds(g, pid, head)
            || self.factory_claim_holds(g, pid, cid, plan, head)
            || self.producer_zone_claim_holds(g, pid, cid, plan, head)
            || self.every_pad_holds_city(g, pid, cid)
            || self.diplo_competition_holds(g, pid, cid, plan, head)
        {
            return true;
        }
        match head {
            Item::Repair { .. }
            | Item::Wonder { .. }
            | Item::Project { .. }
            | Item::Product { .. }
            | Item::District { .. }
            | Item::Unit { .. }
            | Item::Formation { .. } => true,
            Item::Building { building } => {
                let spec = &g.rules.buildings[building];
                let family = spec.replaces.unwrap_or(*building);
                matches!(
                    family.as_str(),
                    "walls"
                        | "medieval_walls"
                        | "renaissance_walls"
                        | "flood_barrier"
                        | "library"
                        | "university"
                        | "research_lab"
                        | "workshop"
                        | "factory"
                        | "coal_power_plant"
                        | "oil_power_plant"
                        | "nuclear_power_plant"
                        | "market"
                        | "bank"
                        | "stock_exchange"
                        | "lighthouse"
                        | "shipyard"
                        | "seaport"
                        | "amphitheater"
                        | "art_museum"
                        | "archaeological_museum"
                        | "broadcast_center"
                        | "shrine"
                        | "temple"
                        | "ancestral_hall"
                        | "audience_chamber"
                        | "warlords_throne"
                        | "foreign_ministry"
                        | "grand_masters_chapel"
                        | "intelligence_agency"
                        | "queens_bibliotheque"
                        | "royal_society"
                        | "national_history_museum"
                        | "war_department"
                        | "consulate"
                        | "chancery"
                )
            }
        }
    }

    /// Claim `consulate` or `chancery` in the city that holds our Diplomatic
    /// Quarter when the city is safe and its queue head is idle or routine.
    pub(super) fn claim_diplomatic_quarter_buildings(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.consulate_and_chancery_fuel_favor_and_envoys || !self.plays_planning_rules() {
            return;
        }
        if matches!(plan.strategy, GrandStrategy::Recovery) {
            return;
        }
        let has_world_targets = g
            .players
            .iter()
            .any(|p| p.alive && (p.is_city_state() || (p.id != pid && p.is_major())));
        if !has_world_targets {
            return;
        }
        let dq = crate::name!("diplomatic_quarter");
        let Some(cid) = g
            .player_city_ids(pid)
            .into_iter()
            .find(|&cid| g.city_has_district_family(&g.cities[&cid], dq))
        else {
            return;
        };
        let city = &g.cities[&cid];
        if plan.threatened_city == Some(cid)
            || self.hint_city_in_reach_of_war(g, pid, cid)
            || (city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= DIPLO_BUILDING_ATTACK_MEMORY)
        {
            return;
        }
        if let Some(head) = city.queue.first() {
            if self.diplo_quarter_building_spares_head(g, pid, cid, plan, head) {
                return;
            }
        }
        let limit = g.game_speed.scale(DIPLO_BUILDING_MAX_TURNS);
        for name in ["consulate", "chancery"] {
            let item = Item::Building {
                building: Name::new(name),
            };
            if !g.can_produce(pid, cid, &item) {
                continue;
            }
            if self.production_build_turns(g, pid, cid, &item) > limit {
                continue;
            }
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_ok()
            {
                think!(
                    self.journal(),
                    Economy,
                    Decision,
                    "Claiming {} in Diplomatic Quarter city {}",
                    name,
                    g.cities[&cid].name;
                    "consulate-and-chancery-fuel-favor-and-envoys"
                );
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
