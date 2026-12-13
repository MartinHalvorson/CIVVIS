//! A native settler-lens reading replaces nearby-city pressure in a forecast,
//! while the engine still prices governors, amenities and other local effects.

use super::loyalty::{citizen_pressure_at, PressureSide};
use super::{City, Game};
use crate::shared_sort::SharedSort;
use crate::Pos;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NativeSettlementPressure {
    pub player: usize,
    pub turn: u32,
    pub plots: Vec<(Pos, f64)>,
}

impl Game {
    /// A current reading for this player's revealed plot; absence is unknown.
    pub(crate) fn native_settlement_pressure(&self, player: usize, position: Pos) -> Option<f64> {
        self.observed_settlement_loyalty
            .as_deref()
            .filter(|reading| reading.player == player && reading.turn == self.turn)
            .and_then(|reading| {
                reading
                    .plots
                    .iter()
                    .find(|(site, _)| *site == position)
                    .map(|(_, pressure)| *pressure)
            })
            .filter(|pressure| pressure.is_finite() && (-20.0..=20.0).contains(pressure))
    }

    /// The board's own settler lens for `pid`: for each revealed land plot,
    /// the nearby-city Loyalty a city of one Citizen founded there would
    /// feel, from every city on the board, seen or not, by the rule
    /// [`Game::citizen_pressures`] applies. It is the value the live bridge
    /// reads from Civilization VI's `Map.GetContinentPlotsLoyalty()` while
    /// its seat holds a Settler, and the simulated seat reads it the same way
    /// (`ai::player::take_turn`).
    ///
    /// Without it a simulated seat forecast a site from the rival cities it
    /// had seen, at the size they were when seen. In 29 Deity-proxy replays
    /// (2026-12-13) 12 of 62 of our foundings read Loyalty-positive on the
    /// view and negative on the board; 5 of the 6 revolting cities whose
    /// founding was logged were among them (view +5.7 to +17 a turn, board
    /// -1.7 to -23), the view holding one or two of the six to eight rival
    /// cities within nine tiles.
    ///
    /// Each city's pressure is spread over the plots within nine tiles of
    /// it, city by city in the order `citizen_pressures` sums them, so the
    /// cost is the cities times one disk rather than every plot times every
    /// city.
    pub(crate) fn board_settler_lens(&self, pid: usize) -> NativeSettlementPressure {
        let _memo = self.query_memo();
        let explored = &self.players[pid].explored;
        let mut felt: crate::fast_map::FastMap<Pos, (f64, f64)> = Default::default();
        for source in self.cities.values() {
            let Some((per_citizen, side)) = self.citizen_pressure_source(pid, source, None) else {
                continue;
            };
            for pos in self.wdisk(source.pos, 9) {
                if !explored.contains(&pos) {
                    continue;
                }
                let distance = self.wdist_capped(source.pos, pos, 9);
                if distance > 9 {
                    continue;
                }
                let pressure = citizen_pressure_at(source.pop, distance, per_citizen);
                let (domestic, foreign) = felt.entry(pos).or_insert((0.0, 0.0));
                match side {
                    PressureSide::Domestic => *domestic += pressure,
                    PressureSide::Foreign => *foreign += pressure,
                }
            }
        }
        // The new city's own first Citizen, at distance zero.
        let first_citizen = 10.0 * self.citizen_age_factor(pid);
        let mut plots: Vec<(Pos, f64)> = self
            .map
            .tiles
            .values()
            .filter(|tile| {
                explored.contains(&tile.pos)
                    && !self.rules.is_water(tile)
                    && self.rules.is_passable(tile)
            })
            .map(|tile| {
                let (domestic, foreign) = felt.get(&tile.pos).copied().unwrap_or((0.0, 0.0));
                let domestic = domestic + first_citizen;
                let pressure = (10.0 * (domestic - foreign) / (domestic.min(foreign) + 0.5))
                    .clamp(-20.0, 20.0);
                (tile.pos, pressure)
            })
            .collect();
        plots.sort_by_key_shared(|(pos, _)| *pos);
        NativeSettlementPressure {
            player: pid,
            turn: self.turn,
            plots,
        }
    }

    /// Loyalty for a speculative new settlement. An observed warning is the
    /// nearby-city contribution, not the full rate. Actual owned-city readbacks
    /// and normal turn processing continue to use `city_loyalty_per_turn`.
    pub fn settlement_loyalty_per_turn(&self, city: &City) -> f64 {
        let pressure = self.native_settlement_pressure(city.owner, city.pos);
        match pressure {
            Some(pressure) => {
                self.loyalty_change_for_city_with_pressure(city.owner, city.id, Some(pressure))
                    .delta
            }
            None => self.city_loyalty_per_turn(city),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::GovernorState;
    use std::collections::BTreeSet;
    use std::sync::Arc;

    fn fixture() -> (Game, u32) {
        let mut game = Game::new_full(2, 30, 20, 918, 250, 0, false);
        game.clear_mirror_cities();
        let pos = game
            .map
            .tiles
            .values()
            .find(|tile| !game.rules.is_water(tile) && game.rules.is_passable(tile))
            .unwrap()
            .pos;
        let city = game.found_city_for(0, pos, None);
        game.observed_settlement_loyalty = Some(Arc::new(NativeSettlementPressure {
            player: 0,
            turn: game.turn,
            plots: vec![(pos, -20.0)],
        }));
        (game, city)
    }

    #[test]
    fn native_pressure_replaces_only_the_population_contribution() {
        let (game, city) = fixture();
        let ordinary = game.city_loyalty_per_turn(&game.cities[&city]);
        assert_eq!(
            game.settlement_loyalty_per_turn(&game.cities[&city]),
            ordinary - 40.0
        );
        assert_eq!(game.city_loyalty_per_turn(&game.cities[&city]), ordinary);
    }

    #[test]
    fn a_governor_still_adds_its_loyalty_before_establishment() {
        let (mut game, city) = fixture();
        let before = game.settlement_loyalty_per_turn(&game.cities[&city]);
        game.players[0].governor_roster.insert(
            "victor".into(),
            GovernorState {
                city: Some(city),
                assigned_turn: game.turn,
                disabled_until: 0,
                promotions: BTreeSet::new(),
            },
        );
        game.sync_governor_cities(0);
        assert_eq!(
            game.settlement_loyalty_per_turn(&game.cities[&city]),
            before + 8.0
        );
    }

    #[test]
    fn full_loyalty_protection_still_overrides_a_native_warning() {
        let (mut game, city) = fixture();
        let pos = game.cities[&city].pos;
        game.cities
            .get_mut(&city)
            .unwrap()
            .wonders
            .insert(crate::name!("statue_of_liberty"), pos);
        assert_eq!(game.settlement_loyalty_per_turn(&game.cities[&city]), 0.0);
    }

    #[test]
    fn stale_other_player_invalid_and_missing_readings_keep_the_legacy_rate() {
        let (mut game, city) = fixture();
        let reading = game.observed_settlement_loyalty.as_deref().unwrap().clone();
        let ordinary = game.city_loyalty_per_turn(&game.cities[&city]);
        for bad in [f64::NAN, f64::INFINITY, -21.0, 21.0] {
            let mut changed = reading.clone();
            changed.plots[0].1 = bad;
            game.observed_settlement_loyalty = Some(Arc::new(changed));
            assert_eq!(
                game.settlement_loyalty_per_turn(&game.cities[&city]),
                ordinary
            );
        }
        for changed in [
            NativeSettlementPressure {
                player: 1,
                ..reading.clone()
            },
            NativeSettlementPressure {
                turn: reading.turn + 1,
                ..reading.clone()
            },
            NativeSettlementPressure {
                plots: vec![],
                ..reading
            },
        ] {
            game.observed_settlement_loyalty = Some(Arc::new(changed));
            assert_eq!(
                game.settlement_loyalty_per_turn(&game.cities[&city]),
                ordinary
            );
        }
        game.observed_settlement_loyalty = None;
        assert_eq!(
            game.settlement_loyalty_per_turn(&game.cities[&city]),
            ordinary
        );
    }

    #[test]
    fn saved_and_speculative_boards_keep_the_reading_but_other_views_do_not() {
        let (game, city) = fixture();
        let clone = game.speculative_clone();
        assert_eq!(
            clone.observed_settlement_loyalty,
            game.observed_settlement_loyalty
        );
        let saved = serde_json::to_string(&game).unwrap();
        let restored: Game = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            restored.observed_settlement_loyalty,
            game.observed_settlement_loyalty
        );
        assert_eq!(
            restored.settlement_loyalty_per_turn(&restored.cities[&city]),
            game.settlement_loyalty_per_turn(&game.cities[&city])
        );
        assert!(game
            .player_decision_view(0)
            .observed_settlement_loyalty
            .is_some());
        assert!(game
            .player_decision_view(1)
            .observed_settlement_loyalty
            .is_none());
    }

    #[test]
    fn owned_city_native_total_is_not_replaced_by_a_settlement_forecast() {
        let (mut game, city) = fixture();
        Arc::make_mut(&mut game.observed_city_loyalty_per_turn).insert(city, -7.5);
        assert_eq!(game.city_loyalty_per_turn(&game.cities[&city]), -7.5);
    }

    /// The lens spreads each city over its nine-tile disk; reading every plot
    /// by `citizen_pressures` must give the same value. Three players, a
    /// dozen cities of mixed size and a capital, a city-state and a Dark Age,
    /// every plot revealed.
    #[test]
    fn the_spread_lens_reads_every_plot_as_citizen_pressures_does() {
        let mut game = Game::new_full(3, 40, 24, 918, 250, 0, false);
        game.clear_mirror_cities();
        let land: Vec<Pos> = game
            .map
            .tiles
            .values()
            .filter(|tile| !game.rules.is_water(tile) && game.rules.is_passable(tile))
            .map(|tile| tile.pos)
            .collect();
        let mut sites: Vec<Pos> = Vec::new();
        for pos in &land {
            if sites.len() == 12 {
                break;
            }
            if sites.iter().all(|site| game.wdist(*site, *pos) >= 4) {
                sites.push(*pos);
            }
        }
        assert_eq!(sites.len(), 12, "fixture: twelve city sites");
        for (index, site) in sites.iter().enumerate() {
            let city = game.found_city_for(index % 3, *site, None);
            let city = game.cities.get_mut(&city).unwrap();
            city.pop = 1 + (index as i32 * 5) % 17;
            city.is_capital = index < 3;
        }
        game.players[2].is_minor = true;
        game.players[1].age = "dark".to_string();
        for pid in 0..2 {
            game.players[pid].explored = land.iter().copied().collect();
            let lens = game.board_settler_lens(pid);
            assert_eq!(lens.plots.len(), land.len());
            let first_citizen = 10.0 * game.citizen_age_factor(pid);
            for (pos, pressure) in &lens.plots {
                let (domestic, foreign, _) = game.citizen_pressures(pid, *pos, None);
                let domestic = domestic + first_citizen;
                let expected = (10.0 * (domestic - foreign) / (domestic.min(foreign) + 0.5))
                    .clamp(-20.0, 20.0);
                assert!(
                    (pressure - expected).abs() < 1e-9,
                    "player {pid} at {pos:?}: lens {pressure}, citizen_pressures {expected}"
                );
            }
        }
    }
}
