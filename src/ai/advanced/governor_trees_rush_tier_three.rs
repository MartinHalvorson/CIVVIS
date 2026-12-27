//! `governor-trees-rush-tier-three`: advance each Governor along its shortest
//! Civ VI OR-prerequisite branch to its Tier-3 spike instead of buying parallel
//! Tier-1/Tier-2 forks first.
//!
//! **Why.** In Civ VI (`Game::available_governor_promotions`), Tier-2 and Tier-3
//! Governor promotions unlock as soon as **any** listed prerequisite is held.
//! The default static priority tables in `policies.rs` buy both Tier-1 forks
//! (and both Tier-2 forks on Amani and Magnus) before taking the Tier-3 spike:
//!
//! - **Amani** spends 4 titles (`emissary`, `affluence`, `local_informants`,
//!   `foreign_investor`) before `puppeteer` (2x Envoys in that City-State) when
//!   only 2 prerequisites (`affluence` -> `foreign_investor`, or `emissary` ->
//!   `local_informants`) are needed.
//! - **Moksha** spends 3 titles (`grand_inquisitor`, `laying_on_of_hands`,
//!   `citadel_of_god`) before `patron_saint` (+1 Apostle promotion) or
//!   `divine_architect` (Faith-buy districts) when only 2 are needed.
//! - **Reyna** spends 3 titles (`harbormaster`, `forestry_management`,
//!   `tax_collector`) before `contractor` (Gold-buy districts/Spaceports) when
//!   only 2 are needed.
//! - **Magnus** spends 4 titles (`provision`, `surplus_logistics`,
//!   `black_marketeer`, `industrialist`) before `vertical_integration` (stack
//!   all regional Industrial Zones) when only 2 are needed.
//! - **Victor** spends 2 titles (`garrison_commander`, `defense_logistics`)
//!   before `embrasure` (+1 City Ranged Strike and free unit promotion) when
//!   only 1 is needed.
//!
//! **What the gene does.** When enabled on a planning controller, reorders
//! `preferred_governor_promotion` for Amani, Moksha, Reyna, Magnus, and Victor
//! so each takes its shortest 2- or 3-title branch to Tier-3 (or `embrasure`
//! for Victor), while keeping Pingala's `+1/pop` `researcher` + `connoisseur`
//! pair intact and preserving any branch already started on a live board.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

impl AdvancedAi {
    /// Shortest-path Tier-3 promotion order for Amani, Moksha, Reyna, Magnus,
    /// and Victor. Returns `None` when the gene is off or for other governors.
    pub(super) fn governor_tier_three_priority(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        governor: &str,
    ) -> Option<&'static [&'static str]> {
        if !self.governor_trees_rush_tier_three || !self.plays_planning_rules() {
            return None;
        }
        let held = g
            .players
            .get(pid)
            .and_then(|p| p.governor_roster.get(governor))
            .map(|state| &state.promotions);
        let has = |promo: &str| held.is_some_and(|set| set.iter().any(|p| p.as_str() == promo));

        let order: &'static [&'static str] = match governor {
            "amani" => {
                if (has("emissary") || has("local_informants"))
                    && !has("affluence")
                    && !has("foreign_investor")
                {
                    &[
                        "puppeteer",
                        "local_informants",
                        "emissary",
                        "foreign_investor",
                        "affluence",
                        "prestige",
                        "promoter",
                    ]
                } else {
                    &[
                        "puppeteer",
                        "foreign_investor",
                        "affluence",
                        "local_informants",
                        "emissary",
                        "prestige",
                        "promoter",
                    ]
                }
            }
            "moksha" => {
                let non_religion = strategy != GrandStrategy::Religion
                    && self.active_victory_target(g) != Some(VictoryTarget::Religion);
                if non_religion {
                    &[
                        "divine_architect",
                        "citadel_of_god",
                        "patron_saint",
                        "grand_inquisitor",
                        "laying_on_of_hands",
                    ]
                } else {
                    &[
                        "patron_saint",
                        "citadel_of_god",
                        "divine_architect",
                        "grand_inquisitor",
                        "laying_on_of_hands",
                    ]
                }
            }
            "reyna" => &[
                "contractor",
                "tax_collector",
                "harbormaster",
                "forestry_management",
                "renewable_subsidizer",
                "curator",
                "foreign_exchange",
            ],
            "magnus" => {
                if has("surplus_logistics") && !has("black_marketeer") {
                    &[
                        "vertical_integration",
                        "industrialist",
                        "provision",
                        "black_marketeer",
                        "surplus_logistics",
                    ]
                } else {
                    &[
                        "vertical_integration",
                        "black_marketeer",
                        "provision",
                        "industrialist",
                        "surplus_logistics",
                    ]
                }
            }
            "victor" => &[
                "embrasure",
                "garrison_commander",
                "defense_logistics",
                "security_expert",
                "air_defense_initiative",
                "arms_race_proponent",
            ],
            _ => return None,
        };
        Some(order)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn promotion_sequence(
        ai: &AdvancedAi,
        governor: &str,
        strategy: GrandStrategy,
        starting: &[&str],
    ) -> Vec<String> {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 24, 16, 195_001, 200, 0));
        g.players[0].civics = g.rules.civics.keys().copied().collect();
        g.players[0].governor_roster.clear();
        g.players[0].governor_roster.insert(
            governor.into(),
            crate::game::GovernorState {
                city: None,
                assigned_turn: 0,
                disabled_until: 0,
                promotions: starting.iter().map(|s| (*s).to_string()).collect(),
            },
        );
        let mut taken = Vec::new();
        while let Some(title) = ai.preferred_governor_promotion(&g, 0, strategy, governor) {
            let state = g.players[0].governor_roster.get_mut(governor).unwrap();
            assert!(state.promotions.insert(title.clone()), "{title} again");
            taken.push(title);
        }
        taken
    }

    #[test]
    fn governor_trees_rush_tier_three_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().governor_trees_rush_tier_three);
        assert!(!AdvancedAi::legacy().governor_trees_rush_tier_three);

        let mut frozen = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        frozen.enable_governor_trees_rush_tier_three();
        frozen.set_rival_rules_frozen();
        let off = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        assert_eq!(
            promotion_sequence(&frozen, "amani", GrandStrategy::Diplomacy, &[]),
            promotion_sequence(&off, "amani", GrandStrategy::Diplomacy, &[])
        );
    }

    #[test]
    fn rushes_tier_three_spikes_for_amani_reyna_moksha_magnus_and_victor() {
        let mut diplo = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        diplo.enable_governor_trees_rush_tier_three();
        let amani = promotion_sequence(&diplo, "amani", GrandStrategy::Diplomacy, &[]);
        assert_eq!(amani[..3], ["affluence", "foreign_investor", "puppeteer"]);
        assert_eq!(amani.len(), 5);

        // Preserves an already-started emissary branch on Amani.
        let amani_mid =
            promotion_sequence(&diplo, "amani", GrandStrategy::Diplomacy, &["emissary"]);
        assert_eq!(amani_mid[..2], ["local_informants", "puppeteer"]);

        let mut science = AdvancedAi::targeting(VictoryTarget::Science);
        science.enable_governor_trees_rush_tier_three();
        let reyna = promotion_sequence(&science, "reyna", GrandStrategy::Science, &[]);
        assert_eq!(reyna[..3], ["harbormaster", "tax_collector", "contractor"]);
        assert_eq!(reyna.len(), 5);

        let moksha_sci = promotion_sequence(&science, "moksha", GrandStrategy::Science, &[]);
        assert_eq!(
            moksha_sci[..3],
            ["grand_inquisitor", "citadel_of_god", "divine_architect"]
        );

        let mut religion = AdvancedAi::targeting(VictoryTarget::Religion);
        religion.enable_governor_trees_rush_tier_three();
        let moksha_rel = promotion_sequence(&religion, "moksha", GrandStrategy::Religion, &[]);
        assert_eq!(
            moksha_rel[..3],
            ["grand_inquisitor", "citadel_of_god", "patron_saint"]
        );

        let magnus = promotion_sequence(&science, "magnus", GrandStrategy::Science, &[]);
        assert_eq!(
            magnus[..3],
            ["provision", "black_marketeer", "vertical_integration"]
        );
        let magnus_sl = promotion_sequence(
            &science,
            "magnus",
            GrandStrategy::Science,
            &["surplus_logistics"],
        );
        assert_eq!(magnus_sl[..2], ["industrialist", "vertical_integration"]);

        let victor = promotion_sequence(&science, "victor", GrandStrategy::Conquest, &[]);
        assert_eq!(victor[..2], ["garrison_commander", "embrasure"]);

        // Pingala stays identical to default so researcher + connoisseur remain intact.
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert_eq!(
            promotion_sequence(&science, "pingala", GrandStrategy::Science, &[]),
            promotion_sequence(&off, "pingala", GrandStrategy::Science, &[])
        );
    }
}
