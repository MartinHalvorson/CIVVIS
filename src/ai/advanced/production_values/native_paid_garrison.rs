//! Reuse a host-paid, substantially faster defender during a native capital siege.

use super::*;

#[allow(non_snake_case)]
#[inline(always)]
fn NATIVE_GARRISON_THREAT_RADIUS() -> i32 { crate::ai::knobs::i(1072, 3) }
#[allow(non_snake_case)]
#[inline(always)]
fn NATIVE_GARRISON_MAX_TURNS() -> f64 { crate::ai::knobs::f(1069, 5.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn NATIVE_GARRISON_MIN_TURNS_SAVED() -> f64 { crate::ai::knobs::f(1070, 2.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn NATIVE_GARRISON_POWER_GAP() -> f64 { crate::ai::knobs::f(1071, 10.0) }

fn land_defender(spec: &crate::rules::UnitSpec) -> bool {
    spec.class == "military"
        && !spec.siege
        && spec.promotion_class != "recon"
        && matches!(spec.domain.as_deref(), None | Some("land"))
}

impl AdvancedAi {
    /// The ordinary governor may already have displaced a paid defender in
    /// its planning clone. In the native Qaraqorum t150 replay, that temporary
    /// Spy made the siege rescue start a nine-turn Cuirassier instead of
    /// returning to the legal, five-turn Pike and Shot with 43 production paid.
    /// Use the fresh host menu, not the intervening simulated queue's bank.
    /// This does not assume either recruit arrives before the city can fall.
    pub(super) fn native_paid_capital_garrison(
        g: &Game,
        pid: usize,
        cid: u32,
        fallback: &Item,
    ) -> Option<Item> {
        let Item::Unit { unit } = fallback else {
            return None;
        };
        let incumbent = &g.rules.units[unit];
        if !land_defender(incumbent)
            || g.difficulty != "deity"
            || g.map_script != crate::setup::MapScript::Pangaea
            || !super::super::battle_planner::DangerField::native_duel_city_trade(g, pid)
            || !g.is_at_war(pid, 1)
        {
            return None;
        }
        let city = &g.cities[&cid];
        if city.owner != pid
            || city.original_owner != pid
            || !city.is_capital
            || city.hp <= 0
            || city.hp >= CITY_MAX_HP()
        {
            return None;
        }
        let fallback_turns = g.host_production_turns(cid, fallback)?;
        let saved = g.host_saved_work.get(&cid)?;
        let menu = g.host_buildable.get(&cid)?;
        if !fallback_turns.is_finite() || fallback_turns < 1.0 + NATIVE_GARRISON_MIN_TURNS_SAVED() {
            return None;
        }
        if !Self::capital_watch_seen(g, pid, city.pos, NATIVE_GARRISON_THREAT_RADIUS()).any(|unit| {
            unit.owner == 1
                && unit.hp > 0
                && g.host_observed.contains(&unit.pos)
                && !g.is_embarked(unit)
                && land_defender(&g.rules.units[unit.kind])
                && g.rules.units[unit.kind].is_melee_capable()
        }) {
            return None;
        }
        let fallback_power = incumbent.strength.max(incumbent.ranged_attack_strength());
        saved
            .iter()
            .filter_map(|(key, &paid)| {
                let unit = Name::new(key.strip_prefix("unit:")?);
                let spec = g.rules.units.get(unit)?;
                if !land_defender(spec)
                    || !spec.is_melee_capable()
                    || spec.strength + NATIVE_GARRISON_POWER_GAP() < fallback_power
                {
                    return None;
                }
                let entry = menu.get(key)?;
                let cost = entry.cost.filter(|cost| cost.is_finite() && *cost > 0.0)?;
                let turns = entry.turns?;
                let item = Item::Unit { unit };
                (paid.is_finite()
                    && paid >= cost * 0.25
                    && (1.0..=NATIVE_GARRISON_MAX_TURNS()).contains(&turns)
                    && turns + NATIVE_GARRISON_MIN_TURNS_SAVED() <= fallback_turns
                    && g.can_produce(pid, cid, &item))
                .then_some((turns, spec.strength, unit, item))
            })
            .min_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then_with(|| b.1.total_cmp(&a.1))
                    .then_with(|| a.2.cmp(&b.2))
            })
            .map(|(_, _, _, item)| item)
    }
}

#[cfg(test)]
mod tests;
