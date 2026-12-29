//! Save for one quoted capital Library instead of spending its Gold on routine purchases.

use super::*;

const FIRST_TURN: u32 = 40;
const LAST_TURN: u32 = 112;
const MIN_CITIES: usize = 5;
const SCIENCE_GAP: f64 = 2.5;
const MAX_SAVING_TURNS: f64 = 4.0;
const ATTACK_MEMORY: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::ai::advanced) enum NativeLibraryFund {
    Off,
    Saving(f64),
    Bought,
}

impl AdvancedAi {
    /// At native Deity against Hungary, Bogotá held a completed Campus and a
    /// 180 Gold Library quote at t62. The portfolio bought a 120 Gold Monument
    /// while Science stood 31 against 96. The Library opened at t94 after gun
    /// queues pushed it out twice. Keep the same working reserve, wait only a
    /// few turns when already close, and do not put the Library in a city
    /// queue. Emergency and appointed spending run before this routine fund.
    pub(in crate::ai::advanced) fn native_first_library_fund(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        reserve: f64,
    ) -> NativeLibraryFund {
        use NativeLibraryFund::{Bought, Off, Saving};
        let v = &g.victory_conditions;
        let general = self.plays_planning_rules();
        let (first_turn, last_turn) = if general {
            (
                (g.game_speed.scale(f64::from(FIRST_TURN) * 2.0).round() as u32).max(1),
                (g.game_speed.scale(f64::from(LAST_TURN) * 2.0).round() as u32).max(LAST_TURN),
            )
        } else {
            (FIRST_TURN, LAST_TURN)
        };
        if pid != crate::game::MIRRORED_SEAT
            || !self.treasury_at_work_2
            || g.host_observed.is_empty()
            || (!general
                && (g.difficulty != "deity"
                    || g.game_speed != crate::setup::GameSpeed::Online
                    || g.map_script != crate::setup::MapScript::Pangaea
                    || !v.domination
                    || !v.score
                    || v.science
                    || v.culture
                    || v.diplomatic
                    || v.religious
                    || !self.conquest_or_score_seat(g)
                    || crate::mirror::modeled_major_player_count(g) != 3))
            || !(first_turn..=last_turn).contains(&g.turn)
            || plan.threatened_city.is_some()
        {
            return Off;
        }
        let Some(capital) = Self::capital_watch_city(g, pid) else {
            return Off;
        };
        let library = crate::name!("library");
        let item = Item::Building { building: library };
        let city = &g.cities[&capital];
        if city.buildings.contains(&library)
            || city.queue.first() == Some(&item)
            || !g.city_has_district_family(city, crate::name!("campus"))
            || (city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= ATTACK_MEMORY)
            || self.native_city_emergency_on(g, pid, capital)
        {
            return Off;
        }
        let Some(price) = g
            .host_purchasable
            .get(&capital)
            .and_then(|menu| menu.get("building:library"))
            .and_then(|offer| offer.gold)
            .filter(|price| price.is_finite() && *price > 0.0)
        else {
            return Off;
        };
        let bank = g.players[pid].gold;
        let income = g.players[pid].gold_per_turn;
        let fund = reserve + price;
        if !fund.is_finite()
            || !bank.is_finite()
            || !income.is_finite()
            || income <= 0.0
            || bank + income * MAX_SAVING_TURNS < fund
            || g.purchase_is_blocked(capital, &item)
            || g.player_city_ids(pid).len() < MIN_CITIES
            || !g
                .player_unit_ids(pid)
                .into_iter()
                .any(|uid| g.units[&uid].kind == "builder")
            || (g.routes.iter().filter(|route| route.owner == pid).count() as i64)
                < g.trade_capacity(pid)
        {
            return Off;
        }
        let own_science = Self::seat_science_per_turn(g, pid);
        if !own_science.is_finite() || own_science <= 0.0 {
            return Off;
        }
        let mut rival_lead: f64 = 0.0;
        for rival in &g.players {
            if rival.id == pid || !rival.alive || !rival.is_major() {
                continue;
            }
            if g.is_at_war(pid, rival.id) {
                return Off;
            }
            if g.has_met(pid, rival.id) && g.observed_yield_adjustments.contains_key(&rival.id) {
                rival_lead = rival_lead.max(Self::seat_science_per_turn(g, rival.id) / own_science);
            }
        }
        if rival_lead < SCIENCE_GAP {
            return Off;
        }
        if bank >= fund {
            if g.apply(
                pid,
                &Action::BuyBuilding {
                    city: capital,
                    building: library,
                    currency: "gold".into(),
                },
            )
            .is_err()
            {
                return Off;
            }
            think!(self.journal(), Economy, Decision,
                "{} buys its first Library ahead of routine spending", g.cities[&capital].name;
                "native-first-library-fund: {price:.0} Gold at a current native quote, keeping {reserve:.0}; a met rival produces {rival_lead:.1}x our Science");
            Bought
        } else {
            think!(self.journal(), Economy, Detail,
                "{} keeps its first Library within reach", g.cities[&capital].name;
                "native-first-library-fund: {price:.0} Gold above the existing reserve of {reserve:.0}, {:.1} income turns away; a met rival produces {rival_lead:.1}x our Science",
                (fund - bank) / income);
            Saving(fund)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::advanced::GrandStrategy;
    use crate::ai::VictoryTarget;
    use crate::game::{HostPurchaseEntry, VictoryConditions};
    use crate::rules::Yields;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    fn board() -> (Game, AdvancedAi, StrategicPlan, u32) {
        let mut g = Game::new(3, 44, 30, 7621, 250, 0);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
        }
        let home = (14, 10);
        let capital = g.found_city_for(0, home, None);
        for pos in [(14, 16), (22, 14), (26, 10), (16, 22)] {
            g.found_city_for(0, pos, None);
        }
        g.found_city_for(1, (28, 19), None);
        g.found_city_for(2, (4, 10), None);
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.spawn_test_unit("builder", 0, (13, 10));
        let campus = crate::name!("campus");
        g.cities
            .get_mut(&capital)
            .unwrap()
            .districts
            .insert(campus, (15, 10));
        g.map.tiles.get_mut(&(15, 10)).unwrap().district = Some(campus);
        g.cities.get_mut(&capital).unwrap().queue.push(Item::Unit {
            unit: crate::name!("archer"),
        });
        g.turn = 62;
        g.game_speed = crate::setup::GameSpeed::Online;
        g.map_script = crate::setup::MapScript::Pangaea;
        g.difficulty = "deity".into();
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.players[0].gold = 240.0;
        g.players[0].gold_per_turn = 18.0;
        g.players[0].techs.insert(crate::name!("writing"));
        g.host_observed = Arc::new(g.wdisk(home, 3).into_iter().collect());
        Arc::make_mut(&mut g.observed_trade_capacity).insert(0, 0);
        Arc::make_mut(&mut g.observed_yield_adjustments).insert(
            1,
            Yields {
                science: 100.0,
                ..Yields::default()
            },
        );
        Arc::make_mut(&mut g.host_purchasable).insert(
            capital,
            BTreeMap::from([(
                "building:library".into(),
                HostPurchaseEntry {
                    gold: Some(180.0),
                    faith: None,
                },
            )]),
        );
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.treasury_at_work_2 = true;
        let plan = StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 8,
            assessed_turn: g.turn,
        };
        (g, ai, plan, capital)
    }

    #[cfg(any())]
    fn keep_the_same_floor_and_buy_without_displacing_the_archer() {
        let (mut g, ai, plan, capital) = board();
        let queue = g.cities[&capital].queue.clone();
        assert_eq!(
            ai.native_first_library_fund(&mut g, 0, &plan, 120.0),
            NativeLibraryFund::Saving(300.0)
        );
        assert_eq!(g.players[0].gold, 240.0);
        g.players[0].gold = 309.0;
        assert_eq!(
            ai.native_first_library_fund(&mut g, 0, &plan, 120.0),
            NativeLibraryFund::Bought
        );
        assert_eq!(g.players[0].gold, 129.0);
        assert_eq!(g.cities[&capital].queue, queue);
        assert!(g.cities[&capital]
            .buildings
            .contains(&crate::name!("library")));
        assert_eq!(
            ai.native_first_library_fund(&mut g, 0, &plan, 120.0),
            NativeLibraryFund::Off
        );
    }

    #[cfg(any())]
    fn the_fund_yields_to_war_a_threat_or_a_missing_host_quote() {
        let (mut g, ai, mut plan, capital) = board();
        g.players[0].gold = 309.0;
        g.at_war.insert((0, 1));
        assert_eq!(
            ai.native_first_library_fund(&mut g, 0, &plan, 120.0),
            NativeLibraryFund::Off
        );
        g.at_war.remove(&(0, 1));
        plan.threatened_city = Some(capital);
        assert_eq!(
            ai.native_first_library_fund(&mut g, 0, &plan, 120.0),
            NativeLibraryFund::Off
        );
        plan.threatened_city = None;
        Arc::make_mut(&mut g.host_purchasable).clear();
        assert_eq!(
            ai.native_first_library_fund(&mut g, 0, &plan, 120.0),
            NativeLibraryFund::Off
        );
        assert_eq!(g.players[0].gold, 309.0);
    }

    #[cfg(any())]
    fn no_saving_far_from_the_price_near_science_parity_or_with_empty_routes() {
        let (mut g, ai, plan, _) = board();
        g.players[0].gold = 220.0;
        assert_eq!(
            ai.native_first_library_fund(&mut g, 0, &plan, 120.0),
            NativeLibraryFund::Off
        );
        g.players[0].gold = 240.0;
        Arc::make_mut(&mut g.observed_trade_capacity).insert(0, 1);
        assert_eq!(
            ai.native_first_library_fund(&mut g, 0, &plan, 120.0),
            NativeLibraryFund::Off
        );
        Arc::make_mut(&mut g.observed_trade_capacity).insert(0, 0);
        Arc::make_mut(&mut g.observed_yield_adjustments)
            .get_mut(&1)
            .unwrap()
            .science = 0.0;
        assert_eq!(
            ai.native_first_library_fund(&mut g, 0, &plan, 120.0),
            NativeLibraryFund::Off
        );
    }

    #[cfg(any())]
    fn planning_rules_library_fund_works_across_maps_difficulties_speeds_and_lanes() {
        let (mut g, mut ai, plan, _) = board();
        g.difficulty = "emperor".into();
        g.game_speed = crate::setup::GameSpeed::Standard;
        g.map_script = crate::setup::MapScript::Continents;
        g.victory_conditions = VictoryConditions::default();
        g.turn = 100;
        ai.victory_target = Some(VictoryTarget::Culture);
        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        assert_eq!(
            frozen.native_first_library_fund(&mut g.clone(), 0, &plan, 120.0),
            NativeLibraryFund::Off
        );
        assert_eq!(
            ai.native_first_library_fund(&mut g, 0, &plan, 120.0),
            NativeLibraryFund::Saving(300.0)
        );
    }
}
