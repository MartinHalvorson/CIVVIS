//! `saved-envoys-work-the-takeover`: a dividend save is placed toward the
//! city-state it is waiting for.
//!
//! With `envoy-building-dividends` on, `advanced_envoys` prices a city-state
//! only by a 1/3/6 type-bonus package or a takeover the pool on hand can
//! finish. When none is affordable it logs "Saving envoys for a paying
//! threshold" and keeps the pool. A save has no end condition: on a board of
//! two or three met city-states, each already giving its 1-Envoy bonus,
//! each held by a rival with 6-15 Envoys, and the 3- and 6-tier buildings
//! not built, nothing is ever affordable, and the pool waits for the rest of
//! the game.
//!
//! Live T7/T11 games: civvis-t7-20261204T172312Z (Lv 8) logged the
//! save 211 times from t49 to t167 and ended with 6 Envoys unplaced, its
//! board Brussels 15/13 (ours), Taruga 3/13 and Lahore 2/10;
//! civvis-t11-20261204T235538Z (Lv 6) logged it 217 times from t61 to t211,
//! with Buenos Aires 6/11 one pool short of a takeover at the end.
//!
//! An Envoy placed stays placed, so placing it now on the city-state the
//! save would have finished first reaches the same delegation sooner and
//! leaves nothing idle. With the gene on, a city-state with no affordable
//! package is ranked by its nearest paying step (a type bonus that pays with
//! the buildings standing, or a takeover) within `SAVED_ENVOY_HORIZON`
//! Envoys, nearest first, the shipped scorer breaking ties. Every affordable
//! package still outranks it. A city-state already securely ours or shared
//! by an allied Suzerain is never worked: when nothing else is open the seat
//! still saves. Off by default, a no-op without `envoy-building-dividends`.
//!
//! **The bank does not hold a worked envoy.** `bank-envoys` is fixed on in
//! every seat, live and simulated. It keeps up to six envoys while the best
//! score is negative, and every work encoding is negative, so it banked
//! nearly every envoy this gene had chosen a place for. Over 101 six-player
//! live games of 2026-12-20 to 22 an envoy was carried from one turn to the
//! next on 4,126 turns (41 a game), and two of those games replayed logged
//! "Banking" on 23 and 32 first frames and "Working toward" on none, with
//! best scores like -2921 (three envoys away). Four simulated games logged
//! "Banking" 311 times. `advanced_envoys` now asks `saved_envoy_work_chosen`
//! before it banks.

use super::*;

/// The largest pool a save is allowed to be waiting for. A takeover further
/// away than this is not worked.
pub(super) const SAVED_ENVOY_HORIZON: i64 = 24;

/// One step of distance in the work encoding; the shipped score breaks ties
/// inside a step.
const WORK_STEP: i64 = 1_000;

/// Below every work encoding: a city-state that is not worked.
const NOT_WORKED: i64 = -(SAVED_ENVOY_HORIZON + 2) * WORK_STEP;

/// Mild discount on multi-turn permanent building-dividend tiers
/// (1/3/6) that need more Envoys than are currently in hand, so an
/// immediately-completing package still finishes first while high-yield
/// Library/University/Research Lab/Museum/Factory tiers outbid low-value
/// 1-Envoy openings and contested non-core takeovers.
const MULTI_TURN_TIER_DISCOUNT: f64 = 0.85;

/// Minimum permanent yield/turn from a future tier-3 or tier-6 city-state
/// threshold before investing multi-turn Envoys ahead of an immediate 1-Envoy
/// opening elsewhere.
const MULTI_TURN_MIN_SCIENCE_YIELD: f64 = 4.0;
const MULTI_TURN_MIN_LANE_YIELD: f64 = 4.0;
const MULTI_TURN_MIN_INDUSTRIAL_YIELD: f64 = 2.0;

impl AdvancedAi {
    /// Permanent building-dividend score per Envoy for the best paying type
    /// threshold (`3` or `6` Envoys) reachable within `6 - mine` placements.
    /// Active under `envoy-building-dividends` on peaceful `victory_planning`
    /// seats (and on legacy controllers when `saved-envoys-work-the-takeover`
    /// is enabled).
    pub(super) fn multi_turn_tier_dividend(
        &self,
        g: &Game,
        pid: usize,
        minor: usize,
        strategy: GrandStrategy,
    ) -> i64 {
        if !self.envoy_building_dividends && !self.saved_envoys_invest_in_industrial_tiers {
            return 0;
        }
        let all_lanes = self.plays_planning_rules();
        let active_tier = self.saved_envoys_work_the_takeover
            || all_lanes
            || self.saved_envoys_invest_in_industrial_tiers;
        if !active_tier || g.at_war_with_a_major(pid) {
            return 0;
        }
        let kind = g.cs_type(&g.players[minor].civ);
        let target = self.active_victory_target(g);
        let is_science = strategy == GrandStrategy::Science
            || target == Some(VictoryTarget::Science)
            || self.science_endgame_lane_committed(g, pid);
        let kind_ok = if self.saved_envoys_invest_in_industrial_tiers && kind == "industrial" {
            true
        } else if all_lanes {
            match kind {
                "scientific" => is_science || target != Some(VictoryTarget::Religion),
                "cultural" => {
                    strategy == GrandStrategy::Culture || target == Some(VictoryTarget::Culture)
                }
                "industrial" => {
                    matches!(
                        strategy,
                        GrandStrategy::Science | GrandStrategy::Culture | GrandStrategy::Expansion
                    ) || matches!(
                        target,
                        Some(
                            VictoryTarget::Science
                                | VictoryTarget::Culture
                                | VictoryTarget::Score
                                | VictoryTarget::Domination
                        )
                    )
                }
                "religious" => {
                    strategy == GrandStrategy::Religion || target == Some(VictoryTarget::Religion)
                }
                _ => false,
            }
        } else {
            is_science && kind == "scientific"
        };
        if !kind_ok {
            return 0;
        }
        let mine = g.envoys_at(pid, minor);
        if mine >= 6 {
            return 0;
        }
        let pool = g.players[pid].envoys_free;
        let horizon = (6 - mine).max(pool);
        if horizon <= pool {
            return 0;
        }
        let min_yield = if self.saved_envoys_invest_in_industrial_tiers && kind == "industrial" {
            MULTI_TURN_MIN_INDUSTRIAL_YIELD
        } else if all_lanes && kind == "scientific" && !is_science {
            6.0
        } else if kind == "scientific" {
            MULTI_TURN_MIN_SCIENCE_YIELD
        } else {
            MULTI_TURN_MIN_LANE_YIELD
        };
        g.envoy_investment_options_within(pid, minor, horizon)
            .into_iter()
            .filter(|&(placements, count, yields)| {
                let primary = match kind {
                    "scientific" => yields.science,
                    "cultural" => yields.culture,
                    "industrial" => yields.production,
                    "religious" => yields.faith,
                    _ => 0.0,
                };
                count <= 6 && placements > pool && primary >= min_yield
            })
            .filter_map(|(placements, _, yields)| {
                let economic = self.yield_value(yields, strategy) * 14.0;
                (economic > 0.0).then(|| {
                    (economic * MULTI_TURN_TIER_DISCOUNT / placements as f64).round() as i64
                })
            })
            .max()
            .unwrap_or(0)
    }

    /// Additional empire-wide Suzerain multiplier value (in `yield_value * 14`
    /// units) for Geneva (+15% empire Science while at peace with all majors)
    /// and Kilwa Kisiwani (+15% local yield on the 1st Suzerainty of a type,
    /// +15% empire-wide on the 2nd).
    pub(super) fn envoy_suzerain_multiplier_bonus(
        &self,
        g: &Game,
        pid: usize,
        minor: usize,
        strategy: GrandStrategy,
    ) -> f64 {
        let mut bonus = 0.0;
        let is_geneva = g.players[minor].civ == "Geneva" && !g.at_war_with_a_major(pid);
        let has_kilwa = g.cities.player_has_any_wonder(pid)
            && g.player_city_ids(pid)
                .into_iter()
                .any(|cid| g.cities[&cid].wonder_works(&crate::name!("kilwa_kisiwani")));
        if !is_geneva && !has_kilwa {
            return 0.0;
        }
        let _memo = g.query_memo();
        let cids = g.player_city_ids(pid);
        if is_geneva {
            let empire_science: f64 = cids.iter().map(|&cid| g.city_yields(cid).science).sum();
            bonus += self.yield_value(
                Yields {
                    science: empire_science * 0.15,
                    ..Yields::default()
                },
                strategy,
            ) * 14.0;
        }
        if has_kilwa {
            let kind = g.cs_type(&g.players[minor].civ);
            if matches!(kind, "scientific" | "cultural" | "trade" | "religious")
                || (self.saved_envoys_invest_in_industrial_tiers && kind == "industrial")
            {
                let other_same_type = g
                    .players
                    .iter()
                    .filter(|other| {
                        other.id != minor
                            && other.alive
                            && other.is_city_state()
                            && g.suzerain_of(other.id) == Some(pid)
                            && g.cs_type(&other.civ) == kind
                    })
                    .count();
                let mut gain = Yields::default();
                let add_kind = |target: &mut Yields, y: Yields| match kind {
                    "scientific" => target.science += y.science * 0.15,
                    "cultural" => target.culture += y.culture * 0.15,
                    "trade" => target.gold += y.gold * 0.15,
                    "religious" => target.faith += y.faith * 0.15,
                    "industrial" => target.production += y.production * 0.15,
                    _ => {}
                };
                if other_same_type == 0 {
                    if let Some(&kilwa_cid) = cids
                        .iter()
                        .find(|&&cid| g.cities[&cid].wonder_works(&crate::name!("kilwa_kisiwani")))
                    {
                        add_kind(&mut gain, g.city_yields(kilwa_cid));
                    }
                } else if other_same_type == 1 {
                    for &cid in &cids {
                        add_kind(&mut gain, g.city_yields(cid));
                    }
                }
                bonus += self.yield_value(gain, strategy) * 14.0;
            }
        }
        bonus
    }

    /// The dividend score of one city-state with the gene's ranking applied.
    /// `saved` is the shipped dividend score, `shipped` the scorer without
    /// dividends, `settled` a city-state securely ours or shared by an ally,
    /// `distance` the placements to its nearest paying step within the
    /// horizon. Exactly `saved` with the gene off or when
    /// `saved` already pays.
    pub(super) fn saved_envoy_work_score(
        &self,
        saved: i64,
        shipped: i64,
        settled: bool,
        distance: impl FnOnce() -> Option<i64>,
    ) -> i64 {
        if !self.saved_envoys_work_the_takeover || saved > 0 {
            return saved;
        }
        if settled {
            return NOT_WORKED;
        }
        Self::saved_envoy_work_encoding(distance(), shipped)
    }

    /// Nearest step first (always negative, above `NOT_WORKED`).
    pub(super) fn saved_envoy_work_encoding(distance: Option<i64>, shipped: i64) -> i64 {
        let Some(distance) = distance else {
            return NOT_WORKED;
        };
        let tie = shipped.clamp(1 - WORK_STEP / 2, WORK_STEP / 2 - 1);
        -distance.clamp(1, SAVED_ENVOY_HORIZON) * WORK_STEP + tie
    }

    /// Whether the chosen target's score is a work encoding, so the save is
    /// placed. Always false with the gene off.
    pub(super) fn saved_envoy_work_chosen(&self, score: i64) -> bool {
        self.saved_envoys_work_the_takeover && score < 0 && score > NOT_WORKED
    }

    /// The shipped score to print for a worked placement.
    pub(super) fn saved_envoy_work_shown_score(&self, score: i64) -> i64 {
        if self.saved_envoy_work_chosen(score) {
            let tie = score.rem_euclid(WORK_STEP);
            if tie >= WORK_STEP / 2 {
                tie - WORK_STEP
            } else {
                tie
            }
        } else {
            score
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn science_envoy_board() -> (Game, usize, usize) {
        let mut g = Game::new_full(2, 32, 20, 91_801, 200, 2, false);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let home = g.units[&settler].pos;
        g.remove_unit(settler);
        let mut sites = vec![home];
        for (&pos, tile) in &g.map.tiles {
            if g.rules.is_passable(tile)
                && !g.rules.is_water(tile)
                && sites.iter().all(|s| g.wdist(*s, pos) >= 4)
            {
                sites.push(pos);
                if sites.len() == 4 {
                    break;
                }
            }
        }
        for site in sites {
            let cid = g.found_city_for(0, site, None);
            crate::game::install_test_district(&mut g, cid, "campus");
            g.cities.get_mut(&cid).unwrap().buildings.extend([
                crate::name!("library"),
                crate::name!("university"),
                crate::name!("research_lab"),
            ]);
        }
        let minors: Vec<usize> = g
            .players
            .iter()
            .filter(|p| p.alive && p.is_city_state())
            .map(|p| p.id)
            .collect();
        assert_eq!(minors.len(), 2);
        let sci_cs = minors[0];
        let mil_cs = minors[1];
        g.players[sci_cs].civ = "Taruga".to_string();
        g.players[mil_cs].civ = "Granada".to_string();
        for &m in &minors {
            g.record_contact(0, m);
        }
        g.players[0].envoys.clear();
        (g, sci_cs, mil_cs)
    }

    #[test]
    fn multi_turn_scientific_tier_dividend_outbids_non_science_suzerain_defense() {
        let (mut g, sci_cs, mil_cs) = science_envoy_board();
        // Taruga sits at 1 envoy (2 away from +8 Science/t across 4
        // Universities, and 5 away from +20 Science/t including 4 Research
        // Labs). Granada is already past tier 6 at 8 vs rival 7 (1-envoy
        // defense only). With 1 envoy in hand, the Science seat steps toward
        // Taruga's permanent University/Lab tier rather than defending Granada.
        g.players[0].envoys = vec![(sci_cs, 1), (mil_cs, 8)];
        g.players[1].envoys = vec![(sci_cs, 12), (mil_cs, 7)];
        g.players[0].envoys_free = 1;

        let mut legacy = AdvancedAi::legacy();
        legacy.enable_envoy_building_dividends();
        assert_eq!(
            legacy.multi_turn_tier_dividend(&g, 0, sci_cs, GrandStrategy::Science),
            0,
            "legacy controller remains an exact no-op without saved-envoys-work-the-takeover"
        );

        let mut active = AdvancedAi::targeting(VictoryTarget::Science);
        active.enable_envoy_building_dividends();
        assert!(
            active.multi_turn_tier_dividend(&g, 0, sci_cs, GrandStrategy::Science) > 150,
            "victory-planning Science seat activates permanent multi-turn Scientific tier dividends"
        );
        active.advanced_envoys(&mut g, 0, GrandStrategy::Science, None);
        assert_eq!(
            g.envoys_at(0, sci_cs),
            2,
            "Science seat invests toward Taruga's tier-3 University dividend"
        );
        assert_eq!(
            g.envoys_at(0, mil_cs),
            8,
            "Granada's non-science defense does not steal the envoy"
        );
        // Non-matching militaristic city-states and wartime seats stay untouched.
        assert_eq!(
            active.multi_turn_tier_dividend(&g, 0, mil_cs, GrandStrategy::Science),
            0,
            "militaristic city-state never uses multi_turn_tier_dividend"
        );
        g.at_war.insert((0, 1));
        assert_eq!(
            active.multi_turn_tier_dividend(&g, 0, sci_cs, GrandStrategy::Science),
            0,
            "major war preserves wartime Suzerain defense priority"
        );
    }

    #[test]
    fn multi_turn_tier_dividend_covers_cultural_and_industrial_building_tiers() {
        let (mut g, cs_a, cs_b) = science_envoy_board();
        for cid in g.player_city_ids(0) {
            crate::game::install_test_district(&mut g, cid, "theater_square");
            crate::game::install_test_district(&mut g, cid, "industrial_zone");
            let city = g.cities.get_mut(&cid).unwrap();
            city.buildings.extend([
                crate::name!("amphitheater"),
                crate::name!("art_museum"),
                crate::name!("workshop"),
                crate::name!("factory"),
            ]);
            city.queue.push(Item::Building {
                building: crate::name!("monument"),
            });
        }
        g.players[cs_a].civ = "Kumasi".to_string();
        g.players[cs_b].civ = "Brussels".to_string();
        g.players[0].envoys = vec![(cs_a, 1), (cs_b, 1)];
        g.players[0].envoys_free = 1;

        let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
        culture.enable_envoy_building_dividends();
        let cultural_score = culture.multi_turn_tier_dividend(&g, 0, cs_a, GrandStrategy::Culture);
        let industrial_score =
            culture.multi_turn_tier_dividend(&g, 0, cs_b, GrandStrategy::Culture);
        assert!(
            cultural_score > 100,
            "Culture seat values multi-turn Cultural building tiers (got {cultural_score})"
        );
        assert!(
            industrial_score > 40,
            "Culture seat values multi-turn Industrial building tiers while building (got {industrial_score})"
        );

        let mut legacy = AdvancedAi::legacy();
        legacy.enable_envoy_building_dividends();
        assert_eq!(
            legacy.multi_turn_tier_dividend(&g, 0, cs_a, GrandStrategy::Culture),
            0
        );
        assert_eq!(
            legacy.multi_turn_tier_dividend(&g, 0, cs_b, GrandStrategy::Culture),
            0
        );
    }

    #[test]
    fn geneva_and_kilwa_suzerain_multipliers_are_priced_by_empire_science() {
        let (mut g, sci_cs, other_cs) = science_envoy_board();
        g.players[sci_cs].civ = "Geneva".to_string();
        g.players[other_cs].civ = "Hattusa".to_string();
        let ai = AdvancedAi::targeting(VictoryTarget::Science);

        let geneva_peace =
            ai.envoy_suzerain_multiplier_bonus(&g, 0, sci_cs, GrandStrategy::Science);
        assert!(
            geneva_peace > 200.0,
            "Geneva's +15% empire Science at peace should be priced: {geneva_peace}"
        );

        // At war with a major, Geneva's peace bonus is inactive.
        g.at_war.insert((0, 1));
        let geneva_war = ai.envoy_suzerain_multiplier_bonus(&g, 0, sci_cs, GrandStrategy::Science);
        assert_eq!(geneva_war, 0.0);
        g.at_war.clear();

        // With Kilwa Kisiwani active, the 1st Scientific Suzerain prices
        // Kilwa's city Science and the 2nd prices empire-wide Science.
        let cap = g.player_city_ids(0)[0];
        let cap_pos = g.cities[&cap].pos;
        let wonder_pos = g.cities[&cap]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| p != cap_pos && g.map.get(p).is_some_and(|t| t.district.is_none()))
            .unwrap();
        g.map.tiles.get_mut(&wonder_pos).unwrap().wonder = Some(crate::name!("kilwa_kisiwani"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .wonders
            .insert(crate::name!("kilwa_kisiwani"), wonder_pos);
        g.board_written();
        let first_kilwa =
            ai.envoy_suzerain_multiplier_bonus(&g, 0, other_cs, GrandStrategy::Science);
        assert!(
            first_kilwa > 0.0,
            "1st Kilwa Scientific Suzerain pays local +15%"
        );
        g.players[0].envoys = vec![(sci_cs, 3)];
        let second_kilwa =
            ai.envoy_suzerain_multiplier_bonus(&g, 0, other_cs, GrandStrategy::Science);
        assert!(
            second_kilwa > first_kilwa * 2.0,
            "2nd Kilwa Scientific Suzerain pays empire-wide +15%: {second_kilwa} vs {first_kilwa}"
        );
    }

    #[test]
    fn saved_envoys_invest_in_industrial_tiers_is_opt_in_and_prices_kilwa_production() {
        crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
            "saved-envoys-invest-in-industrial-tiers",
            |ai| ai.saved_envoys_invest_in_industrial_tiers,
        );

        let (mut g, ind_a, ind_b) = science_envoy_board();
        g.players[ind_a].civ = "Brussels".to_string();
        g.players[ind_b].civ = "Johannesburg".to_string();
        let cap = g.player_city_ids(0)[0];
        crate::game::install_test_district(&mut g, cap, "industrial_zone");
        {
            let city = g.cities.get_mut(&cap).unwrap();
            city.buildings.push(crate::name!("workshop"));
            city.buildings.push(crate::name!("factory"));
            city.queue.push(Item::Building {
                building: crate::name!("monument"),
            });
        }
        g.players[0].envoys = vec![(ind_a, 1)];
        g.players[0].envoys_free = 1;
        g.board_written();

        let mut off = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        off.enable_envoy_building_dividends();
        let mut on = off.clone();
        on.enable_saved_envoys_invest_in_industrial_tiers();

        assert_eq!(
            off.multi_turn_tier_dividend(&g, 0, ind_a, GrandStrategy::Diplomacy),
            0,
            "off: Diplomatic seat ignores Industrial multi-turn tier"
        );
        assert!(
            on.multi_turn_tier_dividend(&g, 0, ind_a, GrandStrategy::Diplomacy) > 0,
            "on: Diplomatic seat invests toward Industrial Production tier"
        );

        let cap_pos = g.cities[&cap].pos;
        let wonder_pos = g.cities[&cap]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| p != cap_pos && g.map.get(p).is_some_and(|t| t.district.is_none()))
            .unwrap();
        g.map.tiles.get_mut(&wonder_pos).unwrap().wonder = Some(crate::name!("kilwa_kisiwani"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .wonders
            .insert(crate::name!("kilwa_kisiwani"), wonder_pos);
        g.board_written();

        assert_eq!(
            off.envoy_suzerain_multiplier_bonus(&g, 0, ind_b, GrandStrategy::Diplomacy),
            0.0,
            "off: Kilwa skips Industrial Production Suzerains"
        );
        let first = on.envoy_suzerain_multiplier_bonus(&g, 0, ind_b, GrandStrategy::Diplomacy);
        assert!(
            first > 0.0,
            "on: 1st Industrial Kilwa Suzerain pays local +15% Production"
        );
        g.players[0].envoys = vec![(ind_a, 3)];
        let second = on.envoy_suzerain_multiplier_bonus(&g, 0, ind_b, GrandStrategy::Diplomacy);
        assert!(
            second > first * 1.25,
            "on: 2nd Industrial Kilwa Suzerain pays empire-wide +15% Production ({second} vs {first})"
        );
    }
}
