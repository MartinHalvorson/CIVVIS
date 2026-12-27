//! `siege-auras-bring-balloons-drones-and-convoys`: bring modern siege support
//! auras into active wars and conquests, and link them to the right escorts:
//!
//! 1. **Range spotters (`drone` / `observation_balloon`):** when the empire
//!    fields at least one siege gun (`promotion_class == "siege"`) and holds
//!    zero range spotters (built or queued), claim one in a safe city within
//!    10 turns. Adds `+1` siege range (Range 3 bombardment outside city-strike
//!    retaliation) and `+5` Bombard Combat Strength (`drone`).
//! 2. **Field healers & logistics (`supply_convoy` / `medic`):** when at war
//!    with a major or in `GrandStrategy::Conquest` with `>= 4` land military
//!    units and zero healers (built or queued), claim one in a safe city.
//!    Adds `+20 HP/turn` adjacent healing and `+1` Movement (`supply_convoy`,
//!    letting Artillery move 1 flat tile and fire the same turn!).
//! 3. **Role-aware escort linking:** pair `observation_balloon`/`drone` with a
//!    siege gun rather than a melee unit (unlinking a non-siege peer when a
//!    siege gun stands on the same tile), and keep `medic`/`supply_convoy` off
//!    Recon escorts.

use super::*;

/// Maximum turns to claim a siege support unit in a safe city.
const SIEGE_AURA_MAX_TURNS: f64 = 10.0;
/// Turns after an attack during which a city keeps its queue for defense.
const SIEGE_AURA_ATTACK_MEMORY: u32 = 4;

impl AdvancedAi {
    /// Whether `unit` provides a siege range aura (`observation_balloon` or `drone`).
    pub(super) fn is_siege_spotter_support(g: &Game, kind: Name) -> bool {
        g.rules.units.get(&kind).is_some_and(|spec| {
            spec.effects
                .get("adjacent_siege_range")
                .is_some_and(|&v| v > 0.0)
        })
    }

    /// Whether `unit` provides a field healing aura (`medic` or `supply_convoy`).
    pub(super) fn is_field_healer_support(g: &Game, kind: Name) -> bool {
        g.rules
            .units
            .get(&kind)
            .is_some_and(|spec| spec.effects.get("adjacent_heal").is_some_and(|&v| v > 0.0))
    }

    /// Escort preference key for linking support unit `equipment` to candidate
    /// military unit `escort` in `advanced.rs`. Bit-identical to stock ordering
    /// when the gene is off or frozen.
    pub(super) fn siege_aura_escort_key(
        &self,
        g: &Game,
        equipment: &crate::game::Unit,
        escort: &crate::game::Unit,
    ) -> (u8, i64, bool, i64, std::cmp::Reverse<u32>) {
        let escort_spec = &g.rules.units[escort.kind];
        let base_strength = g.unit_strength(escort, true) as i64;
        if !self.siege_auras_bring_balloons_drones_and_convoys || !self.plays_planning_rules() {
            return (
                0,
                0,
                !escort_spec.has_ranged_attack(),
                base_strength,
                std::cmp::Reverse(escort.id),
            );
        }
        if Self::is_siege_spotter_support(g, equipment.kind) {
            let is_siege = u8::from(escort_spec.bombard_strength > 0.0);
            return (
                is_siege,
                escort_spec.bombard_strength as i64,
                !escort_spec.has_ranged_attack(),
                base_strength,
                std::cmp::Reverse(escort.id),
            );
        }
        if Self::is_field_healer_support(g, equipment.kind) {
            let frontline = u8::from(escort_spec.promotion_class != "recon");
            let siege_or_assault = i64::from(
                escort_spec.bombard_strength > 0.0
                    || matches!(
                        escort_spec.promotion_class.as_str(),
                        "melee" | "heavy_cavalry" | "anti_cavalry"
                    ),
            );
            return (
                frontline,
                siege_or_assault,
                !escort_spec.has_ranged_attack(),
                base_strength,
                std::cmp::Reverse(escort.id),
            );
        }
        (
            0,
            0,
            !escort_spec.has_ranged_attack(),
            base_strength,
            std::cmp::Reverse(escort.id),
        )
    }

    /// If a range spotter (`observation_balloon` / `drone`) is currently linked
    /// to a non-siege escort while an unlinked siege gun stands on the same
    /// hex, unlink the non-siege peer so the spotter immediately links to the
    /// siege gun. Returns `true` if unlinked.
    pub(super) fn release_non_siege_spotter_escort(
        &self,
        g: &mut Game,
        pid: usize,
        spotter: u32,
        peer: u32,
    ) -> bool {
        if !self.siege_auras_bring_balloons_drones_and_convoys || !self.plays_planning_rules() {
            return false;
        }
        let kind = g.units[&spotter].kind;
        if !Self::is_siege_spotter_support(g, kind) {
            return false;
        }
        if g.units
            .get(&peer)
            .is_some_and(|u| g.rules.units[u.kind].bombard_strength > 0.0)
        {
            return false;
        }
        let pos = g.units[&spotter].pos;
        let has_unlinked_siege = g.unit_ids_at(pos).iter().any(|uid| {
            let u = &g.units[uid];
            u.owner == pid && u.linked_to.is_none() && g.rules.units[u.kind].bombard_strength > 0.0
        });
        if !has_unlinked_siege {
            return false;
        }
        g.apply(pid, &Action::UnlinkUnits { unit: spotter }).is_ok()
    }

    fn siege_aura_spares_head(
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
            || self.every_pad_holds_city(g, pid, cid)
            || self.diplo_competition_holds(g, pid, cid, plan, head)
        {
            return true;
        }
        match head {
            Item::Repair { .. }
            | Item::Wonder { .. }
            | Item::Project { .. }
            | Item::Product { .. } => true,
            Item::District { district, .. } => {
                matches!(
                    g.district_family(*district).as_str(),
                    "spaceport" | "aerodrome" | "encampment"
                )
            }
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                let spec = &g.rules.units[unit];
                spec.class == "military"
                    || *unit == "settler"
                    || *unit == "builder"
                    || *unit == "trader"
                    || Self::is_siege_spotter_support(g, *unit)
                    || Self::is_field_healer_support(g, *unit)
            }
            Item::Building { building } => {
                let family = g.rules.buildings[building].replaces.unwrap_or(*building);
                matches!(
                    family.as_str(),
                    "walls"
                        | "medieval_walls"
                        | "renaissance_walls"
                        | "flood_barrier"
                        | "factory"
                        | "coal_power_plant"
                        | "oil_power_plant"
                        | "nuclear_power_plant"
                )
            }
        }
    }

    /// Claim one range spotter (`drone` / `observation_balloon`) when fielding
    /// siege guns, or one field healer (`supply_convoy` / `medic`) during major
    /// wars / Conquest, in the fastest safe city.
    pub(super) fn claim_siege_aura_supports(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.siege_auras_bring_balloons_drones_and_convoys || !self.plays_planning_rules() {
            return;
        }
        let at_major_war = g
            .players
            .iter()
            .any(|p| p.id != pid && p.alive && p.is_major() && g.is_at_war(pid, p.id));
        let active_campaign = at_major_war
            || plan.strategy == GrandStrategy::Conquest
            || plan.target_player.is_some();
        if !active_campaign {
            return;
        }

        let mut siege_guns = 0usize;
        let mut land_military = 0usize;
        let mut has_spotter = false;
        let mut has_healer = false;
        for uid in g.player_unit_ids(pid) {
            let u = &g.units[&uid];
            let spec = &g.rules.units[u.kind];
            if spec.bombard_strength > 0.0 {
                siege_guns += 1;
            }
            if spec.class == "military" && !matches!(spec.domain.as_deref(), Some("sea" | "air")) {
                land_military += 1;
            }
            if Self::is_siege_spotter_support(g, u.kind) {
                has_spotter = true;
            }
            if Self::is_field_healer_support(g, u.kind) {
                has_healer = true;
            }
        }
        for cid in g.player_city_ids(pid) {
            for item in &g.cities[&cid].queue {
                if let Item::Unit { unit } = item {
                    if Self::is_siege_spotter_support(g, *unit) {
                        has_spotter = true;
                    }
                    if Self::is_field_healer_support(g, *unit) {
                        has_healer = true;
                    }
                }
            }
        }

        let want_lists: &[&[&str]] = if siege_guns > 0 && !has_spotter {
            &[&["drone", "observation_balloon"]]
        } else if land_military >= 4
            && (at_major_war || plan.strategy == GrandStrategy::Conquest)
            && !has_healer
        {
            &[&["supply_convoy", "medic"]]
        } else {
            return;
        };

        let limit = g.game_speed.scale(SIEGE_AURA_MAX_TURNS);
        let safe_cities: Vec<u32> =
            g.player_city_ids(pid)
                .into_iter()
                .filter(|&cid| {
                    let city = &g.cities[&cid];
                    plan.threatened_city != Some(cid)
                        && !self.hint_city_in_reach_of_war(g, pid, cid)
                        && (city.last_attacked == 0
                            || g.turn.saturating_sub(city.last_attacked) > SIEGE_AURA_ATTACK_MEMORY)
                        && city.queue.first().is_none_or(|head| {
                            !self.siege_aura_spares_head(g, pid, cid, plan, head)
                        })
                })
                .collect();

        for candidates in want_lists {
            for &unit_name in *candidates {
                let item = Item::Unit {
                    unit: Name::new(unit_name),
                };
                let best = safe_cities
                    .iter()
                    .copied()
                    .filter(|&cid| g.can_produce(pid, cid, &item))
                    .filter_map(|cid| {
                        let turns = self.production_build_turns(g, pid, cid, &item);
                        (turns <= limit).then_some((turns, cid))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                if let Some((_, cid)) = best {
                    if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                        think!(
                            self.journal(),
                            Military,
                            Decision,
                            "Claiming {} in {} to support the siege column",
                            unit_name,
                            g.cities[&cid].name;
                            "siege-auras-bring-balloons-drones-and-convoys"
                        );
                        return;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
