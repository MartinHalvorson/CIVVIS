//! `research-prices-tree-effects`: price non-improvement empire effects from
//! `TechSpec::effects` and `TechSpec::governor_title` in `tech_value` and
//! `civic_value`.
//!
//! Shipped `tech_value` and `civic_value` (`src/ai/advanced/research.rs`) give
//! zero credit to:
//! - `spec.governor_title` (14 Civics award a free Governor Title each!)
//! - `urban_defenses` (Steel: instant 400-HP walls and ranged city strikes in
//!   every city lacking Renaissance Walls)
//! - `diplomatic_visibility` (Printing: permanent `+3` Combat Strength in all
//!   battles empire-wide)
//! - `corps_fleets` (Nationalism `+10` CS) and `armies_armadas` (Mobilization
//!   `+17` CS) and `flanking_support` (Military Tradition `+2` CS flanking)
//! - `writing_tourism_pct`, `improvement_culture_tourism`, `national_parks`,
//!   `wall_tourism` (Printing, Flight, Conservation tourism multipliers)
//! - `trade_route_capacity` (Foreign Trade `+1` Trade Route)
//! - `diplomatic_favor_per_completion` (Future Civic `+50` Diplomatic Favor)

use super::*;

impl AdvancedAi {
    /// Additional `tech_value` / `civic_value` credit from global node effects
    /// and Governor Title grants on `spec`. Zero when OFF or on frozen/legacy
    /// chairs.
    pub(super) fn research_tree_effects_bonus(
        &self,
        g: &Game,
        pid: usize,
        spec: &crate::rules::TechSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.research_prices_tree_effects || !self.plays_planning_rules() {
            return 0.0;
        }
        let mut bonus = 0.0;
        let eff = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);
        let at_major_war = g.at_war_with_a_major(pid);
        let war_posture =
            at_major_war || matches!(strategy, GrandStrategy::Conquest | GrandStrategy::Recovery);
        let culture_aim = strategy == GrandStrategy::Culture
            || self.active_victory_target(g) == Some(VictoryTarget::Culture);

        // 1. Free Governor Titles (14 Civics + Future Civic repeatable).
        let titles_awarded = spec.governor_title as f64 + eff("governor_titles_per_completion");
        if titles_awarded > 0.0 {
            let titles_held = g.governor_titles(pid);
            let per_title = if titles_held < 6 { 110.0 } else { 70.0 };
            bonus += titles_awarded * per_title;
        }

        // 2. Urban Defenses (Steel): free 400-HP defenses for every city
        // lacking Renaissance Walls.
        if eff("urban_defenses") > 0.0 {
            let unwalled =
                g.cities
                    .values()
                    .filter(|c| {
                        c.owner == pid
                            && !c.buildings.iter().any(|b| {
                                g.building_is_family(*b, crate::name!("renaissance_walls"))
                            })
                    })
                    .count();
            if unwalled > 0 {
                let per_city = if war_posture { 34.0 } else { 22.0 };
                bonus += (unwalled as f64 * per_city).min(210.0);
            }
        }

        // 3. Permanent combat multipliers (Printing +3 CS, Nationalism Corps,
        // Mobilization Armies, Military Tradition flanking).
        if eff("diplomatic_visibility") > 0.0 {
            bonus += if war_posture { 125.0 } else { 70.0 };
        }
        if eff("flanking_support") > 0.0 {
            bonus += if war_posture { 75.0 } else { 40.0 };
        }
        if eff("corps_fleets") > 0.0 || eff("armies_armadas") > 0.0 {
            let military = g.units.with_owner_ids(pid, |uids| {
                uids.iter()
                    .filter(|&&uid| g.rules.units[g.units[&uid].kind].class == "military")
                    .count()
            });
            if military >= 4 {
                bonus += if war_posture { 180.0 } else { 95.0 };
            }
        }

        // 4. Trade route capacity unlock (Foreign Trade).
        if eff("trade_route_capacity") > 0.0 {
            bonus += eff("trade_route_capacity") * 55.0;
        }

        // 5. Tourism multipliers (Printing, Flight, Conservation).
        if culture_aim
            && (eff("writing_tourism_pct") > 0.0
                || eff("improvement_culture_tourism") > 0.0
                || eff("national_parks") > 0.0
                || eff("wall_tourism") > 0.0)
        {
            bonus += 135.0;
        }

        // 6. Repeatable Diplomatic Favor grant (Future Civic).
        if g.victory_conditions.diplomatic && eff("diplomatic_favor_per_completion") > 0.0 {
            bonus += 120.0;
        }

        bonus
    }
}

#[cfg(test)]
mod tests;
