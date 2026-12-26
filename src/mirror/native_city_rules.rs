//! The rules selected by the native seat, applied once to its private
//! constructor template. A replay can reuse the same map with another DLC set.
use super::Seat;
use crate::game::{City, Game};
use crate::rules::RuleSheet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NativeCityRules {
    Current,
    Standard,
    RiseAndFall,
}

impl Seat {
    /// The engine counts CITY_AMENITIES_FOR_FREE on the supply side. The
    /// native city panel subtracts it from demand instead. Compare like
    /// quantities, preserving the same surplus for growth and yields.
    pub fn displayed_amenities(&self, city: &City, supply: i64) -> (i64, i64) {
        let free = i64::from(NativeCityRules::for_seat(self) != NativeCityRules::Current);
        (supply - free, Game::city_amenities_required(city) - free)
    }
}

impl NativeCityRules {
    pub(super) fn for_seat(seat: &Seat) -> Self {
        match seat.ruleset.as_deref() {
            Some("RULESET_STANDARD") => Self::Standard,
            Some("RULESET_EXPANSION_1") => Self::RiseAndFall,
            _ => Self::Current,
        }
    }

    pub(super) fn apply(self, rules: &mut RuleSheet) {
        if self == Self::Current {
            return;
        }
        // DebugGameplay.sqlite, GlobalParameters and Buildings. Before
        // Gathering Storm every city got one free Amenity and the Palace
        // supplied one more. Only the base game paid 0.7 Science per citizen.
        let params = &mut rules.parameters;
        if self == Self::Standard {
            params.science_percentage_yield_per_pop = 70.0;
        }
        params.experience_maximum_one_combat = 10;
        params.city_amenities_for_free = 1.0;
        if let Some(palace) = rules.buildings.get_mut("palace") {
            palace.amenity = 1.0;
        }

        // Happinesses.MinimumAmenityScore / NonFoodYieldModifier. Both
        // earlier rulesets agree. Growth percentages already match by band.
        for band in &mut params.happiness {
            match band.name.as_str() {
                "ecstatic" => {
                    band.from = Some(3);
                    band.yields = 10.0;
                }
                "happy" => {
                    band.from = Some(1);
                    band.yields = 5.0;
                }
                "displeased" => band.yields = -5.0,
                "unhappy" => band.yields = -10.0,
                "revolt" => band.yields = -60.0,
                _ => {}
            }
        }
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
}
