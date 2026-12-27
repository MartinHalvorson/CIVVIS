//! `golden-dedications-price-board-payoffs`: when a seat enters a Golden or
//! Heroic Age and does not bank Era Score from its Dedication (i.e. everyone
//! except Georgia's Strength in Unity), choose Dedications by their actual
//! Civ VI Golden Age board payoff instead of falling through to alphabetical
//! `exodus_of_the_evangelists` under `DedicationChoice::Banking`.
//!
//! Why:
//! - Under `DedicationChoice::Banking` (used by live and simulated seats),
//!   `choose_dedications` skips ranking in Golden/Heroic Ages (`rank = false`),
//!   falling back to `BTreeMap` alphabetical order — picking `exodus_of_the_evangelists`
//!   even with no religion instead of `monumentality`, `free_inquiry`,
//!   `pen_brush_and_voice`, `heartbeat_of_steam`, `reform_the_coinage`,
//!   `wish_you_were_here`, `sky_and_stars`, or `automaton_warfare`.
//! - Every Golden Age effect priced here mirrors the exact engine rules in
//!   `src/game/city.rs`, `src/game/actions.rs`, `src/game/city/yield_sources.rs`,
//!   and `data/dedications.json` (including `heartbeat_of_steam` turning Campus
//!   Science adjacency into Production, `free_inquiry` turning Harbor/Commercial
//!   Hub Gold adjacency into Science, and `monumentality` Faith-buying and
//!   30%-discounting Settlers/Builders).
//!
//! Opt-in (`golden_dedications_price_board_payoffs = false`), gated on
//! `self.plays_planning_rules()`.

use super::*;

impl AdvancedAi {
    /// Score an offered Golden/Heroic Age dedication by its concrete board and
    /// victory-lane payoff.
    pub(super) fn golden_dedication_board_value(
        &self,
        g: &Game,
        pid: usize,
        dedication: &str,
        plan: &StrategicPlan,
    ) -> f64 {
        let city_ids = g.player_city_ids(pid);
        let n_cities = city_ids.len() as f64;
        let player = &g.players[pid];
        let at_war = g.at_war_with_a_major(pid);
        let strategy = plan.strategy;

        match dedication {
            // +2 Builder move; Faith-buy civilians; 30% cheaper Settlers & Builders.
            "monumentality" => {
                let faith_income: f64 = city_ids.iter().map(|&cid| g.city_yields(cid).faith).sum();
                let gold_income: f64 = city_ids.iter().map(|&cid| g.city_yields(cid).gold).sum();
                let buying_power = (player.faith / 120.0 + faith_income / 12.0).min(8.0) * 26.0
                    + (player.gold / 280.0 + gold_income / 35.0).min(4.0) * 14.0;
                let settle_room = plan.desired_cities.saturating_sub(city_ids.len()).min(5) as f64;
                let unimproved: usize = city_ids
                    .iter()
                    .map(|&cid| {
                        g.cities[&cid]
                            .owned_tiles
                            .iter()
                            .filter(|&&pos| {
                                pos != g.cities[&cid].pos
                                    && g.map.get(pos).is_some_and(|t| {
                                        t.improvement.is_none()
                                            && t.district.is_none()
                                            && t.wonder.is_none()
                                            && (t.resource.is_some() || t.hills)
                                    })
                            })
                            .count()
                    })
                    .sum();
                let builder_need = (unimproved.min(18) as f64) * 5.0;
                110.0 + buying_power + settle_room * 34.0 + builder_need
            }
            // Commercial Hub & Harbor Gold adjacency grants equal Science + +10% Eureka.
            "free_inquiry" => {
                let ch = crate::name!("commercial_hub");
                let harbor = crate::name!("harbor");
                let mut adj_gold = 0.0_f64;
                for &cid in &city_ids {
                    let city = &g.cities[&cid];
                    for (&dist, &pos) in &city.districts {
                        let fam = g.district_family(dist);
                        if (fam == ch || fam == harbor)
                            && g.map.get(pos).is_some_and(|t| !t.pillaged && !t.submerged)
                        {
                            let total = g.district_yields(dist, pos);
                            let base = g.rules.districts[dist].yields;
                            adj_gold += (total.gold - base.gold).max(0.0);
                        }
                    }
                }
                let sci_val = self.yield_value(
                    Yields {
                        science: adj_gold,
                        ..Yields::default()
                    },
                    strategy,
                ) * 9.0;
                let eureka_bonus =
                    if matches!(strategy, GrandStrategy::Science | GrandStrategy::Conquest) {
                        95.0
                    } else {
                        60.0
                    };
                sci_val + eureka_bonus
            }
            // Campus Science adjacency grants equal Production + 10% Industrial+ Wonders!
            "heartbeat_of_steam" => {
                let campus = crate::name!("campus");
                let mut adj_sci = 0.0_f64;
                for &cid in &city_ids {
                    let city = &g.cities[&cid];
                    for (&dist, &pos) in &city.districts {
                        if g.district_family(dist) == campus
                            && g.map.get(pos).is_some_and(|t| !t.pillaged && !t.submerged)
                        {
                            let total = g.district_yields(dist, pos);
                            let base = g.rules.districts[dist].yields;
                            adj_sci += (total.science - base.science).max(0.0);
                        }
                    }
                }
                let prod_val = self.yield_value(
                    Yields {
                        production: adj_sci,
                        ..Yields::default()
                    },
                    strategy,
                ) * 10.0;
                let wonder_bonus =
                    if matches!(strategy, GrandStrategy::Culture | GrandStrategy::Diplomacy) {
                        55.0
                    } else {
                        30.0
                    };
                prod_val + wonder_bonus
            }
            // +1 Culture per active district + +10% Inspiration.
            "pen_brush_and_voice" => {
                let active_districts: usize = city_ids
                    .iter()
                    .map(|&cid| {
                        g.cities[&cid]
                            .districts
                            .iter()
                            .filter(|(_, &pos)| {
                                g.map.get(pos).is_some_and(|t| !t.pillaged && !t.submerged)
                            })
                            .count()
                    })
                    .sum();
                let cul_val = self.yield_value(
                    Yields {
                        culture: active_districts as f64,
                        ..Yields::default()
                    },
                    strategy,
                ) * 8.5;
                let insp_bonus = if strategy == GrandStrategy::Culture {
                    95.0
                } else {
                    65.0
                };
                cul_val + insp_bonus
            }
            // Traders unplunderable + +3 Gold per dest specialty district on intl routes.
            "reform_the_coinage" => {
                let routes = g
                    .routes
                    .iter()
                    .filter(|r| r.owner == pid && r.ends > g.turn)
                    .count()
                    .max(1) as f64;
                let est_gold = routes * 9.0;
                let gold_val = self.yield_value(
                    Yields {
                        gold: est_gold,
                        ..Yields::default()
                    },
                    strategy,
                ) * 7.5;
                gold_val + if at_war { 45.0 } else { 20.0 }
            }
            // +50% World Wonder Tourism in Governor cities & +100% National Park Tourism.
            "wish_you_were_here" => {
                let gov_cities: std::collections::BTreeSet<u32> =
                    player.governors.iter().copied().collect();
                let gov_wonders: usize = city_ids
                    .iter()
                    .filter(|cid| gov_cities.contains(cid))
                    .map(|&cid| g.cities[&cid].wonders.len())
                    .sum();
                let park_name = crate::name!("national_park");
                let parks: usize = city_ids
                    .iter()
                    .map(|&cid| {
                        g.cities[&cid]
                            .owned_tiles
                            .iter()
                            .filter(|&&pos| {
                                g.map
                                    .get(pos)
                                    .is_some_and(|t| t.improvement == Some(park_name))
                            })
                            .count()
                    })
                    .sum();
                if strategy == GrandStrategy::Culture {
                    180.0 + gov_wonders as f64 * 45.0 + parks as f64 * 35.0
                } else {
                    gov_wonders as f64 * 12.0 + parks as f64 * 10.0
                }
            }
            // Flight/Rocketry Eurekas + +2 Aluminum/mine + +100% Air XP.
            "sky_and_stars" => {
                let alum = crate::name!("aluminum");
                let alum_mines: usize = city_ids
                    .iter()
                    .map(|&cid| {
                        g.cities[&cid]
                            .owned_tiles
                            .iter()
                            .filter(|&&pos| {
                                g.map.get(pos).is_some_and(|t| {
                                    t.resource == Some(alum)
                                        && t.improvement.is_some()
                                        && !t.pillaged
                                })
                            })
                            .count()
                    })
                    .sum();
                let base = match strategy {
                    GrandStrategy::Science => 235.0,
                    GrandStrategy::Conquest => 220.0,
                    _ => 95.0,
                };
                base + alum_mines as f64 * 45.0
            }
            // Free Giant Death Robot in Capital + 3 Uranium/turn + +1 Uranium/mine.
            "automaton_warfare" => {
                let base = if strategy == GrandStrategy::Conquest || at_war {
                    260.0
                } else {
                    175.0
                };
                base + n_cities.min(10.0) * 4.0
            }
            // +15% Production toward military/support units.
            "to_arms" => {
                if strategy == GrandStrategy::Conquest || at_war {
                    210.0
                } else {
                    55.0
                }
            }
            // +3 starting Pop off-continent + +2 Loyalty off-continent + +2 naval move.
            "hic_sunt_dracones" => {
                let settle_room = plan.desired_cities.saturating_sub(city_ids.len()).min(4) as f64;
                let naval = g
                    .player_unit_ids(pid)
                    .into_iter()
                    .filter(|uid| g.rules.units[g.units[uid].kind].domain.as_deref() == Some("sea"))
                    .count()
                    .min(6) as f64;
                45.0 + settle_room * 28.0 + naval * 10.0
            }
            // Instant Spy presence & 25% faster offensive Spy ops.
            "bodyguard_of_lies" => {
                let spies = g
                    .spies
                    .values()
                    .filter(|s| s.owner == pid && s.captured_by.is_none())
                    .count() as f64;
                35.0 + spies * 42.0
            }
            // +2 Move & +2 Charges for religious spreaders + +4 GP Prophet/turn.
            "exodus_of_the_evangelists" => {
                if strategy == GrandStrategy::Religion {
                    280.0
                } else if player.religion.is_some() {
                    70.0
                } else {
                    // Almost useless without a Religion — never beat economy choices!
                    5.0
                }
            }
            _ => 25.0,
        }
    }

    /// Choose Golden/Heroic Age Dedications by board payoff when the seat does
    /// not bank Era Score from its Dedication. Returns true if this gene
    /// handled the dedication pass.
    pub(super) fn choose_golden_dedications_by_board(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.golden_dedications_price_board_payoffs
            || !self.plays_planning_rules()
            || pid >= g.players.len()
        {
            return false;
        }
        // Only intervene in Golden/Heroic Ages that do NOT bank Era Score
        // (respects Georgia's Strength in Unity and Normal/Dark Ages).
        if !matches!(g.players[pid].age.as_str(), "golden" | "heroic")
            || g.civ_effect(pid, "golden_dedication_era_score") > 0.0
        {
            return false;
        }
        // Respect explicit conquest dedication order if enabled on Conquest.
        if self.golden_dedication_serves_the_conquest && plan.strategy == GrandStrategy::Conquest {
            return false;
        }

        loop {
            let mut offered = g.available_dedications(pid);
            if offered.is_empty() {
                return true;
            }
            offered.sort_by_shared(|left, right| {
                let lv = self.golden_dedication_board_value(g, pid, left.as_str(), plan);
                let rv = self.golden_dedication_board_value(g, pid, right.as_str(), plan);
                rv.total_cmp(&lv).then_with(|| left.cmp(right))
            });
            let mut progressed = false;
            for dedication in offered {
                if g.apply(pid, &Action::ChooseDedication { dedication })
                    .is_ok()
                {
                    progressed = true;
                    break;
                }
            }
            if !progressed {
                return true;
            }
        }
    }
}

#[cfg(test)]
mod tests;
