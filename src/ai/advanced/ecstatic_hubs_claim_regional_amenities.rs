//! `ecstatic-hubs-claim-regional-amenities`: proactively claim regional
//! Entertainment Complex (`range=6`: Arena -> Zoo -> Stadium) and Water Park
//! (`range=9`: Ferris Wheel -> Aquarium -> Aquatics Center) hubs so core
//! cities reach the +3 Happy (+10% yields) and +5 Ecstatic (+20% yields) bands
//! without waiting for negative-amenity crises or relying on luxury farming.
//!
//! **Why.** Paired Series 3 probes show +3 Amenities from t60 is worth
//! +9.7pp wins (`z = 2.9`) because ~75% of cities sit below the +10% Happy
//! band all game, while `reserve_idle_entertainment_path_for_widespread_crisis`
//! only triggers during negative crises and yield-pricing tweaks lose queue
//! priority to economy claims.
//!
//! **What the gene does.** Once at least 3 cities stand and at least 2 sit
//! below +5 Ecstatic (with at least 1 below +3 Happy or 3+ below +5), claims
//! at most one empire-wide regional amenity hub build per turn in a safe city
//! whose queue is idle or holds a zero-invested routine item:
//! 1. Stage 2: regional amenity building (Zoo/Stadium/Aquarium/Aquatics Center)
//!    covering >= 2 sub-Ecstatic cities within its regional reach.
//! 2. Stage 1: prerequisite tier-1 building (Arena/Ferris Wheel) in a standing
//!    hub whose regional reach covers >= 2 sub-Ecstatic cities (or a sub-Happy
//!    host city).
//! 3. Stage 0 (peacetime): a new Entertainment Complex or Water Park covering
//!    >= 2 sub-Ecstatic cities not already covered by a standing district of
//!    that same family.
//! Exact no-op while the gene is off.

use super::*;

const ECSTATIC_SURPLUS_TARGET: i64 = 5;
const HAPPY_SURPLUS_TARGET: i64 = 3;
const HUB_ATTACK_MEMORY: u32 = 4;
const REGIONAL_BUILDING_MAX_TURNS: f64 = 16.0;
const REGIONAL_BUILDING_WAR_MAX_TURNS: f64 = 12.0;
const TIER1_BUILDING_MAX_TURNS: f64 = 12.0;
const HUB_DISTRICT_MAX_TURNS: f64 = 14.0;

fn is_amenity_hub_family(family: Name) -> bool {
    matches!(family.as_str(), "entertainment_complex" | "water_park")
}

fn is_protected_space_project(project: Name) -> bool {
    matches!(
        project.as_str(),
        "launch_earth_satellite"
            | "launch_moon_landing"
            | "launch_mars_colony"
            | "exoplanet_expedition"
            | "terrestrial_laser_station"
            | "lagrange_laser_station"
    )
}

impl AdvancedAi {
    fn ecstatic_hub_may_displace(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        at_major_war: bool,
        city_count: usize,
        military_count: usize,
    ) -> bool {
        let Some(head) = g.cities[&cid].queue.first() else {
            return true;
        };
        if g.item_invested_production(cid, head) > f64::EPSILON {
            return false;
        }
        let prod = g.city_yields(cid).production.max(1.0);
        if g.item_remaining_cost_for_city(pid, cid, head) <= prod * 2.0 {
            return false;
        }
        match head {
            Item::Wonder { .. } | Item::Repair { .. } | Item::Formation { .. } => false,
            Item::District { district, .. } => {
                let family = g.district_family(*district);
                !matches!(
                    family.as_str(),
                    "spaceport" | "entertainment_complex" | "water_park"
                )
            }
            Item::Project { project } => !is_protected_space_project(*project),
            Item::Building { building } => {
                if g.rules.is_wall(*building) {
                    return false;
                }
                let spec = &g.rules.buildings[building];
                !(spec.amenity > 0.0
                    && spec
                        .district
                        .is_some_and(|d| is_amenity_hub_family(g.district_family(d))))
            }
            Item::Unit { unit } => {
                if matches!(unit.as_str(), "settler" | "builder" | "trader" | "spy") {
                    return false;
                }
                let is_mil = g
                    .rules
                    .units
                    .get(*unit)
                    .is_some_and(|u| u.class == "military");
                !(is_mil && (at_major_war || military_count < city_count))
            }
            _ => false,
        }
    }

    /// `ecstatic-hubs-claim-regional-amenities`: claim one proactive regional
    /// Entertainment Complex / Water Park hub step to push core cities into
    /// Happy (+3) and Ecstatic (+5) yield bands. Exact no-op while off.
    pub(super) fn claim_ecstatic_regional_hub(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.ecstatic_hubs_claim_regional_amenities
            || self.base.minor
            || self.base.barb
            || matches!(plan.strategy, GrandStrategy::Recovery)
        {
            return;
        }

        let memo = g.query_memo();
        let city_ids = g.player_city_ids(pid);
        if city_ids.len() < 3 {
            return;
        }

        let surpluses: Vec<(u32, Pos, i64)> = city_ids
            .iter()
            .map(|&cid| {
                let c = &g.cities[&cid];
                (cid, c.pos, g.city_amenity_surplus(c))
            })
            .collect();
        let sub_ecstatic = surpluses
            .iter()
            .filter(|(_, _, s)| *s < ECSTATIC_SURPLUS_TARGET)
            .count();
        let sub_happy = surpluses
            .iter()
            .filter(|(_, _, s)| *s < HAPPY_SURPLUS_TARGET)
            .count();
        if sub_ecstatic < 2 || (sub_happy == 0 && sub_ecstatic < 3) {
            return;
        }

        let is_hub_item = |item: &Item| match item {
            Item::District { district, .. } => is_amenity_hub_family(g.district_family(*district)),
            Item::Building { building } => {
                let spec = &g.rules.buildings[building];
                spec.amenity > 0.0
                    && spec
                        .district
                        .is_some_and(|d| is_amenity_hub_family(g.district_family(d)))
            }
            _ => false,
        };
        if city_ids
            .iter()
            .any(|cid| g.cities[cid].queue.first().is_some_and(is_hub_item))
        {
            return;
        }

        let family_reach = |family_name: &str| {
            g.rules
                .buildings
                .values()
                .filter(|spec| {
                    spec.amenity > 0.0
                        && spec
                            .district
                            .is_some_and(|d| g.district_family(d) == family_name)
                })
                .map(|spec| spec.regional_range)
                .max()
                .unwrap_or(0)
                .max(0)
        };
        let ec_reach = family_reach("entertainment_complex");
        let wp_reach = family_reach("water_park");

        let standing_hubs: Vec<(Name, Pos)> = city_ids
            .iter()
            .flat_map(|cid| g.cities[cid].districts.iter())
            .filter_map(|(district, pos)| {
                let fam = g.district_family(*district);
                is_amenity_hub_family(fam).then_some((fam, *pos))
            })
            .collect();

        let at_major_war =
            g.players.iter().enumerate().any(|(other, p)| {
                other != pid && p.alive && p.is_major() && g.is_at_war(pid, other)
            });
        let military_count = g
            .units
            .values()
            .filter(|u| {
                u.owner == pid
                    && g.rules
                        .units
                        .get(u.kind)
                        .is_some_and(|spec| spec.class == "military")
            })
            .count();

        let mut best: Option<(u8, usize, f64, f64, u32, String, Item)> = None;
        for &(cid, city_pos, city_surplus) in &surpluses {
            let city = &g.cities[&cid];
            if plan.threatened_city == Some(cid)
                || (city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= HUB_ATTACK_MEMORY)
            {
                continue;
            }
            if !self.ecstatic_hub_may_displace(
                g,
                pid,
                cid,
                at_major_war,
                city_ids.len(),
                military_count,
            ) {
                continue;
            }
            let prod = g.city_yields(cid).production.max(1.0);
            for item in g.producible_items(pid, cid) {
                let turns = g.item_remaining_cost_for_city(pid, cid, &item) / prod;
                let (stage, reached, amenity_val) = match &item {
                    Item::Building { building } => {
                        let spec = &g.rules.buildings[building];
                        let Some(dist) = spec.district else {
                            continue;
                        };
                        let fam = g.district_family(dist);
                        if !is_amenity_hub_family(fam) || spec.amenity <= 0.0 {
                            continue;
                        }
                        if spec.regional_range > 0 {
                            let max_t = if at_major_war {
                                REGIONAL_BUILDING_WAR_MAX_TURNS
                            } else {
                                REGIONAL_BUILDING_MAX_TURNS
                            };
                            if turns > max_t {
                                continue;
                            }
                            let reach = spec.regional_range;
                            let covered = surpluses
                                .iter()
                                .filter(|(_, opos, surp)| {
                                    *surp < ECSTATIC_SURPLUS_TARGET
                                        && g.wdist(city_pos, *opos) <= reach
                                })
                                .count();
                            if covered < 2 {
                                continue;
                            }
                            (2u8, covered, spec.amenity)
                        } else {
                            if at_major_war || turns > TIER1_BUILDING_MAX_TURNS {
                                continue;
                            }
                            let reach = if fam == "water_park" {
                                wp_reach
                            } else {
                                ec_reach
                            };
                            let covered = surpluses
                                .iter()
                                .filter(|(_, opos, surp)| {
                                    *surp < ECSTATIC_SURPLUS_TARGET
                                        && g.wdist(city_pos, *opos) <= reach
                                })
                                .count();
                            if covered < 2 && city_surplus >= HAPPY_SURPLUS_TARGET {
                                continue;
                            }
                            (1u8, covered.max(1), spec.amenity)
                        }
                    }
                    Item::District { district, pos } => {
                        let fam = g.district_family(*district);
                        if at_major_war
                            || !is_amenity_hub_family(fam)
                            || turns > HUB_DISTRICT_MAX_TURNS
                        {
                            continue;
                        }
                        let reach = if fam == "water_park" {
                            wp_reach
                        } else {
                            ec_reach
                        };
                        if reach <= 0 {
                            continue;
                        }
                        let has_standing_same = standing_hubs.iter().any(|(sf, _)| *sf == fam);
                        let uncovered = surpluses
                            .iter()
                            .filter(|(_, opos, surp)| {
                                *surp < ECSTATIC_SURPLUS_TARGET
                                    && g.wdist(*pos, *opos) <= reach
                                    && !standing_hubs.iter().any(|(sf, spos)| {
                                        *sf == fam && g.wdist(*spos, *opos) <= reach
                                    })
                            })
                            .count();
                        let min_uncovered = if has_standing_same { 3 } else { 2 };
                        if uncovered < min_uncovered {
                            continue;
                        }
                        (0u8, uncovered, g.district_amenity(*district, *pos))
                    }
                    _ => continue,
                };

                let key = format!("{item:?}");
                let replace = best.as_ref().is_none_or(|(bs, br, ba, bt, bc, bk, _)| {
                    stage > *bs
                        || (stage == *bs
                            && (reached > *br
                                || (reached == *br
                                    && (amenity_val > *ba + f64::EPSILON
                                        || ((amenity_val - *ba).abs() <= f64::EPSILON
                                            && (turns + f64::EPSILON < *bt
                                                || ((turns - *bt).abs() <= f64::EPSILON
                                                    && (cid, key.as_str())
                                                        < (*bc, bk.as_str()))))))))
                });
                if replace {
                    best = Some((stage, reached, amenity_val, turns, cid, key, item));
                }
            }
        }
        drop(memo);

        let Some((stage, reached, _, turns, city, _, item)) = best else {
            return;
        };
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            think!(self.journal(), Economy, Decision,
                "{} claims regional Amenity hub step (stage {stage}, {reached} cities, {turns:.0} turns)",
                g.cities[&city].name;
                "ecstatic-hubs-claim-regional-amenities: lifts core cities toward +3 Happy / +5 Ecstatic bands");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;
    use crate::game::install_test_district;

    #[test]
    fn off_by_default_in_both_controllers() {
        opt_in_off_in_both_controllers("ecstatic-hubs-claim-regional-amenities", |ai| {
            ai.ecstatic_hubs_claim_regional_amenities
        });
    }

    #[test]
    fn claims_regional_zoo_without_negative_crisis() {
        let mut g = Game::new_full(2, 40, 24, 483_196, 250, 0, false);
        let cities = [(8, 12), (12, 12), (8, 16)].map(|pos| g.found_city_for(0, pos, None));
        let [host, c2, c3] = cities;
        g.current = 0;
        g.turn = 140;
        g.players[0].civics.extend([
            crate::name!("games_recreation"),
            crate::name!("natural_history"),
        ]);
        install_test_district(&mut g, host, "entertainment_complex");
        {
            let city1 = g.cities.get_mut(&host).unwrap();
            city1.pop = 10;
            city1.buildings.push(crate::name!("arena"));
            city1.queue.clear();
        }
        g.cities.get_mut(&c2).unwrap().queue.clear();
        g.cities.get_mut(&c3).unwrap().queue.clear();

        // Set all 3 cities to +1 Content (no negative crisis, yet below +3 Happy / +5 Ecstatic).
        std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).clear();
        for cid in cities {
            let modeled = g.city_amenity_surplus(&g.cities[&cid]);
            std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments)
                .insert(cid, 1 - modeled);
        }
        g.board_written();

        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        let mut ai = AdvancedAi::new();
        ai.enable_ecstatic_hubs_claim_regional_amenities();
        ai.claim_ecstatic_regional_hub(&mut g, 0, &plan);
        assert!(matches!(
            g.cities[&host].queue.first(),
            Some(Item::Building { building }) if building == "zoo"
        ));
    }
}
