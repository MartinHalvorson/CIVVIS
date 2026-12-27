//! `liberation-and-disposition-price-suzerains`: price City-State liberation,
//! city restoration (`Action::RestoreCity`), and Free City join refusals
//! (`Action::RefuseCity`) from their actual Civ VI tournament payoffs.
//!
//! **Why (engine audit of `src/ai/advanced.rs:23585, 24089` & `src/game/actions.rs`).**
//! - `resolve_city_dispositions` filters `legal_city_disposition_actions` to
//!   only `KeepCity`, `RazeCity`, and `LiberateCity`, silently discarding
//!   `Action::RestoreCity` (`ai_hits = 0`) and never evaluating
//!   `Action::RefuseCity` (`ai_hits = 0`) on cities asking to join.
//! - Outside the Diplomacy lane, `city_disposition_value` awards only a flat
//!   `+15.0` for `Action::LiberateCity` on a captured City-State — even though
//!   liberating a City-State immediately grants **+3 Envoys, instant
//!   Suzerainty, +100 Diplomatic Favor, and -100 Grievances**, turns an
//!   unholdable negative-Loyalty city into a permanently loyal Suzerain buffer,
//!   and can complete a **Kilwa Kisiwani** type pair (+15% empire-wide yields)
//!   or unlock a powerhouse Suzerain (Geneva, Auckland, Bologna, Zanzibar,
//!   Kumasi, Valletta, Kabul, Yerevan, Hattusa).
//! - When an isolated, low-value Free City flips and asks to join (`asks_to_join`)
//!   under steep negative Loyalty pressure, accepting it wastes defense and
//!   re-flips back in a few turns, whereas `Action::RefuseCity` leaves a
//!   buffer without Loyalty bleed.
//!
//! **What the gene does.**
//! - Admits `Action::RestoreCity` into `resolve_city_dispositions` when on.
//! - Adds `disposition_suzerain_and_loyalty_bonus` in `city_disposition_value`
//!   to price:
//!   1. City-State liberation across all lanes by Suzerain alignment, powerhouse
//!      unique bonus, Kilwa Kisiwani type-pair completion, and avoiding
//!      negative-Loyalty occupation.
//!   2. Restoring a captured city (`Action::RestoreCity`) to an allied or
//!      friendly prior holder (especially when keeping it is Loyalty-doomed).
//! - Runs `resolve_asking_cities_with_loyalty` after capture dispositions so
//!   indefensible, remote, low-value asking cities under heavy negative
//!   Loyalty pressure are cleanly refused via `Action::RefuseCity`.
//!
//! Opt-in; off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`.

use super::*;

impl AdvancedAi {
    /// Whether `resolve_city_dispositions` should admit `Action::RestoreCity`.
    pub(super) fn disposition_admits_restore(&self) -> bool {
        self.liberation_and_disposition_price_suzerains
    }

    fn city_state_liberation_unique_bonus(
        g: &Game,
        pid: usize,
        minor: usize,
        strategy: GrandStrategy,
    ) -> f64 {
        let civ = g.players[minor].civ.as_str();
        let kind = g.cs_type(civ);
        let mut bonus = 145.0;

        // Type alignment with our lane or empire economy.
        bonus += match (strategy, kind) {
            (GrandStrategy::Science, "scientific") => 110.0,
            (GrandStrategy::Culture, "cultural") => 110.0,
            (GrandStrategy::Religion, "religious") => 120.0,
            (GrandStrategy::Conquest, "militaristic") => 95.0,
            (_, "industrial" | "trade") => 75.0,
            _ => 35.0,
        };

        // Powerhouse unique Suzerain bonuses across all tournament games.
        bonus += match civ {
            "Geneva" => {
                if strategy == GrandStrategy::Science {
                    240.0
                } else {
                    150.0
                }
            }
            "Auckland" | "Bologna" | "Stockholm" | "Zanzibar" | "Valletta" => 150.0,
            "Kumasi" | "Antananarivo" | "Vilnius" | "Kandy" => {
                if strategy == GrandStrategy::Culture {
                    185.0
                } else {
                    95.0
                }
            }
            "Kabul" | "Hattusa" => {
                if strategy == GrandStrategy::Conquest {
                    175.0
                } else {
                    95.0
                }
            }
            "Yerevan" => {
                if strategy == GrandStrategy::Religion {
                    200.0
                } else {
                    50.0
                }
            }
            "Cahokia" | "Mohenjo-Daro" => 130.0,
            _ => 0.0,
        };

        // Completing a 2nd Suzerainty of the same type with Kilwa Kisiwani
        // unlocks +15% Science/Culture/Prod/Gold/Faith empire-wide!
        let has_kilwa = g.cities.player_has_any_wonder(pid)
            && g.player_city_ids(pid)
                .into_iter()
                .any(|cid| g.cities[&cid].wonder_works(&crate::name!("kilwa_kisiwani")));
        if has_kilwa {
            let other_same_type_suz = g.players.iter().any(|other| {
                other.id != minor
                    && other.alive
                    && other.is_city_state()
                    && g.cs_type(&other.civ) == kind
                    && g.suzerain_of(other.id) == Some(pid)
            });
            if other_same_type_suz {
                bonus += 320.0;
            }
        }
        bonus
    }

    /// Hook in `src/ai/advanced.rs` (`city_disposition_value`): price
    /// City-State liberation and `Action::RestoreCity`.
    pub(super) fn disposition_suzerain_and_loyalty_bonus(
        &self,
        before: &Game,
        pid: usize,
        strategy: GrandStrategy,
        action: &Action,
    ) -> f64 {
        if !self.liberation_and_disposition_price_suzerains {
            return 0.0;
        }
        match action {
            Action::LiberateCity { city: city_id } => {
                let Some(city) = before.cities.get(city_id) else {
                    return 0.0;
                };
                if !before.players[city.original_owner].is_city_state() {
                    return 0.0;
                }
                let mut bonus = Self::city_state_liberation_unique_bonus(
                    before,
                    pid,
                    city.original_owner,
                    strategy,
                );
                let loyalty_delta = Self::population_loyalty_delta(before, pid, *city_id);
                let nearest_core = before
                    .cities
                    .values()
                    .filter(|other| other.owner == pid && other.id != *city_id)
                    .map(|other| before.wdist(city.pos, other.pos))
                    .min()
                    .unwrap_or(20);
                // Liberating an isolated or negatively-pressured City-State
                // converts a Loyalty sink into a permanently loyal Suzerain buffer.
                if loyalty_delta <= -6.0 {
                    bonus += 180.0 + (-loyalty_delta) * 14.0;
                }
                if nearest_core > 9 {
                    bonus += 90.0;
                }
                bonus
            }
            Action::RestoreCity { city: city_id } => {
                let Some(city) = before.cities.get(city_id) else {
                    return 0.0;
                };
                let Some(holder) = city.held_before else {
                    return 0.0;
                };
                if holder == pid || before.is_at_war(pid, holder) {
                    return -150.0;
                }
                let loyalty_delta = Self::population_loyalty_delta(before, pid, *city_id);
                let friendly = before.are_allied(pid, holder) || before.are_friends(pid, holder);
                let mut bonus = if friendly { 210.0 } else { 40.0 };
                if loyalty_delta <= -8.0 && !city.is_capital {
                    bonus += 190.0 + (-loyalty_delta) * 12.0;
                }
                if strategy == GrandStrategy::Diplomacy {
                    bonus += 95.0;
                }
                bonus
            }
            _ => 0.0,
        }
    }

    /// Hook at the end of `resolve_city_dispositions`: refuse remote, low-value
    /// Free Cities asking to join (`asks_to_join`) when steep negative Loyalty
    /// pressure would immediately flip them back.
    pub(super) fn resolve_asking_cities_with_loyalty(&self, g: &mut Game, pid: usize) {
        if !self.liberation_and_disposition_price_suzerains {
            return;
        }
        let asking: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| g.cities[cid].asks_to_join)
            .collect();
        for cid in asking {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            if city.is_capital
                || !city.wonders.is_empty()
                || city.pop > 4
                || city.districts.len() > 1
            {
                continue;
            }
            let nearest_core = g
                .cities
                .values()
                .filter(|other| other.owner == pid && other.id != cid)
                .map(|other| g.wdist(city.pos, other.pos))
                .min()
                .unwrap_or(20);
            let loyalty_delta = Self::population_loyalty_delta(g, pid, cid);
            if nearest_core > 9 && loyalty_delta <= -10.0 {
                let _ = g.apply(pid, &Action::RefuseCity { city: cid });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn liberation_fixture() -> (Game, u32, u32) {
        let mut g = Game::new_full(3, 28, 16, 43_020, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        let own = g.found_city_for(0, crate::hex::offset_to_axial(3, 8), None);
        g.players[2].is_minor = true;
        g.players[2].civ = "Geneva".to_string();
        let geneva = g.found_city_for(2, crate::hex::offset_to_axial(20, 8), None);
        // Simulate player 0 having just captured Geneva from player 1.
        let city = g.cities.get_mut(&geneva).unwrap();
        city.owner = 0;
        city.captured_from = Some(1);
        city.pop = 3;
        g.board_written();
        (g, own, geneva)
    }

    #[test]
    fn off_is_silent() {
        let (g, _, geneva) = liberation_fixture();
        let ai = AdvancedAi::new();
        assert!(!ai.liberation_and_disposition_price_suzerains);
        assert!(!AdvancedAi::legacy().liberation_and_disposition_price_suzerains);
        assert!(!ai.disposition_admits_restore());
        assert_eq!(
            ai.disposition_suzerain_and_loyalty_bonus(
                &g,
                0,
                GrandStrategy::Science,
                &Action::LiberateCity { city: geneva },
            ),
            0.0
        );
    }

    #[test]
    fn science_seat_prices_geneva_liberation_and_kilwa_pair_highly() {
        let (mut g, own, geneva) = liberation_fixture();
        let mut ai = AdvancedAi::new();
        ai.enable_liberation_and_disposition_price_suzerains();

        let base_bonus = ai.disposition_suzerain_and_loyalty_bonus(
            &g,
            0,
            GrandStrategy::Science,
            &Action::LiberateCity { city: geneva },
        );
        assert!(
            base_bonus >= 450.0,
            "Liberating remote Geneva in Science should earn a strong Suzerain bonus (got {base_bonus})"
        );

        // Give player 0 Kilwa Kisiwani + another scientific Suzerain -> bonus jumps by +320.
        let kw_pos = g.nbrs(g.cities[&own].pos).into_iter().next().unwrap();
        g.cities
            .get_mut(&own)
            .unwrap()
            .wonders
            .insert(crate::name!("kilwa_kisiwani"), kw_pos);
        let mut g2 = Game::new_full(4, 28, 16, 43_021, 240, 0, false);
        for id in g2.units.keys().copied().collect::<Vec<_>>() {
            g2.remove_unit(id);
        }
        let own2 = g2.found_city_for(0, crate::hex::offset_to_axial(3, 8), None);
        let kw_pos2 = g2.nbrs(g2.cities[&own2].pos).into_iter().next().unwrap();
        g2.cities
            .get_mut(&own2)
            .unwrap()
            .wonders
            .insert(crate::name!("kilwa_kisiwani"), kw_pos2);
        g2.players[2].is_minor = true;
        g2.players[2].civ = "Geneva".to_string();
        let geneva2 = g2.found_city_for(2, crate::hex::offset_to_axial(20, 8), None);
        g2.players[3].is_minor = true;
        g2.players[3].civ = "Bologna".to_string();
        g2.found_city_for(3, crate::hex::offset_to_axial(10, 8), None);
        g2.players[0].envoys.push((3, 5));
        let c = g2.cities.get_mut(&geneva2).unwrap();
        c.owner = 0;
        c.captured_from = Some(1);
        c.pop = 3;
        g2.board_written();

        let kilwa_bonus = ai.disposition_suzerain_and_loyalty_bonus(
            &g2,
            0,
            GrandStrategy::Science,
            &Action::LiberateCity { city: geneva2 },
        );
        assert!(
            kilwa_bonus >= base_bonus + 300.0,
            "Kilwa pair completion should lift Geneva liberation bonus ({kilwa_bonus} vs {base_bonus})"
        );
    }

    #[test]
    fn refuses_remote_low_value_asking_city_under_heavy_loyalty_pressure() {
        let mut g = Game::new_full(3, 28, 16, 43_022, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.found_city_for(0, crate::hex::offset_to_axial(2, 8), None);
        // Cluster of huge rival cities exerting severe Loyalty pressure.
        let r1 = g.found_city_for(1, crate::hex::offset_to_axial(20, 6), None);
        let r2 = g.found_city_for(1, crate::hex::offset_to_axial(22, 10), None);
        g.cities.get_mut(&r1).unwrap().pop = 15;
        g.cities.get_mut(&r2).unwrap().pop = 15;
        let asking = g.found_city_for(0, crate::hex::offset_to_axial(21, 8), None);
        {
            let city = g.cities.get_mut(&asking).unwrap();
            city.pop = 2;
            city.asks_to_join = true;
        }
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_liberation_and_disposition_price_suzerains();
        ai.resolve_asking_cities_with_loyalty(&mut g, 0);
        assert_ne!(
            g.cities[&asking].owner, 0,
            "Remote pop-2 asking city under severe rival pressure should be refused"
        );
    }
}
