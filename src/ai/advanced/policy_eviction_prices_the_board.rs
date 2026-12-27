//! `policy-eviction-prices-the-board`: when choosing policies on standard
//! Gathering Storm boards, price seated and incoming cards on the live board
//! (`worth_beside_the_deck` with player-level income enabled) instead of
//! blindly evicting the oldest-era card.
//!
//! **Why (Series 3 Game 2 live evidence, plus `policies/measured.rs`).**
//! - `measure_the_league_deck` and `outearns_the_claim` already proved large
//!   yield gains on BBG (+4% Science, +11% Culture, +5% Production, +14% Gold)
//!   by preventing low-value `plan_cards` filler (`logistics`, `cryptography`,
//!   weak `levee_en_masse`) from evicting high-earning cards, yet returned
//!   early whenever `base_ruleset != BaseRuleset::Bbg`.
//! - Meanwhile, `least_missed_first` in `policies/seats.rs` breaks ties among
//!   replaceable cards by `tbl.era_of(*current)` ("oldest era card first").
//!   Because high-leverage multiplier and income cards (`merchant_confederation`,
//!   `natural_philosophy`, `aesthetics`, `craftsmen`, `scripture`, `serfdom`)
//!   unlock in the Classical and Medieval eras, oldest-era eviction throws them
//!   out ahead of low-value Industrial/Modern filler. In Series 3 Game 2
//!   (t165), an empire with 39 Envoys evicted `merchant_confederation` (+39
//!   Gold/turn) for `levee_en_masse` (~16 Gold/turn) solely because it was
//!   "the oldest card the plan does not want".
//!
//! **What the gene does.**
//! 1. Runs `measure_the_league_deck` on standard Gathering Storm boards as well
//!    as BBG, measuring every seated card and every available wanted card with
//!    `player_income = true` so `merchant_confederation` and `raj` reflect
//!    their actual board income.
//! 2. Protects high-earning seated cards from being evicted by strictly weaker
//!    yield/income/maintenance `plan_cards` entries via `outearns_the_claim`,
//!    while exempting non-yield victory/tourism/religious/combat-utility cards
//!    (`heritage_tourism`, `satellite_broadcasts`, `online_communities`,
//!    `religious_orders`, etc.) whose effects `empire_reading` scores as zero.
//! 3. When two or more cards are replaceable in `least_missed_first`, sorts by
//!    lowest board worth (`worth_beside_the_deck`) instead of oldest era,
//!    keeping slot-type match, zero-yield preference, and core-Science
//!    protections intact and using era order only as a tie-breaker.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

impl AdvancedAi {
    /// Cards whose main value lives outside `empire_reading` (Tourism
    /// multipliers, theological strength, pillage/XP bonuses, envoy doubling,
    /// late victory-critical cards). `outearns_the_claim` must not block these
    /// when `policy-eviction-prices-the-board` runs on standard rulesets.
    pub(super) fn board_eviction_exempt_claim(card: &str) -> bool {
        matches!(
            card,
            "heritage_tourism"
                | "satellite_broadcasts"
                | "online_communities"
                | "sports_media"
                | "religious_orders"
                | "wars_of_religion"
                | "international_space_agency"
                | "collective_activism"
                | "nobel_prize"
                | "diplomatic_league"
                | "total_war"
                | "raid"
                | "after_action_reports"
                | "military_first"
                | "strategic_air_force"
                | "lightning_warfare"
                | "professional_army"
                | "military_standardization"
                | "force_modernization"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::GameOptions;
    use crate::setup::BaseRuleset;

    fn standard_game() -> Game {
        let mut g = Game::new_with(GameOptions {
            base_ruleset: BaseRuleset::Civ6,
            ..GameOptions::new(2, 32, 20, 41_901, 250, 0)
        });
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let cap = g.found_city_for(0, crate::hex::offset_to_axial(6, 6), None);
        g.found_city_for(1, crate::hex::offset_to_axial(24, 10), None);
        let iz = crate::game::install_test_district(&mut g, cap, "industrial_zone");
        for n in crate::hex::neighbors(iz) {
            if g.city_at(n).is_none() {
                if let Some(tile) = g.map.tiles.get_mut(&n) {
                    if tile.district.is_none() {
                        tile.hills = true;
                        tile.improvement = Some(crate::name!("mine"));
                    }
                }
            }
        }
        for uid in g.player_unit_ids(0) {
            g.remove_unit(uid);
        }
        g
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().policy_eviction_prices_the_board);
        assert!(!AdvancedAi::legacy().policy_eviction_prices_the_board);
        let mut ai = AdvancedAi::new();
        ai.enable_policy_eviction_prices_the_board();
        assert!(ai.policy_eviction_prices_the_board);
        ai.disable_policy_eviction_prices_the_board();
        assert!(!ai.policy_eviction_prices_the_board);
    }

    /// On standard Civ6 rules, Craftsmen earning Production keeps its seat
    /// against zero-yield Levee en Masse (no units) when the gene is on, and
    /// gives way when the gene is off.
    #[test]
    fn standard_civ6_keeps_paying_card_against_weaker_plan_card() {
        let mut off_game = standard_game();
        let player = &mut off_game.players[0];
        player.government = Some("chiefdom".into());
        for civic in ["code_of_laws", "guilds", "mobilization"] {
            player.civics.insert(Name::new(civic));
        }
        player.policies.insert(crate::name!("craftsmen"));
        off_game.board_written();

        let mut on_game = off_game.clone();
        let off_ai = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on_ai = AdvancedAi::targeting(VictoryTarget::Science);
        on_ai.enable_policy_eviction_prices_the_board();

        off_ai.strategic_policies(&mut off_game, 0, GrandStrategy::Science);
        on_ai.strategic_policies(&mut on_game, 0, GrandStrategy::Science);

        assert!(
            !off_game.players[0]
                .policies
                .contains(&crate::name!("craftsmen")),
            "off: baseline replaces Craftsmen on standard Civ6"
        );
        assert!(
            on_game.players[0]
                .policies
                .contains(&crate::name!("craftsmen")),
            "on: Craftsmen keeps its seat against zero-saving Levee en Masse"
        );
    }

    /// When two unwanted Economic cards both earn non-zero yields and a
    /// high-priority strategic card enters, the gene evicts the lower-value
    /// newer card (Medieval `town_charters` on a +1 Commercial Hub) instead of
    /// the higher-value older card (Classical `natural_philosophy` on a +4
    /// mountain Campus).
    #[test]
    fn evicts_lowest_board_value_instead_of_oldest_era() {
        let mut g = standard_game();
        let cap = g.player_city_ids(0)[0];
        let pos = crate::game::install_test_district(&mut g, cap, "campus");
        for n in crate::hex::neighbors(pos) {
            if g.city_at(n).is_none() {
                if let Some(tile) = g.map.tiles.get_mut(&n) {
                    if tile.district.is_none() {
                        tile.terrain = crate::name!("mountain");
                    }
                }
            }
        }
        // Also install a Commercial Hub beside the City Center (+1 district/river
        // adjacency via Harbor or two adjacent districts) so Town Charters earns
        // a small non-zero Gold yield (thus is NOT in `without_yield`).
        let hub = crate::game::install_test_district(&mut g, cap, "commercial_hub");
        if let Some(tile) = g.map.tiles.get_mut(&hub) {
            tile.riverside = true;
        }
        let player = &mut g.players[0];
        // Classical Republic: 0 Mil, 1 Econ, 1 Dip, 2 Wild.
        player.government = Some("classical_republic".into());
        for civic in [
            "code_of_laws",
            "political_philosophy",
            "recorded_history",
            "guilds",
            "social_media",
        ] {
            player.civics.insert(Name::new(civic));
        }
        // Seat Classical Natural Philosophy (high Science), Medieval Town
        // Charters (small Gold), Charismatic Leader, and Survey.
        player.policies.clear();
        player.policies.insert(crate::name!("natural_philosophy"));
        player.policies.insert(crate::name!("town_charters"));
        player.policies.insert(crate::name!("charismatic_leader"));
        player.policies.insert(crate::name!("survey"));
        g.board_written();

        let mut off_game = g.clone();
        let mut on_game = g;

        let off_ai = AdvancedAi::targeting(VictoryTarget::Culture);
        let mut on_ai = AdvancedAi::targeting(VictoryTarget::Culture);
        on_ai.enable_policy_eviction_prices_the_board();

        // Online Communities (Economic) enters for Culture. Off, oldest-era
        // eviction drops Classical Natural Philosophy ahead of Medieval Town
        // Charters. On, board pricing drops low-value Town Charters and
        // preserves high-Science Natural Philosophy!
        off_ai.strategic_policies(&mut off_game, 0, GrandStrategy::Culture);
        on_ai.strategic_policies(&mut on_game, 0, GrandStrategy::Culture);

        assert!(
            on_game.players[0]
                .policies
                .contains(&crate::name!("online_communities")),
            "on: Tourism victory card still enters despite yield counterfactual"
        );
        assert!(
            on_game.players[0]
                .policies
                .contains(&crate::name!("natural_philosophy")),
            "on: keeps high-Science Natural Philosophy over low-Gold Town Charters: {:?}",
            on_game.players[0].policies
        );
        assert!(
            !on_game.players[0]
                .policies
                .contains(&crate::name!("town_charters")),
            "on: evicts low-Gold Town Charters first: {:?}",
            on_game.players[0].policies
        );
        assert!(
            !off_game.players[0]
                .policies
                .contains(&crate::name!("natural_philosophy")),
            "off: baseline oldest-era eviction dropped Classical Natural Philosophy: {:?}",
            off_game.players[0].policies
        );
    }
}
