//! `trade-routes-price-full-yields`: complete Civ VI trade-route valuation for
//! `trade_route_destination_value_from` across all victory lanes.
//!
//! **Why (`src/ai/advanced.rs:trade_route_destination_value_from` vs
//! `src/game/city/yield_sources.rs:add_trade_route_yields`).**
//! 1. Whenever the host's live `observed_route_options` quote is absent (every
//!    simulated game and every cross-origin candidate), `trade_route_destination_value_from`
//!    falls back to `Game::trade_route_yields(pid, dest)` — which returns ONLY
//!    base destination district yields + Portugal Feitoria + Great Person
//!    strategic gold. It is completely blind to the largest Civ VI trade-route
//!    multipliers that `add_trade_route_yields` actually pays every turn:
//!    - **Democracy** (`+4 Food, +4 Production` to Allies & Suzerain City-States)
//!      and **Wisselbanken** (`+2 Food, +2 Production` to Allies & Suzerain
//!      City-States) — up to **`+6 Food, +6 Production` per route**!
//!    - **Collectivization** (`+4 Food, +2 Production` Domestic) and
//!      **Isolationism** (`+2 Food, +2 Production` same-continent Domestic).
//!    - **E-Commerce** (`+2 Production, +5 Gold` International), **Trade
//!      Confederation** (`+1 Science, +1 Culture`), **Market Economy**
//!      (`+2 Science, +2 Culture, +1 Gold` per destination Luxury/Strategic),
//!      **Caravansaries / Triangular Trade / Merchant Confederation**.
//!    - **Reform the Coinage** Golden Age (`+3 Gold` per specialty district in
//!      the foreign destination).
//!    - **Kumasi** (`+2 Culture, +1 Gold` per specialty district in origin on
//!      City-State routes), **Hunza** (`+1 Gold` per 5 tiles), **Venice**
//!      (`+1 Gold` per destination Luxury).
//!    - **University of Sankore**, **Great Zimbabwe**, **Torre de Belem**, and
//!      existing **Trading Post** Gold (`+1`, or `+2` with Bandar Brunei).
//! 2. Even on live boards (where `observed_route_options` already reflects
//!    those yields), `trade_route_destination_value_from` only rewards shaving
//!    build turns for Spaceports/Space Projects (`science_trade.rs`), ignoring
//!    Production-starved cities actively constructing high-value **Wonders,
//!    Districts, Workshops, Factories, or Power Plants** across all lanes, and
//!    ignores the long-term Trading Post network value of opening a peaceful
//!    international route to a new destination city.
//!
//! **What the gene does (100% Civ VI ruleset-legal, zero hidden info).**
//! - Hooks via one additive call in `trade_route_destination_value_from`.
//! - When `!observed`, computes the exact missing route-yield delta from our
//!   own government, policies, suzerain bonuses, Golden Age dedication, origin
//!   wonders, destination public city state, and our own Trading Post ledger,
//!   and prices it at `self.yield_value(extra, strategy)`.
//! - On both live and simulated boards, adds:
//!   1. A bounded build-turn-shaving bonus (capped at `28.0`) when `origin` is
//!      loyal, unattacked, solvent, and actively constructing a Wonder,
//!      District, Workshop, Factory, or Power Plant (skipping Spaceports/launch
//!      projects when `trade_production_to_launch` is already on so there is
//!      never double-counting).
//!   2. A modest `+6.0` network bonus for establishing a new Trading Post in a
//!      peaceful foreign city we have not traded to yet.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use crate::rules::Yields;

/// Maximum bonus for shaving turns off an active Wonder, District, or
/// Industrial build at the route's origin city.
const ACTIVE_BUILD_PRODUCTION_CAP: f64 = 28.0;

/// Bonus for establishing our first Trading Post in a peaceful foreign city
/// (permanent +1 Gold pass-through waypoint and extended trade range).
const NEW_TRADING_POST_BONUS: f64 = 6.0;

impl AdvancedAi {
    fn is_suzerain_of_named(g: &Game, pid: usize, city_state: &str) -> bool {
        g.players.iter().any(|p| {
            p.alive && p.is_city_state() && p.civ == city_state && g.suzerain_of(p.id) == Some(pid)
        })
    }

    fn is_allied_or_suzerain_partner(g: &Game, pid: usize, dest_owner: usize) -> bool {
        g.alliance_with(pid, dest_owner).is_some()
            || g.players
                .get(dest_owner)
                .is_some_and(|p| p.is_city_state() && g.suzerain_of(dest_owner) == Some(pid))
    }

    fn same_known_continent(g: &Game, a: Pos, b: Pos) -> bool {
        match (
            g.map.get(a).and_then(|tile| tile.continent),
            g.map.get(b).and_then(|tile| tile.continent),
        ) {
            (Some(ca), Some(cb)) => ca == cb,
            _ => false,
        }
    }

    /// Exact missing route-yield delta that `Game::add_trade_route_yields` pays
    /// on top of `Game::trade_route_yields(pid, dest.id)` (used when the host
    /// has not provided `observed_route_options`).
    pub(super) fn unmodeled_trade_route_yields(
        g: &Game,
        pid: usize,
        origin: Option<u32>,
        dest: &crate::game::City,
    ) -> Yields {
        let mut extra = Yields::default();
        let domestic = dest.owner == pid;
        let origin_city = origin
            .and_then(|id| g.cities.get(&id))
            .filter(|c| c.owner == pid);

        // 1. Common route policies (Caravansaries, Triangular Trade, etc.).
        extra.gold += g.policy_effect(pid, "trade_gold");
        extra.food += g.policy_effect(pid, "trade_food");
        extra.production += g.policy_effect(pid, "trade_production");
        extra.faith += g.policy_effect(pid, "trade_faith");

        // 2. Domestic vs International policy bonuses.
        if domestic {
            extra.food += g.policy_effect(pid, "domestic_trade_food");
            extra.production += g.policy_effect(pid, "domestic_trade_production");
            extra.gold += g.policy_effect(pid, "domestic_trade_gold");
            if let Some(orig) = origin_city {
                if Self::same_known_continent(g, orig.pos, dest.pos) {
                    extra.food += g.policy_effect(pid, "domestic_same_continent_trade_food");
                    extra.production +=
                        g.policy_effect(pid, "domestic_same_continent_trade_production");
                }
            }
        } else {
            extra.gold += g.policy_effect(pid, "international_trade_gold");
            extra.production += g.policy_effect(pid, "international_trade_production");
            extra.culture += g.policy_effect(pid, "international_trade_culture");
            extra.science += g.policy_effect(pid, "international_trade_science");

            let lux_gold = g.policy_effect(pid, "international_luxury_gold");
            let strat_gold = g.policy_effect(pid, "international_strategic_gold");
            let has_venice = Self::is_suzerain_of_named(g, pid, "Venice");
            let torre_lux = origin_city
                .filter(|c| c.wonders.contains_key(&crate::name!("torre_de_belem")))
                .and_then(|_| g.rules.wonders.get("torre_de_belem"))
                .and_then(|w| w.effects.get("origin_international_luxury_gold").copied())
                .unwrap_or(0.0);
            if lux_gold != 0.0 || strat_gold != 0.0 || has_venice || torre_lux != 0.0 {
                let (mut lux_n, mut strat_n) = (0usize, 0usize);
                for pos in &dest.owned_tiles {
                    if let Some(res) = g.map.get(*pos).and_then(|t| t.resource) {
                        if let Some(spec) = g.rules.resources.get_interned(res) {
                            match spec.class.as_str() {
                                "luxury" => lux_n += 1,
                                "strategic" => strat_n += 1,
                                _ => {}
                            }
                        }
                    }
                }
                extra.gold += (lux_gold + torre_lux + if has_venice { 1.0 } else { 0.0 })
                    * lux_n as f64
                    + strat_gold * strat_n as f64;
            }

            // Reform the Coinage Golden Age: +3 Gold per specialty district.
            let player = &g.players[pid];
            if matches!(player.age.as_str(), "golden" | "heroic")
                && player.dedications.contains("reform_the_coinage")
            {
                extra.gold += 3.0 * g.city_specialty_district_count(dest) as f64;
            }

            // City-state route policies, emergencies, and Kumasi Suzerain bonus.
            if g.players
                .get(dest.owner)
                .is_some_and(|owner| owner.is_city_state())
            {
                extra.gold += g.policy_effect(pid, "city_state_route_gold");
                extra.gold += player
                    .counters
                    .get("emergency_city_state_route_gold")
                    .copied()
                    .unwrap_or(0) as f64;
                if let Some(orig) = origin_city {
                    if Self::is_suzerain_of_named(g, pid, "Kumasi") {
                        let spec_count = g.city_specialty_district_count(orig) as f64;
                        extra.culture += 2.0 * spec_count;
                        extra.gold += spec_count;
                    }
                }
            }

            // Existing Trading Post at destination (+1 Gold, or +2 with Bandar Brunei).
            let post_key = format!("trading_post_city:{}", dest.id);
            if player.counters.get(post_key.as_str()).copied().unwrap_or(0) > 0 {
                extra.gold += if Self::is_suzerain_of_named(g, pid, "Bandar Brunei") {
                    2.0
                } else {
                    1.0
                };
            }
        }

        // 3. Hunza distance Gold & Great Zimbabwe origin Bonus-resource Gold.
        if let Some(orig) = origin_city {
            if Self::is_suzerain_of_named(g, pid, "Hunza") {
                extra.gold += (g.wdist(orig.pos, dest.pos) / 5) as f64;
            }
            if orig.wonders.contains_key(&crate::name!("great_zimbabwe")) {
                if let Some(spec) = g.rules.wonders.get("great_zimbabwe") {
                    let range = spec
                        .effects
                        .get("origin_route_bonus_resource_range")
                        .copied()
                        .unwrap_or(0.0) as i32;
                    let per_res = spec
                        .effects
                        .get("origin_route_bonus_resource_gold")
                        .copied()
                        .unwrap_or(0.0);
                    if range > 0 && per_res > 0.0 {
                        let bonus_n = orig
                            .owned_tiles
                            .iter()
                            .filter(|&&pos| g.wdist(orig.pos, pos) <= range)
                            .filter(|&&pos| {
                                g.map
                                    .get(pos)
                                    .and_then(|t| t.resource)
                                    .and_then(|r| g.rules.resources.get_interned(r))
                                    .is_some_and(|r| r.class == "bonus")
                            })
                            .count() as f64;
                        extra.gold += per_res * bonus_n;
                    }
                }
            }
        }

        // 4. University of Sankore at destination.
        if dest
            .wonders
            .contains_key(&crate::name!("university_of_sankore"))
        {
            if let Some(spec) = g.rules.wonders.get("university_of_sankore") {
                if domestic {
                    extra.faith += spec
                        .effects
                        .get("domestic_route_city_faith")
                        .copied()
                        .unwrap_or(0.0);
                } else {
                    extra.science += spec
                        .effects
                        .get("incoming_foreign_route_science")
                        .copied()
                        .unwrap_or(0.0);
                    extra.gold += spec
                        .effects
                        .get("incoming_foreign_route_gold")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
        }

        // 5. Government & Wisselbanken trade yields (Democracy +4F/+4P,
        //    Wisselbanken +2F/+2P to Allies & Suzerain City-States!).
        let gov = g.gov_effects(pid);
        extra.food += gov.trade_food;
        extra.production += gov.trade_production;
        if Self::is_allied_or_suzerain_partner(g, pid, dest.owner) {
            extra.food += gov.allied_suzerain_trade_food;
            extra.production += gov.allied_suzerain_trade_production;
            extra.food += g.policy_effect(pid, "allied_suzerain_trade_food");
            extra.production += g.policy_effect(pid, "allied_suzerain_trade_production");
        }

        extra
    }

    fn active_high_value_build_item(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let city = g.cities.get(&cid)?;
        let item = city.queue.first()?;
        // Avoid double-counting `trade-production-to-launch` on Spaceports /
        // launch projects when that gene is already active.
        if self.trade_production_to_launch
            && Self::city_building_spaceport_or_launch(g, pid, cid).is_some()
        {
            return None;
        }
        let qualifies = match item {
            Item::Wonder { .. } => true,
            Item::District { district, .. } => {
                g.rules
                    .districts
                    .get_interned(*district)
                    .is_some_and(|spec| spec.specialty)
                    || matches!(
                        g.district_family(*district).as_str(),
                        "aqueduct" | "dam" | "spaceport"
                    )
            }
            Item::Building { building } => matches!(
                building.as_str(),
                "workshop"
                    | "factory"
                    | "coal_power_plant"
                    | "oil_power_plant"
                    | "nuclear_power_plant"
                    | "hydroelectric_dam"
                    | "shipyard"
            ),
            _ => false,
        };
        (qualifies && g.can_produce(pid, cid, item)).then(|| item.clone())
    }

    /// Full trade-route yield parity (when `!observed`) plus active-build
    /// Production acceleration and new-Trading-Post investment bonus.
    /// Exact `0.0` with the gene off.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn trade_route_full_yield_and_build_premium(
        &self,
        g: &Game,
        pid: usize,
        origin: Option<u32>,
        dest: &crate::game::City,
        strategy: GrandStrategy,
        observed: bool,
        base_yields: Yields,
    ) -> f64 {
        if !self.trade_routes_price_full_yields
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return 0.0;
        }

        let mut bonus = 0.0;
        let extra = if observed {
            Yields::default()
        } else {
            Self::unmodeled_trade_route_yields(g, pid, origin, dest)
        };
        if !observed {
            bonus += self.yield_value(extra, strategy);
        }

        // Active Wonder / District / Industrial build-turn shaving from route
        // Production across every lane (live and simulated alike).
        let effective_prod = (base_yields.production + extra.production).max(0.0);
        let n_cities = g.player_city_ids(pid).len();
        let solvent = g.players[pid].gold_per_turn >= -0.5
            || g.players[pid].gold >= 100.0 + 25.0 * n_cities as f64;
        if effective_prod > 0.0 && solvent {
            if let Some(orig_id) = origin {
                if let Some(orig) = g.cities.get(&orig_id) {
                    if orig.owner == pid
                        && orig.loyalty >= 76.0
                        && (orig.last_attacked == 0
                            || g.turn.saturating_sub(orig.last_attacked) > 4)
                    {
                        if let Some(item) = self.active_high_value_build_item(g, pid, orig_id) {
                            let prod = g.city_yields(orig_id).production;
                            let mult = g.item_prod_mult(pid, orig_id, Some(&item));
                            let remaining = g.item_remaining_cost_for_city(pid, orig_id, &item);
                            if prod > 0.0 && mult > 0.0 && remaining > 0.0 {
                                let horizon = g.game_speed.scale(30.0).min(if g.max_turns > 0 {
                                    g.max_turns.saturating_sub(g.turn) as f64
                                } else {
                                    f64::INFINITY
                                });
                                let (without, with) = if let Some(turns) = g
                                    .host_production_turns(orig_id, &item)
                                    .filter(|t| t.is_finite() && *t > 0.0)
                                {
                                    (
                                        turns.ceil(),
                                        (turns * prod / (prod + effective_prod)).ceil(),
                                    )
                                } else {
                                    (
                                        (remaining / (prod * mult)).ceil(),
                                        (remaining / ((prod + effective_prod) * mult)).ceil(),
                                    )
                                };
                                if with <= horizon {
                                    let saved = (without.min(horizon) - with).max(0.0);
                                    bonus += (saved / g.game_speed.scale(1.0) * 3.0)
                                        .min(ACTIVE_BUILD_PRODUCTION_CAP);
                                }
                            }
                        }
                    }
                }
            }
        }

        // Establishing a new Trading Post in a peaceful foreign city builds
        // permanent pass-through Gold and extends trade reach.
        if dest.owner != pid && !g.is_at_war(pid, dest.owner) {
            let post_key = format!("trading_post_city:{}", dest.id);
            if g.players[pid]
                .counters
                .get(post_key.as_str())
                .copied()
                .unwrap_or(0)
                <= 0
            {
                bonus += NEW_TRADING_POST_BONUS;
            }
        }

        bonus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trade_fixture() -> (Game, u32, u32, u32, u32) {
        let mut g = Game::new_full(4, 36, 24, 942_101, 250, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: s0 }).unwrap();
        let origin = g.player_city_ids(0)[0];
        let own_hub = g.found_city_for(0, crate::hex::offset_to_axial(12, 10), None);
        let ally_city = g.found_city_for(1, crate::hex::offset_to_axial(18, 10), None);
        let neutral_city = g.found_city_for(2, crate::hex::offset_to_axial(22, 12), None);
        // Make player 3 a City-State so we can test Suzerain bonuses too.
        g.players[3].is_minor = true;
        g.players[3].civ = "Kumasi".to_string();
        let cs_city = g.found_city_for(3, crate::hex::offset_to_axial(16, 14), None);

        // Give neutral city a Commercial Hub + Harbor so base foreign Gold is
        // higher than the ally's bare city before Democracy/Wisselbanken.
        crate::game::install_test_district(&mut g, neutral_city, "commercial_hub");
        crate::game::install_test_district(&mut g, own_hub, "industrial_zone");
        g.players[0].met.insert(1);
        g.players[0].met.insert(2);
        g.players[0].met.insert(3);
        g.players[0].gold = 500.0;
        g.players[0].gold_per_turn = 40.0;
        g.board_written();
        let _ = cs_city;
        (g, origin, own_hub, ally_city, neutral_city)
    }

    #[test]
    fn off_by_default_adds_zero_premium() {
        let (mut g, origin, _own_hub, ally_city, _neutral) = trade_fixture();
        g.players[0].government = Some("democracy".to_string());
        g.players[0].policies.insert(crate::name!("wisselbanken"));
        g.players[0].alliances.insert(
            1,
            crate::game::AllianceState {
                kind: "economic".to_string(),
                level: 1,
                points: 0.0,
                ends: 200,
            },
        );
        let ai = AdvancedAi::new();
        let base = g.trade_route_yields(0, ally_city);
        assert_eq!(
            ai.trade_route_full_yield_and_build_premium(
                &g,
                0,
                Some(origin),
                &g.cities[&ally_city],
                GrandStrategy::Science,
                false,
                base,
            ),
            0.0
        );
    }

    #[test]
    fn democracy_and_wisselbanken_lift_ally_route_above_richer_unallied_city() {
        let (mut g, origin, _own_hub, ally_city, neutral_city) = trade_fixture();
        g.players[0].government = Some("democracy".to_string());
        g.players[0].policies.insert(crate::name!("wisselbanken"));
        // Already have a trading post at both cities so the post bonus cancels.
        g.players[0]
            .counters
            .insert(format!("trading_post_city:{ally_city}"), 1);
        g.players[0]
            .counters
            .insert(format!("trading_post_city:{neutral_city}"), 1);
        // Existing route to ally so the first-route +45 XP bonus doesn't decide it.
        g.routes.push(crate::game::TradeRoute {
            owner: 0,
            origin,
            dest: ally_city,
            ends: 100,
        });
        g.players[0].alliances.insert(
            1,
            crate::game::AllianceState {
                kind: "research".to_string(),
                level: 1,
                points: 0.0,
                ends: 200,
            },
        );
        g.board_written();

        let mut on = AdvancedAi::new();
        on.enable_trade_routes_price_full_yields();
        let off = AdvancedAi::new();

        let off_ally = off.trade_route_destination_value_from(
            &g,
            0,
            Some(origin),
            &g.cities[&ally_city],
            GrandStrategy::Science,
        );
        let off_neutral = off.trade_route_destination_value_from(
            &g,
            0,
            Some(origin),
            &g.cities[&neutral_city],
            GrandStrategy::Science,
        );
        let on_ally = on.trade_route_destination_value_from(
            &g,
            0,
            Some(origin),
            &g.cities[&ally_city],
            GrandStrategy::Science,
        );
        let on_neutral = on.trade_route_destination_value_from(
            &g,
            0,
            Some(origin),
            &g.cities[&neutral_city],
            GrandStrategy::Science,
        );

        assert!(
            on_ally - off_ally > 20.0,
            "Democracy (+4F/+4P) + Wisselbanken (+2F/+2P) should strongly lift ally route: off={off_ally:.1}, on={on_ally:.1}"
        );
        assert!(
            on_ally > on_neutral + 15.0,
            "Allied Democracy+Wisselbanken route ({on_ally:.1}) must decisively beat unallied Hub city ({on_neutral:.1}; off was {off_ally:.1} vs {off_neutral:.1})"
        );
    }

    #[test]
    fn collectivization_lifts_domestic_route_and_wonder_queue_awards_turn_shaving() {
        let (mut g, origin, own_hub, _ally, neutral_city) = trade_fixture();
        g.players[0]
            .policies
            .insert(crate::name!("collectivization"));
        g.players[0].techs.insert(crate::name!("masonry"));
        g.players[0].civics.insert(crate::name!("games_recreation"));
        let wonder_pos = g.nbrs(g.cities[&origin].pos)[0];
        let colosseum = Item::Wonder {
            wonder: crate::name!("pyramids"),
            pos: wonder_pos,
        };
        g.cities.get_mut(&origin).unwrap().queue = vec![colosseum];
        g.board_written();

        let mut on = AdvancedAi::new();
        on.enable_trade_routes_price_full_yields();
        let off = AdvancedAi::new();

        let off_dom = off.trade_route_destination_value_from(
            &g,
            0,
            Some(origin),
            &g.cities[&own_hub],
            GrandStrategy::Expansion,
        );
        let on_dom = on.trade_route_destination_value_from(
            &g,
            0,
            Some(origin),
            &g.cities[&own_hub],
            GrandStrategy::Expansion,
        );
        let on_for = on.trade_route_destination_value_from(
            &g,
            0,
            Some(origin),
            &g.cities[&neutral_city],
            GrandStrategy::Expansion,
        );
        assert!(
            on_dom > off_dom + 12.0,
            "Collectivization (+4F/+2P) should strongly lift domestic route: off={off_dom:.1}, on={on_dom:.1}"
        );
        assert!(
            on_dom > on_for,
            "Collectivization domestic hub route ({on_dom:.1}) should beat unallied foreign route ({on_for:.1})"
        );
    }
}
