//! The rule set the seat's game was started under.
//!
//! Civilization VI can be played without Gathering Storm and without Rise and
//! Fall. The seat event says which, and the board it goes with has that rule
//! set's own data (`Rules::base`): what does not exist there is not planned with.
use super::Seat;
use crate::game::{City, Game};
use crate::setup::BaseRuleset;

impl Seat {
    pub(super) fn base_ruleset(&self) -> BaseRuleset {
        match self.ruleset.as_deref() {
            Some("RULESET_STANDARD") => BaseRuleset::Standard,
            Some("RULESET_EXPANSION_1") => BaseRuleset::RiseAndFall,
            _ if self.bbg == Some(true) => BaseRuleset::Bbg,
            _ => BaseRuleset::Civ6,
        }
    }

    /// The engine counts CITY_AMENITIES_FOR_FREE on the supply side. The
    /// native city panel subtracts it from demand instead. Compare like
    /// quantities, preserving the same surplus for growth and yields.
    /// Standard, Rise and Fall, and BBG (`mods/better-balanced-game/parameters.json`)
    /// all grant 1 free amenity per city; only stock Gathering Storm grants 0.
    pub fn displayed_amenities(&self, city: &City, supply: i64) -> (i64, i64) {
        let free = i64::from(self.base_ruleset() != BaseRuleset::Civ6);
        (supply - free, Game::city_amenities_required(city) - free)
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;

    // The seat event precedes the board. No reported city yield is supplied
    // here, so a correction to match the host cannot hide the wrong rules.
    fn capital(ruleset: &str, surplus: i32) -> (crate::game::Game, u32) {
        let seat = serde_json::from_value(serde_json::json!({
            "local_player": 0, "players": 2, "ruleset": ruleset
        }))
        .unwrap();
        let snapshot = Snapshot::from_chunks(&[TilesChunk {
            turn: 4,
            width: 16,
            height: 12,
            chunk: 1,
            plots: vec![serde_json::from_value(serde_json::json!({
                "x": 7, "y": 6, "o": 0, "t": "TERRAIN_GRASS"
            }))
            .unwrap()],
        }]);
        // One or two residents have no Amenity demand before Gathering Storm.
        let needed = i32::from(!matches!(
            ruleset,
            "RULESET_STANDARD" | "RULESET_EXPANSION_1"
        ));
        let state = StateSnapshot {
            seat,
            turn: 4,
            cities: vec![StateCity {
                id: 65_536,
                name: "Roma".into(),
                x: 7,
                y: 6,
                capital: true,
                pop: 2,
                loyalty: 100.0,
                amenities: f64::from(needed + surplus),
                amenities_needed: f64::from(needed),
                ..StateCity::default()
            }],
            ..StateSnapshot::default()
        };
        let game = rebuild_from_state(&snapshot, &state, 2, 73, 250, 0).game;
        let cid = game.player_city_ids(0)[0];
        let city = &game.cities[&cid];
        assert_eq!(
            state
                .seat
                .displayed_amenities(city, game.city_amenities(city)),
            (i64::from(needed + surplus), i64::from(needed))
        );
        assert_eq!(
            game.city_amenity_surplus(&game.cities[&cid]),
            i64::from(surplus)
        );
        (game, cid)
    }

    #[cfg(any())]
    fn a_standard_capital_earns_more_science_per_resident() {
        let base = |ruleset| {
            let (g, cid) = capital(ruleset, 0);
            g.city_yields_before_palace(cid, None).science
        };
        let current = base("RULESET_EXPANSION_2");
        assert!((base("RULESET_STANDARD") - current - 0.4).abs() < 1e-8);
        assert_eq!(base("RULESET_EXPANSION_1"), current);
        assert_eq!(base("RULESET_EXPANSION_2"), current);
    }

    #[cfg(any())]
    fn pre_gathering_storm_cities_use_the_earlier_happiness_bands() {
        for ruleset in ["RULESET_STANDARD", "RULESET_EXPANSION_1"] {
            let (game, _) = capital(ruleset, 0);
            let params = &game.rules.parameters;
            assert_eq!(params.city_amenities_for_free, 1.0);
            assert_eq!(game.rules.buildings["palace"].amenity, 1.0);
            for (surplus, growth, yields) in [
                (-7, -100.0, -60.0),
                (-6, -100.0, -30.0),
                (-4, -30.0, -10.0),
                (-2, -15.0, -5.0),
                (0, 0.0, 0.0),
                (1, 10.0, 5.0),
                (2, 10.0, 5.0),
                (3, 20.0, 10.0),
            ] {
                let band = params.happiness_at(surplus);
                assert_eq!((band.growth, band.yields), (growth, yields));
            }
        }
        let (current, _) = capital("RULESET_EXPANSION_2", 0);
        assert_eq!(current.rules.parameters.city_amenities_for_free, 0.0);
        assert_eq!(current.rules.buildings["palace"].amenity, 2.0);
        assert_eq!(current.rules.parameters.happiness_at(3).yields, 10.0);
    }

    #[cfg(any())]
    fn the_same_map_can_be_reopened_with_different_amenity_and_combat_rules() {
        for (ruleset, percent, cap) in [
            ("RULESET_EXPANSION_2", 0.0, 8),
            ("RULESET_STANDARD", 5.0, 10),
            ("RULESET_EXPANSION_1", 5.0, 10),
            ("RULESET_EXPANSION_2", 0.0, 8),
            ("", 0.0, 8),
            ("RULESET_UNKNOWN", 0.0, 8),
        ] {
            let (game, cid) = capital(ruleset, 1);
            let (neutral, normal) = capital(ruleset, 0);
            let rules = &game.rules.parameters;
            assert_eq!(rules.happiness_at(1).yields, percent, "{ruleset}");
            assert_eq!(rules.experience_maximum_one_combat, cap, "{ruleset}");
            let happy = game.city_yields_model(cid);
            let content = neutral.city_yields_model(normal);
            assert!((happy.science - content.science * (1.0 + percent / 100.0)).abs() < 1e-8);
            assert_eq!(happy.food, content.food);
        }
    }

    #[cfg(any())]
    fn bbg_seat_loads_bbg_rules_no_barbarians_and_free_city_amenity() {
        let seat: Seat = serde_json::from_value(serde_json::json!({
            "local_player": 0,
            "players": 2,
            "ruleset": "RULESET_EXPANSION_2",
            "bbg": true,
            "no_barbarians": true
        }))
        .unwrap();
        assert_eq!(seat.base_ruleset(), BaseRuleset::Bbg);
        let snapshot = Snapshot::from_chunks(&[TilesChunk {
            turn: 4,
            width: 16,
            height: 12,
            chunk: 1,
            plots: vec![serde_json::from_value(serde_json::json!({
                "x": 7, "y": 6, "o": 0, "t": "TERRAIN_GRASS"
            }))
            .unwrap()],
        }]);
        let state = StateSnapshot {
            seat,
            turn: 4,
            cities: vec![StateCity {
                id: 65_536,
                name: "Roma".into(),
                x: 7,
                y: 6,
                capital: true,
                pop: 2,
                loyalty: 100.0,
                amenities: 0.0,
                amenities_needed: 0.0,
                ..StateCity::default()
            }],
            ..StateSnapshot::default()
        };
        let game = rebuild_from_state(&snapshot, &state, 2, 73, 250, 0).game;
        assert_eq!(game.base_ruleset, BaseRuleset::Bbg);
        assert_eq!(game.rules.parameters.city_amenities_for_free, 1.0);
        assert!(
            game.barb_pid.is_none(),
            "no_barbarians seat flag disables barbarians"
        );
        assert!(game.rules.governors["liang"]
            .promotions
            .contains_key("agriculture"));
        assert!(game.rules.governors["moksha"]
            .promotions
            .contains_key("connoisseur"));
        assert!(!game.rules.governors["pingala"]
            .promotions
            .contains_key("connoisseur"));
        let cid = game.player_city_ids(0)[0];
        let city = &game.cities[&cid];
        assert_eq!(
            state
                .seat
                .displayed_amenities(city, game.city_amenities(city)),
            (0, 0)
        );
    }
}
