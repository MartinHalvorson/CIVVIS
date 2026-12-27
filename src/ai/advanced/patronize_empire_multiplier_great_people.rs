//! `patronize-empire-multiplier-great-people`: properly price permanent
//! empire-wide multiplier Great People (such as Hypatia, Isaac Newton, Albert
//! Einstein, James Watt, Leonardo da Vinci, Marco Polo, Zhang Qian, Adam
//! Smith, Mary Leakey, Carl Sagan, Stephanie Kwolek, Wernher von Braun, Sergei
//! Korolev) in `advanced_great_people`, and relax the patronage closeness gate
//! to snipe them above normal Gold/Faith reserves before rivals claim them.
//!
//! **Why (`src/ai/advanced.rs:15701` + `data/great_people.json`).**
//! - `advanced_great_people` currently computes
//!   `let effect_value = person.effects.values().sum::<f64>() * 12.0;`.
//! - Because raw one-shot Gold (`gold: 60` on Marcus Licinius Crassus -> 720)
//!   is summed on the same scale as permanent empire-wide building bonuses
//!   (`libraries_science: 1` on Hypatia -> 24; `universities_science: 2` on
//!   Isaac Newton -> 48; `research_labs_science: 4` on Albert Einstein -> 60;
//!   `factories_production: 2` on James Watt -> 24; `trade_capacity: 1` on
//!   Marco Polo / Zhang Qian -> 36; `workshops_culture: 3` on Leonardo da
//!   Vinci -> 48), a 60-Gold Great Merchant outscores Isaac Newton by 15x and
//!   Hypatia or James Watt by 30x!
//! - Furthermore, `patronage_close_limit` only allows patronage when already
//!   ~70-85% of the way to the Great Person, so empires holding surplus Gold
//!   or Faith never snipe game-defining permanent empire multipliers before
//!   rivals recruit them.
//!
//! **What the gene does (100% data-driven on `person.effects`, no hardcoded
//! names).**
//! 1. Replaces the raw sum with structured valuation of `person.effects`
//!    weighted by empire size (`cities`) and victory lane:
//!    - Permanent building multipliers (`libraries_science`,
//!      `universities_science`, `research_labs_science`, `factories_production`,
//!      `workshops_culture`, `holy_site_science`, etc.): scaled by
//!      `cities.clamp(3, 12)`.
//!    - Permanent empire slots/capacity (`trade_capacity`,
//!      `economic_policy_slots`, `wildcard_policy_slots`, `governor_titles`).
//!    - Victory-closing payloads (`space_race_production`,
//!      `space_race_production_pct` on Science; `artifact_tourism_pct`,
//!      `trade_route_tourism_pct`, `wonder_tourism_pct` on Culture).
//!    - Dampens one-shot `gold` (`* 0.5`) so small lump sums never dwarf
//!      permanent empire multipliers.
//! 2. When the offered Great Person carries a high-impact permanent empire
//!    multiplier (or lane-closing space/tourism multiplier), relaxes the
//!    closeness limit to `0.65` for Gold (and `1.0` for Faith), keeping full
//!    operating Gold and Faith reserves untouched.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Relaxed Gold patronage closeness threshold (up to 65% missing points) for
/// permanent empire-wide multiplier Great People above full Gold reserve.
const EMPIRE_MULTIPLIER_GOLD_CLOSE_LIMIT: f64 = 0.65;

impl AdvancedAi {
    /// Structured patronage valuation of `person.effects` and whether the
    /// person is a permanent empire-multiplier / victory-closing Great Person
    /// worth relaxing the patronage closeness gate for.
    pub(super) fn empire_multiplier_great_person_score(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        person: &crate::rules::GreatPersonSpec,
    ) -> (f64, bool) {
        let cities = (g.player_city_ids(pid).len() as f64).clamp(3.0, 12.0);
        let is_science = strategy == GrandStrategy::Science
            || self.active_victory_target(g) == Some(VictoryTarget::Science);
        let is_culture = strategy == GrandStrategy::Culture
            || self.active_victory_target(g) == Some(VictoryTarget::Culture);

        let mut score = 0.0;
        let mut is_s_tier = false;

        for (key, &val) in &person.effects {
            if val <= 0.0 {
                continue;
            }
            match key.as_str() {
                "libraries_science" | "universities_science" | "research_labs_science" => {
                    let mult = if is_science { 65.0 } else { 40.0 };
                    score += val * cities * mult;
                    is_s_tier = true;
                }
                "factories_production" | "workshops_culture" => {
                    score += val * cities * 45.0;
                    is_s_tier = true;
                }
                "trade_capacity" => {
                    score += val * 520.0;
                    is_s_tier = true;
                }
                "economic_policy_slots" | "wildcard_policy_slots" => {
                    score += val * 750.0;
                    is_s_tier = true;
                }
                "governor_titles" => {
                    score += val * 420.0;
                    is_s_tier = true;
                }
                "space_race_production" => {
                    let mult = if is_science { 0.45 } else { 0.05 };
                    score += val * mult;
                    if is_science {
                        is_s_tier = true;
                    }
                }
                "space_race_production_pct" => {
                    let mult = if is_science { 9.0 } else { 1.0 };
                    score += val * mult;
                    if is_science {
                        is_s_tier = true;
                    }
                }
                "artifact_tourism_pct" | "trade_route_tourism_pct" | "wonder_tourism_pct" => {
                    let mult = if is_culture { 4.5 } else { 0.5 };
                    score += val * mult;
                    if is_culture {
                        is_s_tier = true;
                    }
                }
                "free_library" | "free_university" | "free_factory" | "free_workshop"
                | "free_market" | "free_bank" | "free_trader" => {
                    score += val * 160.0;
                }
                "wonder_production" => {
                    score += (val * 1.2).min(420.0);
                }
                "gold" => {
                    // Dampen one-shot lump Gold so Crassus (60 Gold) never
                    // dwarfs Hypatia/Newton/Einstein/Watt/Marco Polo.
                    score += (val * 0.5).min(300.0);
                }
                _ => {
                    score += (val * 12.0).min(180.0);
                }
            }
        }
        (score, is_s_tier)
    }

    /// Relaxed closeness limit (`close_fraction <= limit`) for a given
    /// `currency` when `patronize-empire-multiplier-great-people` is enabled
    /// and the offered Great Person is an S-tier permanent empire multiplier.
    pub(super) fn empire_multiplier_patronage_limit(
        &self,
        is_s_tier: bool,
        currency: &str,
        base_limit: f64,
    ) -> f64 {
        if !self.patronize_empire_multiplier_great_people || !is_s_tier {
            return base_limit;
        }
        match currency {
            "faith" => 1.0,
            "gold" => base_limit.max(EMPIRE_MULTIPLIER_GOLD_CLOSE_LIMIT),
            _ => base_limit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn six_city_board() -> Game {
        let mut g = Game::new_full(2, 40, 24, 64_501, 250, 0, false);
        for x in [6, 10, 14, 18, 22, 26] {
            g.found_city_for(0, crate::hex::offset_to_axial(x, 8), None);
        }
        g.found_city_for(1, crate::hex::offset_to_axial(34, 18), None);
        g.board_written();
        g
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().patronize_empire_multiplier_great_people);
        assert!(!AdvancedAi::legacy().patronize_empire_multiplier_great_people);
        let mut ai = AdvancedAi::new();
        ai.enable_patronize_empire_multiplier_great_people();
        assert!(ai.patronize_empire_multiplier_great_people);
        ai.disable_patronize_empire_multiplier_great_people();
        assert!(!ai.patronize_empire_multiplier_great_people);
    }

    /// Permanent empire multipliers (Newton, Einstein, Hypatia, Watt, Marco
    /// Polo) outscore one-shot Crassus and qualify for relaxed patronage limits.
    #[test]
    fn permanent_multipliers_outscore_lump_gold_and_relax_patronage_limit() {
        let g = six_city_board();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_patronize_empire_multiplier_great_people();

        let crassus = &g.rules.great_people["marcus_licinius_crassus"];
        let hypatia = &g.rules.great_people["hypatia"];
        let newton = &g.rules.great_people["isaac_newton"];
        let watt = &g.rules.great_people["james_watt"];
        let polo = &g.rules.great_people["marco_polo"];

        let (c_score, c_tier) =
            ai.empire_multiplier_great_person_score(&g, 0, GrandStrategy::Science, crassus);
        let (h_score, h_tier) =
            ai.empire_multiplier_great_person_score(&g, 0, GrandStrategy::Science, hypatia);
        let (n_score, n_tier) =
            ai.empire_multiplier_great_person_score(&g, 0, GrandStrategy::Science, newton);
        let (w_score, w_tier) =
            ai.empire_multiplier_great_person_score(&g, 0, GrandStrategy::Science, watt);
        let (p_score, p_tier) =
            ai.empire_multiplier_great_person_score(&g, 0, GrandStrategy::Science, polo);

        assert!(!c_tier, "Crassus is not an empire multiplier");
        assert!(h_tier && n_tier && w_tier && p_tier);
        assert!(
            h_score > c_score * 5.0,
            "Hypatia ({h_score}) >> Crassus ({c_score})"
        );
        assert!(
            n_score > h_score,
            "Newton ({n_score}) > Hypatia ({h_score})"
        );
        assert!(
            w_score > c_score * 5.0,
            "Watt ({w_score}) >> Crassus ({c_score})"
        );
        assert!(
            p_score > c_score * 5.0,
            "Marco Polo ({p_score}) >> Crassus ({c_score})"
        );

        assert!(
            ai.empire_multiplier_patronage_limit(true, "gold", 0.25) >= 0.65,
            "S-tier relaxes Gold patronage close limit to 0.65"
        );
        assert_eq!(
            ai.empire_multiplier_patronage_limit(true, "faith", 0.25),
            1.0,
            "S-tier relaxes Faith patronage close limit to 1.0"
        );
        assert_eq!(
            ai.empire_multiplier_patronage_limit(false, "gold", 0.25),
            0.25,
            "ordinary Great People keep baseline closeness limit"
        );
    }
}
