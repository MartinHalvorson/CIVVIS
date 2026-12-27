//! `governor-titles-buy-high-value-posts`: stop dumping Governor titles into
//! low-ROI late promotions (such as Victor's `air_defense_initiative` /
//! `arms_race_proponent`, Magnus's `black_marketeer`, or off-lane Pingala
//! `space_initiative` on a Culture seat) before appointing high-value
//! economic/diplomatic governors (`liang` for +1 Builder charge, `amani` for
//! +2 Envoys in a City-State, `pingala`, `magnus`, `reyna`).
//!
//! **Why (Series 3 Games 1 & 2 live evidence, plus `policies.rs`).**
//! - In `strategic_governors` (`src/ai/advanced/policies.rs`), once 2-3
//!   governors are appointed, lines 892 and 931 promote existing governors all
//!   the way through all 6 promotions before ever appointing a 4th governor.
//! - In Series 3 Game 2, `SiegeTheDay` dumped 6 titles maxing out Victor
//!   (including `air_defense_initiative` and `arms_race_proponent` at t162
//!   when no aircraft or nukes existed) and 4 titles into Magnus
//!   (`black_marketeer`), while training 8 Builders without ever appointing
//!   Liang (+1 charge per Builder = +8 free charges) or Amani (+2 Envoys).
//! - In Series 3 Game 1, `TouristTrap` (Culture) took Pingala's
//!   `space_initiative` (+30% Space Race project production) at t140 before
//!   ever appointing Liang; `MoonshotMaven` (Science) spent 5 titles maxing
//!   Magnus (`black_marketeer` + `industrialist`) with 0 Liang and 0 Amani.
//!
//! **What the gene does.**
//! - Classifies promotions into **core** (always high-ROI for the lane:
//!   Pingala `researcher`/`connoisseur`/`grants` plus `curator` only for
//!   Culture and `space_initiative` only for Science; Magnus
//!   `provision`/`surplus_logistics`/`vertical_integration`; Victor
//!   `garrison_commander`/`embrasure`; Moksha `grand_inquisitor`/
//!   `laying_on_of_hands`/`citadel_of_god`/`patron_saint` on Religion; Reyna
//!   `harbormaster`/`forestry_management`/`tax_collector`; Amani
//!   `emissary`/`puppeteer`) vs **filler** (everything else).
//! - Once the 2-promo foundation and initial 2 governors are online, spends
//!   titles on **core** promotions and **high-ROI new appointments** (widening
//!   the roster to bring Liang, Amani, Pingala, Magnus, Reyna online) BEFORE
//!   falling back to filler promotions so no title ever sits unspent.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

impl AdvancedAi {
    /// Whether `promotion` on `governor` is a high-ROI core promotion worth
    /// taking ahead of appointing a new high-value governor (`liang`, `amani`,
    /// `pingala`, `magnus`, `reyna`).
    pub(super) fn is_core_governor_promotion(
        &self,
        g: &Game,
        strategy: GrandStrategy,
        governor: &str,
        promotion: &str,
    ) -> bool {
        let target = self.active_victory_target(g);
        let is_science =
            strategy == GrandStrategy::Science || target == Some(VictoryTarget::Science);
        let is_culture =
            strategy == GrandStrategy::Culture || target == Some(VictoryTarget::Culture);
        let is_religion =
            strategy == GrandStrategy::Religion || target == Some(VictoryTarget::Religion);
        let is_diplo =
            strategy == GrandStrategy::Diplomacy || target == Some(VictoryTarget::Diplomacy);
        match governor {
            "pingala" => {
                matches!(promotion, "researcher" | "connoisseur" | "grants")
                    || (is_culture && promotion == "curator")
                    || (is_science && promotion == "space_initiative")
            }
            "magnus" => matches!(
                promotion,
                "provision" | "surplus_logistics" | "vertical_integration"
            ),
            "victor" => matches!(promotion, "garrison_commander" | "embrasure"),
            "moksha" => {
                is_religion
                    && matches!(
                        promotion,
                        "grand_inquisitor"
                            | "laying_on_of_hands"
                            | "citadel_of_god"
                            | "patron_saint"
                    )
            }
            "reyna" => matches!(
                promotion,
                "harbormaster" | "forestry_management" | "tax_collector"
            ),
            "amani" => promotion == "emissary" || (is_diplo && promotion == "puppeteer"),
            _ => false,
        }
    }

    /// Next **core** promotion available for `governor`, or `None` if only
    /// low-ROI filler promotions remain.
    pub(super) fn core_governor_promotion_for_board(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        governor: &str,
    ) -> Option<String> {
        let promo = self.governor_promotion_for_board(g, pid, strategy, governor)?;
        self.is_core_governor_promotion(g, strategy, governor, &promo)
            .then_some(promo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four_city_board_with_titles(titles: i64) -> (Game, StrategicPlan) {
        let mut g = Game::new_full(2, 40, 24, 91_307, 250, 0, false);
        for x in [6, 12, 18, 24] {
            g.found_city_for(0, crate::hex::offset_to_axial(x, 6), None);
        }
        g.found_city_for(1, crate::hex::offset_to_axial(32, 16), None);
        g.players[0].governor_titles_earned = titles;
        g.board_written();
        let plan = StrategicPlan::new(GrandStrategy::Conquest, 4);
        (g, plan)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().governor_titles_buy_high_value_posts);
        assert!(!AdvancedAi::legacy().governor_titles_buy_high_value_posts);
        let mut ai = AdvancedAi::new();
        ai.enable_governor_titles_buy_high_value_posts();
        assert!(ai.governor_titles_buy_high_value_posts);
        ai.disable_governor_titles_buy_high_value_posts();
        assert!(!ai.governor_titles_buy_high_value_posts);
    }

    /// On Conquest with 8 Governor titles, off dumps titles into Victor's
    /// late filler (`defense_logistics`, `air_defense_initiative`,
    /// `arms_race_proponent`) with 0 Liang; on stops Victor after core
    /// promotions and appoints Liang (+1 Builder charge) as well!
    #[test]
    fn conquest_appoints_liang_before_victor_filler_promotions() {
        let (mut off_g, plan) = four_city_board_with_titles(8);
        let mut on_g = off_g.clone();

        let off_ai = AdvancedAi::targeting(VictoryTarget::Domination);
        off_ai.strategic_governors(&mut off_g, 0, &plan);

        let mut on_ai = AdvancedAi::targeting(VictoryTarget::Domination);
        on_ai.enable_governor_titles_buy_high_value_posts();
        on_ai.strategic_governors(&mut on_g, 0, &plan);

        let off_victor = off_g.players[0]
            .governor_roster
            .get("victor")
            .map(|s| s.promotions.clone())
            .unwrap_or_default();
        let on_victor = on_g.players[0]
            .governor_roster
            .get("victor")
            .map(|s| s.promotions.clone())
            .unwrap_or_default();

        assert!(
            off_victor.contains("air_defense_initiative")
                || off_victor.contains("defense_logistics"),
            "off: baseline pours titles into Victor filler: {off_victor:?}"
        );
        assert!(
            !off_g.players[0].governor_roster.contains_key("liang"),
            "off: baseline never appoints Liang with 8 titles"
        );
        assert!(
            on_g.players[0].governor_roster.contains_key("liang"),
            "on: appoints Liang (+1 Builder charge) before Victor filler: {:?}",
            on_g.players[0].governor_roster.keys().collect::<Vec<_>>()
        );
        assert!(
            !on_victor.contains("air_defense_initiative")
                && !on_victor.contains("arms_race_proponent"),
            "on: skips Victor air/nuke filler while Liang/Pingala/Magnus need titles: {on_victor:?}"
        );
    }

    /// On Culture, Pingala does not waste a title on Space Initiative (+30%
    /// Space Race projects) ahead of appointing Liang or Reyna.
    #[test]
    fn culture_skips_pingala_space_initiative_for_high_value_governors() {
        let (g, _) = four_city_board_with_titles(1);
        let ai = AdvancedAi::targeting(VictoryTarget::Culture);
        assert!(ai.is_core_governor_promotion(&g, GrandStrategy::Culture, "pingala", "curator"));
        assert!(!ai.is_core_governor_promotion(
            &g,
            GrandStrategy::Culture,
            "pingala",
            "space_initiative"
        ));
        let sci_ai = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(sci_ai.is_core_governor_promotion(
            &g,
            GrandStrategy::Science,
            "pingala",
            "space_initiative"
        ));
        assert!(!sci_ai.is_core_governor_promotion(
            &g,
            GrandStrategy::Science,
            "pingala",
            "curator"
        ));
    }
}
