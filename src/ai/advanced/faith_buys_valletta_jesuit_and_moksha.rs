//! `faith-buys-valletta-jesuit-and-moksha`: spend surplus Faith above active
//! victory reserves on Moksha (`divine_architect`) districts, Valletta city-
//! center buildings (Flood Barriers, Housing-capped Granaries, Water Mills,
//! Sewers, and urgent/Tourism Walls), and Jesuit Education / Worship buildings
//! with full powered-yield and urgency scoring.
//!
//! Why:
//! - `advanced_gold_spending` explicitly skips every `currency != "gold"`
//!   purchase, and `faith_building_spending` matches only `Action::BuyBuilding`,
//!   so `Action::BuyDistrict { currency: "faith" }` (Moksha's `divine_architect`
//!   buying instant Spaceports, Campuses, Industrial Zones, Harbors, or Theater
//!   Squares) is never executed by Science, Culture, Conquest, Expansion, or
//!   Adaptive seats.
//! - `faith_building_spending` gives `flood_barrier` and Valletta `walls` a
//!   negative score (0 base yields minus cost), ignores Housing-capped urgency
//!   for Granaries/Sewers, ignores `powered_*` yields on Research Labs and
//!   Broadcast Centers under Jesuit Education, and stops at one purchase/turn.
//!
//! Respects all existing Faith reserves (`conversion_faith_reserve`,
//! `culture_band_bank`, `religion_seat_apostle_reserve`,
//! `inquisition_faith_reserve`, `counterweight_bank_held`). Uses only own
//! cities, tiles, governors, buildings, and legal Faith purchase quotes.
//! Opt-in; off by default; `self.plays_planning_rules()` gated.

use super::*;

/// Maximum Faith infrastructure purchases per turn so deep Faith treasuries
/// convert cleanly without stalling on 1/turn trickle.
const MAX_FAITH_INFRA_BUYS_PER_TURN: usize = 3;

impl AdvancedAi {
    /// Faith reserve respected before spending surplus Faith on districts or
    /// city-center/Jesuit/Worship buildings, matching `faith_building_spending`.
    fn faith_infra_reserve(&self, g: &Game, pid: usize, strategy: GrandStrategy) -> f64 {
        let base = match strategy {
            GrandStrategy::Religion => 180.0,
            GrandStrategy::Culture if !g.national_park_sites(pid).is_empty() => {
                g.naturalist_purchase_cost(pid)
            }
            GrandStrategy::Culture if g.players[pid].civics.contains(&crate::name!("cold_war")) => {
                700.0
            }
            _ => 80.0,
        };
        self.conversion_faith_reserve(g, pid, base)
            + self.culture_band_bank(g, pid)
            + self.religion_seat_apostle_reserve(g, pid)
            + self.inquisition_faith_reserve(g, pid)
            + self.counterweight_bank_held(g, pid)
    }

    /// Whether the empire has a fast-path reason to inspect the Faith purchase
    /// menu (Valletta suzerainty, established Moksha with `divine_architect`,
    /// or enough surplus Faith for Jesuit Education / Worship buildings).
    fn has_faith_infra_trigger(&self, g: &Game, pid: usize, reserve: f64) -> bool {
        let bank = g.players[pid].faith;
        if bank + f64::EPSILON < reserve + 60.0 {
            return false;
        }
        let has_valletta = g.players.iter().any(|m| {
            m.alive && m.is_city_state() && m.civ == "Valletta" && g.suzerain_of(m.id) == Some(pid)
        });
        if has_valletta {
            return true;
        }
        let has_divine_architect = g.players[pid].governor_roster.values().any(|gov| {
            gov.city.is_some()
                && gov.disabled_until <= g.turn
                && gov.promotions.contains("divine_architect")
        });
        if has_divine_architect {
            return true;
        }
        bank + f64::EPSILON >= reserve + 160.0
    }

    /// Score a legal Faith-currency `BuyDistrict` (Moksha `divine_architect`) or
    /// `BuyBuilding` (Valletta / Jesuit Education / Worship) action. Returns
    /// `None` if unaffordable above `reserve` or not worthwhile.
    pub(super) fn score_faith_infra_purchase(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        counts: &EmpireCounts,
        action: &Action,
        reserve: f64,
    ) -> Option<f64> {
        let strategy = self.culture_faith_lane(g, pid, plan);
        let bank = g.players[pid].faith;
        let cost = g.purchase_quote(pid, action)?;
        if bank + f64::EPSILON < cost + reserve {
            return None;
        }

        match action {
            Action::BuyDistrict {
                city: cid,
                district,
                pos,
                currency,
            } if currency == "faith" => {
                let city = g.cities.get(cid)?;
                let item = Item::District {
                    district: *district,
                    pos: *pos,
                };
                let family = g.district_family(*district);
                let prod = g.city_yields(*cid).production.max(1.0);
                let turns = g.item_remaining_cost_for_city(pid, *cid, &item) / prod;

                // Instant Spaceport via Moksha `divine_architect` shaves 15-30
                // turns off a Science finish.
                if family == "spaceport" {
                    let has_pad = g.player_city_ids(pid).into_iter().any(|c| {
                        g.city_has_district_family(&g.cities[&c], crate::name!("spaceport"))
                    });
                    let wants_pad = plan.strategy == GrandStrategy::Science
                        || self.victory_target == Some(VictoryTarget::Science)
                        || !has_pad;
                    if wants_pad && (prod >= 15.0 || turns >= 10.0) {
                        return Some(2_400.0 + prod * 12.0 - cost * 0.05);
                    }
                    return None;
                }

                // Avoid Faith-buying a district a fast city would finish in <= 4 turns.
                if turns < 5.0 {
                    return None;
                }
                let prod_val = self.production_value(g, pid, *cid, &item, plan, counts);
                if prod_val <= 150.0 {
                    return None;
                }
                // Extra tempo premium for bootstrapping slow/young cities.
                let tempo = turns.clamp(5.0, 22.0) * 14.0;
                let score = prod_val * 0.85 + tempo - cost * 0.12;
                (score >= 160.0).then_some(score)
            }
            Action::BuyBuilding {
                city: cid,
                building,
                currency,
            } if currency == "faith" => {
                let city = g.cities.get(cid)?;
                let spec = g.rules.buildings.get(*building)?;
                let item = Item::Building {
                    building: *building,
                };
                // Skip if the city is already finishing this exact building in <= 2 turns.
                if city.queue.first() == Some(&item) {
                    let prod = g.city_yields(*cid).production.max(1.0);
                    if g.item_remaining_cost_for_city(pid, *cid, &item) / prod <= 2.0 {
                        return None;
                    }
                }

                let bname = building.as_str();
                let housing_headroom = g.city_housing(city) - city.pop as f64;
                let at_major_war = g.at_war_with_a_major(pid);
                let city_exposed = plan.threatened_city == Some(*cid)
                    || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 6);

                let special_score = match bname {
                    "flood_barrier" => {
                        let coastal_risk = city.owned_tiles.iter().any(|pos| {
                            g.map
                                .get(*pos)
                                .is_some_and(|t| t.coastal_lowland > 0 || t.flooded)
                        });
                        if coastal_risk && (g.climate_phase >= 1 || g.turn >= 120) {
                            620.0 + (g.climate_phase as f64) * 180.0
                        } else {
                            return None;
                        }
                    }
                    "walls" | "medieval_walls" | "renaissance_walls" => {
                        let culture_tourism = strategy == GrandStrategy::Culture
                            && g.players[pid]
                                .civics
                                .contains(&crate::name!("conservation"));
                        if city_exposed {
                            680.0
                        } else if at_major_war {
                            340.0
                        } else if culture_tourism {
                            280.0
                        } else {
                            return None;
                        }
                    }
                    "granary" => {
                        if housing_headroom <= 1.5 {
                            440.0 + (2.0 - housing_headroom).max(0.0) * 110.0
                        } else if city.pop <= 3 {
                            220.0
                        } else {
                            120.0
                        }
                    }
                    "water_mill" => {
                        let bonus_farms = city
                            .owned_tiles
                            .iter()
                            .filter(|pos| {
                                g.map.get(**pos).is_some_and(|t| {
                                    t.resource.is_some_and(|r| {
                                        matches!(r.as_str(), "wheat" | "rice" | "maize")
                                    })
                                })
                            })
                            .count();
                        260.0 + (bonus_farms.min(4) as f64) * 55.0
                    }
                    "sewer" => {
                        if housing_headroom <= 1.5 {
                            320.0 + (2.0 - housing_headroom).max(0.0) * 90.0
                        } else {
                            return None;
                        }
                    }
                    _ => {
                        // Jesuit Education / Worship buildings: include base
                        // yields, powered yields, housing, amenities, and slots.
                        let mut total_y = spec.yields;
                        if g.city_is_powered(city) || g.city_power_supply(city) > 0.0 {
                            let of = |k: &str| spec.effects.get(k).copied().unwrap_or(0.0);
                            total_y.food += of("powered_food");
                            total_y.production += of("powered_production");
                            total_y.gold += of("powered_gold");
                            total_y.science += of("powered_science");
                            total_y.culture += of("powered_culture");
                            total_y.faith += of("powered_faith");
                        }
                        let housing_pts = if housing_headroom <= 2.0 {
                            spec.housing * 65.0
                        } else {
                            spec.housing * 30.0
                        };
                        let worship_pts = if spec.worship_belief.is_some() {
                            200.0
                        } else {
                            0.0
                        };
                        self.yield_value(total_y, strategy) * 28.0
                            + housing_pts
                            + spec.amenity * 55.0
                            + (spec.great_work_slots.values().sum::<i32>() as f64) * 65.0
                            + worship_pts
                    }
                };

                let score = special_score - cost * 0.05;
                (score >= 140.0).then_some(score)
            }
            _ => None,
        }
    }

    /// Execute up to `MAX_FAITH_INFRA_BUYS_PER_TURN` high-value Faith district
    /// or building purchases (Moksha `divine_architect`, Valletta, Jesuit
    /// Education, Worship). Exact no-op when the gene is off.
    pub(super) fn faith_buy_valletta_jesuit_and_moksha(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.faith_buys_valletta_jesuit_and_moksha || !self.plays_planning_rules() {
            return false;
        }
        let strategy = self.culture_faith_lane(g, pid, plan);
        let reserve = self.faith_infra_reserve(g, pid, strategy);
        if !self.has_faith_infra_trigger(g, pid, reserve) {
            return false;
        }

        let mut bought_any = false;
        for _ in 0..MAX_FAITH_INFRA_BUYS_PER_TURN {
            let reserve = self.faith_infra_reserve(g, pid, strategy);
            if g.players[pid].faith + f64::EPSILON < reserve + 60.0 {
                break;
            }
            let counts = self.counts(g, pid);
            let best = {
                let _memo = g.query_memo();
                self.legal_purchase_actions(g, pid)
                    .into_iter()
                    .filter(|a| {
                        matches!(
                            a,
                            Action::BuyDistrict { currency, .. }
                                | Action::BuyBuilding { currency, .. }
                                if currency == "faith"
                        )
                    })
                    .filter_map(|action| {
                        let score = self
                            .score_faith_infra_purchase(g, pid, plan, &counts, &action, reserve)?;
                        Some((score, std::cmp::Reverse(format!("{action:?}")), action))
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
                    .map(|(_, _, action)| action)
            };
            let Some(action) = best else {
                break;
            };
            if g.apply(pid, &action).is_err() {
                break;
            }
            bought_any = true;
        }
        bought_any
    }
}

#[cfg(test)]
#[path = "faith_buys_valletta_jesuit_and_moksha/tests.rs"]
mod tests;
