//! The largest arms of `production_value`: what a District, a Wonder or a
//! Project is worth to a city.
//!
//! `AdvancedAi::production_value` prices every item a city could build with
//! one `match` on the item. These three arms ran to 950 lines of it, so each
//! is a method here. `production_value` reads the city once and hands the
//! result over in a [`ProductionFrame`], so each arm still reads `turns`,
//! `threatened` and the rest under the names it always had. The arms' bodies
//! are unchanged.
//!
//! The District arm's `return -10_000.0` is a refusal. It still ends the
//! pricing: `production_value` returns any value at or below `-9_999.0`
//! before it applies anything else.
//!
//! Many of the helpers these arms call are in `advanced/production_values.rs`.

use super::*;
use crate::game::adjacency::PlanAssumption;

mod reactor_fuel;

/// What `production_value` has already read about the city and the item, for
/// the arms that live in this module.
#[derive(Clone, Copy)]
pub(super) struct ProductionFrame<'a> {
    pub(super) g: &'a Game,
    pub(super) pid: usize,
    pub(super) cid: u32,
    pub(super) item: &'a Item,
    pub(super) plan: &'a StrategicPlan,
    pub(super) counts: &'a EmpireCounts,
    pub(super) city: &'a crate::game::City,
    pub(super) city_count: usize,
    pub(super) specialization_active: bool,
    pub(super) turns: f64,
    pub(super) remaining_turns: f64,
    pub(super) threatened: bool,
    pub(super) strategic_land_force_gap: bool,
}

impl AdvancedAi {
    /// Bounded retroactive adjacency tiebreak for placing an Aqueduct, Dam, or
    /// Canal adjacent to an already-standing or committed-foundation friendly
    /// district (chiefly Industrial Zones, whose `+2` major adjacency doubles
    /// with a Coal Power Plant).
    ///
    /// Rules-exact via `Game::district_adjacency_beside`, capped at
    /// `24.0` so site selection prefers IZ-adjacent plots without inflating
    /// Aqueduct/Dam/Canal queue priority over Campuses, Industrial Zones, or
    /// key buildings. Returns `0.0` for `AdvancedAi::legacy()`.
    pub(super) fn iz_support_neighbor_adjacency_nudge(
        &self,
        g: &Game,
        pid: usize,
        district: Name,
        pos: Pos,
        lane: GrandStrategy,
    ) -> f64 {
        if !self.victory_planning {
            return 0.0;
        }
        let family = g.district_family(district);
        let bbg_neighborhood =
            self.plays_planning_rules() && g.base_ruleset.uses_bbg() && family == "neighborhood";
        if !matches!(family.as_str(), "aqueduct" | "dam" | "canal") && !bbg_neighborhood {
            return 0.0;
        }
        let Some(tile) = g.map.get(pos) else {
            return 0.0;
        };
        if tile.district.is_some() || tile.district_foundation.is_some() {
            return 0.0;
        }
        let seowon = crate::name!("seowon");
        let nbrs = g.nbrs(pos);
        let has_eligible_neighbor = nbrs.iter().any(|&at| {
            g.map.get(at).is_some_and(|nb| {
                !nb.pillaged
                    && nb
                        .district
                        .or_else(|| nb.district_foundation.as_ref().map(|f| f.district))
                        .is_some_and(|d| d != seowon && !g.rules.districts[d].adjacency.is_empty())
                    && nb
                        .owner_city
                        .and_then(|cid| g.cities.get(&cid))
                        .is_some_and(|c| c.owner == pid)
            })
        });
        if !has_eligible_neighbor {
            return 0.0;
        }
        let mut placed = *tile;
        placed.district = Some(district);
        placed.improvement = None;
        placed.pillaged = false;
        if g.players[pid].civ != "Vietnam" || !g.rules.districts[district].specialty {
            placed.feature = None;
        }
        let plan = PlanAssumption {
            city_center: None,
            foundations: true,
        };
        let iz_name = crate::name!("industrial_zone");
        let coal_plant = crate::name!("coal_power_plant");
        let mut gain = 0.0_f64;
        for at in nbrs {
            let Some(nb) = g.map.get(at) else {
                continue;
            };
            if nb.pillaged {
                continue;
            }
            let Some(adj_dist) = nb
                .district
                .or_else(|| nb.district_foundation.as_ref().map(|f| f.district))
            else {
                continue;
            };
            if adj_dist == seowon || g.rules.districts[adj_dist].adjacency.is_empty() {
                continue;
            }
            let Some(adj_city) = nb
                .owner_city
                .and_then(|cid| g.cities.get(&cid))
                .filter(|c| c.owner == pid)
            else {
                continue;
            };
            let adj_family = g.district_family(adj_dist);
            let before = g.district_adjacency_assuming(adj_dist, at, Some(&plan), None);
            let mut delta = g.district_adjacency_beside(adj_dist, at, plan, None, &placed);
            delta.add_scaled(before, -1.0);
            if adj_family == iz_name
                && delta.production > 0.0
                && adj_city.buildings.contains(&coal_plant)
            {
                delta.production *= 2.0;
            }
            gain += self.yield_value(delta, lane).max(0.0);
        }
        (gain * 10.0).min(24.0)
    }

    /// Native Scythia vs Aztec (2026-12-03T192113Z): at t65 a fresh Theater
    /// displaced other work in three cities, while a short first Campus still
    /// fit. Culture victory was off. Removing `culture-defense-theater-2` was
    /// an exact no-op over 152 archived requests. This guard is in generic
    /// district pricing, independent of that reservation. Native three-seat
    /// Hungary (2026-12-03T214704Z) still took Theaters in Debrecen and
    /// Eger with a short legal Campus in each and only Buda supplying
    /// Campus science. In duels drop only the extra balance credit. The
    /// three-seat case defers an unstarted Theater while the equal-price
    /// alternative is available. Existing Theater work is never refused.
    fn native_small_pangaea_theater_yields_to_first_campus(
        &self,
        frame: &ProductionFrame<'_>,
    ) -> bool {
        let ProductionFrame {
            g,
            pid,
            cid,
            item,
            threatened,
            ..
        } = *frame;
        let victories = &g.victory_conditions;
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != crate::setup::GameSpeed::Online
            || g.map_script != crate::setup::MapScript::Pangaea
            || !victories.domination
            || !victories.score
            || victories.culture
            || victories.science
            || victories.religious
            || victories.diplomatic
            || !self.conquest_or_score_seat(g)
            || threatened
            || g.max_turns.saturating_sub(g.turn) < 32
            || g.item_invested_production(cid, item) > 0.0
        {
            return false;
        }
        let cities = g.player_city_ids(pid);
        let prior_campus_limit = match crate::mirror::modeled_major_player_count(g) {
            2 => 0,
            3 if cities.len() >= 4 => 1,
            _ => return false,
        };
        let campus_commitments = cities.into_iter().filter(|&city| {
            g.city_has_district_family(&g.cities[&city], crate::name!("campus"))
                || g.cities[&city].queue.first().is_some_and(|item| {
                    matches!(item, Item::District { district, .. }
                        if g.district_family(*district) == "campus")
                })
        });
        if campus_commitments.take(prior_campus_limit + 1).count() > prior_campus_limit {
            return false;
        }
        let turn_limit = if prior_campus_limit == 0 { 8.0 } else { 12.0 };
        let Some(campus) = BasicAi::first_campus_item_with_budget(g, pid, cid, turn_limit) else {
            return false;
        };
        let quoted_turns = g.host_production_turns(cid, &campus);
        if prior_campus_limit == 0 {
            return quoted_turns
                .is_some_and(|turns| turns.is_finite() && turns > 0.0 && turns <= turn_limit);
        }
        // Hungary's unplaced districts exported costs and legal plots but no
        // ETA. Compare only prices read from that city's own menu. Use its
        // observed Production for a bounded estimate when the ETA is absent.
        let Some(menu) = g.host_buildable.get(&cid) else {
            return false;
        };
        let price = |asked| {
            menu.get(&Game::production_block_key(asked))
                .and_then(|entry| entry.cost)
                .filter(|cost| cost.is_finite() && *cost > 0.0)
        };
        let (Some(campus_cost), Some(theater_cost)) = (price(&campus), price(item)) else {
            return false;
        };
        if campus_cost > theater_cost {
            return false;
        }
        let turns = quoted_turns.or_else(|| {
            g.observed_city_yield_adjustments
                .contains_key(&cid)
                .then(|| {
                    g.item_remaining_cost_for_city(pid, cid, &campus)
                        / g.city_yields(cid).production.max(0.5)
                })
        });
        turns.is_some_and(|turns| turns.is_finite() && turns > 0.0 && turns <= turn_limit)
    }

    /// The `Item::District` arm: what `district` on the plot `pos` is worth.
    pub(super) fn district_production_value(
        &self,
        frame: &ProductionFrame<'_>,
        district: &Name,
        pos: &Pos,
    ) -> f64 {
        let ProductionFrame {
            g,
            pid,
            cid,
            item,
            plan,
            counts,
            city,
            city_count,
            specialization_active,
            threatened,
            ..
        } = *frame;
        if self.culture_preserves_resort_site(g, pid, cid, *district, *pos) {
            return -10_000.0;
        }
        let spec = &g.rules.districts[district];
        let family = g.district_family(*district);
        let science_harbor_reserved = Self::science_harbor_reserved(g, pid);
        let pricing_lane = plan.strategy;
        // See `trade_route_network`: a Commercial Hub (or, on a coast
        // with no Hub, a Harbor) beside a standing Campus is the
        // Science lane's trade capacity, not a generic Gold district.
        let trade_network_district = self.trade_route_network
            && Self::city_holds_district_family(g, city, "campus")
            && (family == "commercial_hub"
                || (family == "harbor"
                    && !Self::city_holds_district_family(g, city, "commercial_hub")));
        // Planning Science seats also keep trade-capacity Hubs/Harbors and a
        // bounded Theater Square core available beside standing Campuses after
        // specialization opens (turn 84 on Online via `science-specializes-earlier`),
        // so assigned Science does not starve Trade Routes or lag 4+ civics
        // behind adaptive Science (`Enlightenment`, `Space Race`,
        // `Globalization`, `Synthetic Technocracy`). Spaceport cities and
        // cities without a standing Campus keep the narrow Campus/IZ contract.
        let science_trade_support = self.plays_planning_rules()
            && self.victory_target == Some(VictoryTarget::Science)
            && city_count >= 3
            && (g.trade_capacity(pid).max(0) as usize) < city_count
            && Self::city_holds_district_family(g, city, "campus")
            && (family == "commercial_hub"
                || (family == "harbor"
                    && !Self::city_holds_district_family(g, city, "commercial_hub")));
        let science_civic_support = self.plays_planning_rules()
            && self.victory_target == Some(VictoryTarget::Science)
            && family == "theater_square"
            && Self::city_holds_district_family(g, city, "campus")
            && !Self::city_has_spaceport_commitment(g, cid)
            && (!g.players[pid]
                .civics
                .contains(&crate::name!("globalization"))
                || !g.players[pid]
                    .civics
                    .contains(&crate::name!("synthetic_technocracy")))
            && g.player_city_ids(pid)
                .into_iter()
                .filter(|other| {
                    let other_city = &g.cities[other];
                    Self::city_holds_district_family(g, other_city, "theater_square")
                        || other_city.queue.iter().any(|queued| {
                            matches!(queued, Item::District { district, .. }
                                if g.district_family(*district) == "theater_square")
                        })
                })
                .count()
                < (city_count / 2).clamp(2, 4);
        // A named Science seat has a narrower district contract than
        // the adaptive stock lane. Once Campus buildings are caught
        // up, generic Culture/Gold/Faith districts otherwise remain
        // legal argmax candidates and can consume the queue before
        // Electricity unlocks the Research Lab. Keep genuinely
        // enabling infrastructure (Campus, Industrial Zone,
        // Spaceport, production/housing/defense districts, and the
        // first Government Plaza/Diplomatic Quarter) available.
        // Harbors are useful expansion infrastructure in the opening,
        // especially when several coastal cities can exploit them;
        // only the late specialized lane bounds them. Holy Sites
        // remain outside the Science lane.
        if self.victory_target == Some(VictoryTarget::Science) && family == "holy_site" {
            return -10_000.0;
        }
        if self.adaptive_skips_lost_prophet_holy_site(g, pid, plan, family.as_str()) {
            return -10_000.0;
        }
        let science_culture_defense = self.large_no_barbarians_planning_game(g)
            && family == "theater_square"
            && !Self::city_has_spaceport_commitment(g, cid)
            && (self.culture_defense_urgency(g, pid) > 0.0
                || self.culture_floor_shortfall(g, pid) > 0.15);
        if self.victory_target == Some(VictoryTarget::Science)
            && specialization_active
            && matches!(
                family.as_str(),
                "theater_square" | "commercial_hub" | "preserve"
            )
            && !trade_network_district
            && !science_trade_support
            && !science_civic_support
            && !science_culture_defense
        {
            return -10_000.0;
        }
        if self.victory_target == Some(VictoryTarget::Science)
            && specialization_active
            && family == "harbor"
            && science_harbor_reserved
            && !trade_network_district
            && !science_trade_support
        {
            return -10_000.0;
        }
        let mut admitted_spaceport = false;
        if family == "spaceport" {
            if self.space_race_unavailable(g)
                || Self::modeled_spaceport_avoids_lowland(g, pid, cid, *pos)
            {
                return -10_000.0;
            }
            // `first-pad-in-the-forge`: the empire's first pad only in a
            // producer. See `ai/first_pad_in_the_forge.rs`.
            if !self.base.first_pad_city_allowed(g, pid, cid) {
                return -10_000.0;
            }
            let races_science = self.science_drive_active()
                || self.space_race_lane(g, pid)
                || self.raced_target() == Some(VictoryTarget::Science)
                || self.adaptive_science_spaceport_lane(g, pid);
            let current_queued_spaceport = city.queue.first().is_some_and(|queued| {
                queued == item
                    && matches!(queued, Item::District { district, .. }
                        if g.district_family(*district) == "spaceport")
            });
            // See `launch_pad_keeps_its_rung`: resuming the city's own
            // placed pad is not a second pad.
            let resumes_own_foundation = self.launch_pad_keeps_its_rung
                && matches!(item, Item::District { pos, .. }
                if g.map
                    .get(*pos)
                    .and_then(|tile| tile.district_foundation.as_ref())
                    .is_some_and(|foundation| {
                        g.district_family(foundation.district) == "spaceport"
                    }));
            if Self::city_has_spaceport(g, cid)
                || (Self::city_has_spaceport_foundation(g, cid)
                    && !current_queued_spaceport
                    && !resumes_own_foundation)
            {
                // Multiple Spaceports are rules-legal, but one city
                // can execute only one project at a time. Put
                // additional launch sites in other cities for actual
                // parallelism. A placed foundation is already that
                // city's launch-site commitment, even after its queue
                // was switched to another item.
                return -10_000.0;
            }
            let city_admitted =
                races_science && self.science_spaceport_city_is_admitted(g, pid, cid);
            if races_science && !current_queued_spaceport && !city_admitted {
                // The generic sweep visits every city. Without this
                // hard gate each later city can still spend its queue
                // on the ordinary 250-point Spaceport fallback after
                // the race has already reserved its current
                // launch-site budget.
                return -10_000.0;
            }
            admitted_spaceport = self.plays_planning_rules() && !threatened && city_admitted;
        }
        let district_count = g
            .cities
            .values()
            .filter(|candidate| {
                candidate.owner == pid
                    && candidate
                        .districts
                        .keys()
                        .any(|built| g.district_family(*built) == family)
            })
            .count();
        let spaceport_count = if family == "spaceport" {
            Some(Self::science_spaceport_commitments(g, pid))
        } else {
            None
        };
        // ⚠⚠ THIS IS A CLIFF AT HALF THE EMPIRE, AND THE EMPIRE STOPS
        // THERE. `district_count` is how many of MY cities hold this
        // family, so the bonus vanishes the moment half of them do.
        // Measured over 19 live runs, end-of-game Campus coverage is
        // **exactly 50 of 100 cities** — the empire builds Campuses
        // until it is told half is enough, and then stops.
        //
        // Defensible for a Harbor or an Industrial Zone, whose effects
        // are empire-wide. Not for the district the whole science chain
        // hangs off: every Campus carries its OWN Library and
        // University slots, and the funnel cascades from it — 50%
        // Campus, 39% Library, 20% University, **3% Research Lab**.
        // Per-city science correlates 0.709 with a Library and 0.629
        // with a Campus over 13,004 city-turns.
        //
        // So the Campus is exempted from the cliff and keeps asking in
        // every city. The other four families are untouched.
        let core_capped = district_count * 2 >= city_count;

        let theater_yields = family == "theater_square"
            && self.native_small_pangaea_theater_yields_to_first_campus(frame);
        if theater_yields && crate::mirror::modeled_major_player_count(g) == 3 {
            // Removing only the balance credit left both observed Hungarian
            // choices unchanged. In this narrowly qualified direct tradeoff
            // defer the fresh Theater, not the other civilian or army options.
            return -10_000.0;
        }
        let iz_core_base = if self.large_no_barbarians_planning_game(g) {
            130.0
        } else {
            90.0
        };
        let balanced_core = if theater_yields {
            0.0
        } else if self.first_district_first {
            // `first-district-first`: a slope in place of the cliff.
            // Coverage measured at t150 lands exactly on the cliff —
            // Campus 0.56 of cities, Commercial Hub 0.33, Theatre 0.27
            // — so the ask now shrinks with coverage instead of
            // vanishing at half, and the Campus keeps asking outright
            // in a city of four, the floor the 2026-08-19 repair named
            // and never wired (`campus_keeps_asking` is a literal).
            let base = match family.as_str() {
                "campus" | "theater_square" | "commercial_hub" => 130.0,
                "industrial_zone" => iz_core_base,
                "harbor" => 90.0,
                _ => 0.0,
            };
            if family == "campus" && city.pop >= 4 {
                base
            } else {
                let coverage = district_count as f64 / city_count.max(1) as f64;
                base * (1.0 - 0.5 * coverage.min(1.0))
            }
        } else if !core_capped {
            match family.as_str() {
                "campus" | "theater_square" | "commercial_hub" => 130.0,
                "industrial_zone" => iz_core_base,
                "harbor" => 90.0,
                _ => 0.0,
            }
        } else {
            0.0
        };

        // Evaluate the rules engine's actual post-construction
        // housing rather than duplicating Aqueduct water rules or
        // the appeal bands used by Neighborhoods and Preserves.
        let mut developed = city.clone();
        developed.districts.insert(Name::new(district), *pos);
        let housing_gain = (g.city_housing(&developed) - g.city_housing(city)).max(0.0);
        let housing_need = (city.pop as f64 + 2.0 - g.city_housing(city)).max(0.0);
        // ★★★★ AN AMENITY DISTRICT IS WORTH THE BUILDING IT WILL HOST.
        // `district_amenity` reads the district's own spec, and an
        // Entertainment Complex carries none — its Arena's +2 arrives
        // one build later — so it scored like an empty plot and never
        // won a queue outside a crisis: no Entertainment Complex at all
        // in four of the last five live runs, 57–83% of city-turns
        // Displeased. See `amenity_district_path`.
        let amenity_gain = g.district_amenity(*district, *pos)
            + if self.amenity_district_path {
                Self::hosted_amenity_path(g, pid, &family)
            } else {
                0.0
            };
        let amenity_need = (-g.city_amenity_surplus(city)).max(0) as f64;
        // ★★★★ AND AN EXPANSION DISTRICT IS WORTH THE HALL IT WILL
        // HOST. The same empty-plot defect on the other axis: a
        // Government Plaza carries no yield and no chain debt, so it
        // scores at nothing, while the building that redeems it is
        // priced at 700 + 500 by `expansion_hall` one build later. The
        // scale here is the building arm's own, so this credit and
        // that one reach zero on the same turn. See
        // `expansion_hall_district`.
        // `no-city-limit` prices the Plaza the same way while seats that
        // pay are still free.
        let expansion_path = if self.expansion_hall_district || self.v1_no_city_limit_for(g, pid) {
            let seats_short = self
                .settlement_target(plan)
                .saturating_sub(city_count + counts.settlers) as f64;
            let scale = (seats_short / EXPANSION_HALL_FULL_SHORTFALL).clamp(0.0, 1.0);
            scale * Self::hosted_expansion_path(g, pid, &family)
        } else {
            0.0
        };
        let great_people = spec.great_person_points.values().sum::<f64>();
        let relevant_great_people = match plan.strategy {
            GrandStrategy::Science => spec
                .great_person_points
                .get("scientist")
                .copied()
                .unwrap_or(0.0),
            GrandStrategy::Culture => ["writer", "artist", "musician"]
                .into_iter()
                .map(|kind| spec.great_person_points.get(kind).copied().unwrap_or(0.0))
                .sum(),
            GrandStrategy::Religion => spec
                .great_person_points
                .get("prophet")
                .copied()
                .unwrap_or(0.0),
            GrandStrategy::Diplomacy => spec
                .great_person_points
                .get("merchant")
                .copied()
                .unwrap_or(0.0),
            GrandStrategy::Conquest => ["general", "admiral"]
                .into_iter()
                .map(|kind| spec.great_person_points.get(kind).copied().unwrap_or(0.0))
                .sum(),
            GrandStrategy::Expansion | GrandStrategy::Recovery => spec
                .great_person_points
                .get("engineer")
                .copied()
                .unwrap_or(0.0),
        };
        let effects = &spec.effects;
        let effect_value = effects.get("governor_titles").copied().unwrap_or(0.0) * 520.0
            + effects.get("envoys").copied().unwrap_or(0.0)
                * if plan.strategy == GrandStrategy::Diplomacy {
                    300.0
                } else {
                    ENVOY_PRODUCTION_VALUE
                }
            + effects
                .get("envoy_if_adjacent_city_center")
                .copied()
                .unwrap_or(0.0)
                * if g.wdist(city.pos, *pos) == 1 {
                    if plan.strategy == GrandStrategy::Diplomacy {
                        300.0
                    } else {
                        ENVOY_PRODUCTION_VALUE
                    }
                } else {
                    0.0
                }
            + effects.get("spy_defense_levels").copied().unwrap_or(0.0) * 75.0
            + effects.get("flood_protection").copied().unwrap_or(0.0) * 160.0
            + effects.get("drought_protection").copied().unwrap_or(0.0) * 55.0
            + effects.get("culture_bomb").copied().unwrap_or(0.0) * 85.0
            + effects.get("naval_passage").copied().unwrap_or(0.0)
                * if plan.strategy == GrandStrategy::Conquest {
                    150.0
                } else {
                    75.0
                }
            + effects
                .get("gold_faith_purchase_discount_pct")
                .copied()
                .unwrap_or(0.0)
                * 8.0
            + effects
                .get("corps_army_discount_pct")
                .copied()
                .unwrap_or(0.0)
                * if plan.strategy == GrandStrategy::Conquest {
                    8.0
                } else {
                    2.0
                }
            + effects.get("free_heavy_cavalry").copied().unwrap_or(0.0)
                * if plan.strategy == GrandStrategy::Conquest {
                    380.0
                } else {
                    180.0
                }
            + effects
                .get("naval_settler_production_pct")
                .copied()
                .unwrap_or(0.0)
                * if plan.strategy == GrandStrategy::Expansion {
                    4.0
                } else {
                    1.5
                }
            + effects.get("naval_heal_full").copied().unwrap_or(0.0) * 90.0
            + effects.get("naval_movement").copied().unwrap_or(0.0) * 130.0
            + effects
                .get("foreign_continent_loyalty")
                .copied()
                .unwrap_or(0.0)
                * 22.0
            + effects.get("tourism_after_flight").copied().unwrap_or(0.0)
                * if plan.strategy == GrandStrategy::Culture {
                    180.0
                } else {
                    35.0
                }
            + effects
                .get("border_growth_on_great_person")
                .copied()
                .unwrap_or(0.0)
                * 90.0
            + effects.get("unlock_apprenticeship").copied().unwrap_or(0.0) * 120.0;

        let strategic_family = match (plan.strategy, family.as_str()) {
            (GrandStrategy::Science, "spaceport") if !specialization_active => 0.0,
            // See `launch_pad_keeps_its_rung`: the pad already begun
            // keeps the first-pad rung in its own city until it
            // stands, so a claim that borrows the queue hands it back.
            (GrandStrategy::Science, "spaceport")
                if self.launch_pad_keeps_its_rung
                    && Self::unfinished_launch_pad_site(g, pid) == Some(cid) =>
            {
                3_000.0
            }
            // See `one_launch_pad`: the rung is empire-wide, so it
            // belongs to one city — the one the race would actually be
            // run in — and it lapses the moment a pad is on its way.
            (GrandStrategy::Science, "spaceport")
                if spaceport_count == Some(0)
                    && self.one_launch_pad
                    && self.launch_pad_site(g, pid) != Some(cid) =>
            {
                250.0
            }
            (GrandStrategy::Science, "spaceport") if spaceport_count == Some(0) => 3_000.0,
            (GrandStrategy::Science, "spaceport") if admitted_spaceport => 2_400.0,
            (GrandStrategy::Science, "spaceport") => 250.0,
            // When a Science racer shifts to Recovery or Conquest, a safe city
            // explicitly admitted by `science_spaceport_retained_cities` must
            // keep Spaceport priority rather than scoring 0.0 and getting
            // displaced by Campus Research Grants or spare units every turn.
            (_, "spaceport")
                if admitted_spaceport
                    && (specialization_active || Self::city_has_spaceport_commitment(g, cid)) =>
            {
                if self.launch_pad_keeps_its_rung
                    && Self::unfinished_launch_pad_site(g, pid) == Some(cid)
                {
                    3_000.0
                } else if spaceport_count == Some(0) {
                    if self.one_launch_pad && self.launch_pad_site(g, pid) != Some(cid) {
                        250.0
                    } else {
                        3_000.0
                    }
                } else {
                    2_400.0
                }
            }
            (GrandStrategy::Science, "campus") if specialization_active => 170.0,
            (GrandStrategy::Science, "campus") => 0.0,
            // One coastal Harbor pays back through empire-wide trade
            // capacity and gold. During the foundation half the first
            // one gets a strong nudge, but additional Harbors remain
            // legal and fall back to ordinary district value. Once
            // specialization begins, the reservation makes this a
            // bounded support package.
            (GrandStrategy::Science, "harbor") if !science_harbor_reserved => 260.0,
            // See `trade_route_network`: the second and every later
            // Hub or Harbor, beside a Campus, is trade capacity.
            (GrandStrategy::Science, "commercial_hub" | "harbor") if trade_network_district => {
                TRADE_NETWORK_DISTRICT
            }
            (GrandStrategy::Science, "commercial_hub" | "harbor")
                if science_trade_support
                    && (g.trade_capacity(pid).max(0) as usize) < city_count.max(1) =>
            {
                125.0
            }
            (GrandStrategy::Conquest, "commercial_hub") if self.trade_route_network => {
                TRADE_NETWORK_CONQUEST_DISTRICT
            }
            // See `tally_culture`: the civic tree pays three a rung.
            (GrandStrategy::Science, "theater_square") if self.tally_culture => 170.0,
            (GrandStrategy::Science, "theater_square") if science_civic_support => {
                if self.large_no_barbarians_planning_game(g) {
                    240.0
                } else {
                    120.0
                }
            }
            (GrandStrategy::Science, "industrial_zone") => 150.0,
            (GrandStrategy::Religion, "holy_site") => 210.0,
            // Once a Religion seat has established a core Holy Site base,
            // keep Campuses and Industrial Zones competitive so it does
            // not fall an era behind on science and production and get
            // rolled by rival armies before its Apostles finish the map.
            (GrandStrategy::Religion, "campus")
                if self.plays_planning_rules()
                    && g.player_city_ids(pid)
                        .into_iter()
                        .filter(|c| {
                            g.city_has_district_family(&g.cities[c], crate::name!("holy_site"))
                        })
                        .count()
                        >= 2 =>
            {
                140.0
            }
            (GrandStrategy::Religion, "industrial_zone")
                if self.plays_planning_rules()
                    && !core_capped
                    && g.player_city_ids(pid)
                        .into_iter()
                        .filter(|c| {
                            g.city_has_district_family(&g.cities[c], crate::name!("holy_site"))
                        })
                        .count()
                        >= 2 =>
            {
                130.0
            }
            (GrandStrategy::Culture, "theater_square") => 850.0,
            // Under BBG 7.5.1, Shopping Malls grant +10 Tourism (+10/+20 Gold,
            // +1 Amenity) and Neighborhoods cost only 40 Production while adding
            // +1 adjacency to every adjacent specialty district. Give Culture
            // cities with a Theater Square their first Neighborhood to unlock
            // Shopping Malls without spamming multiple Neighborhoods.
            (GrandStrategy::Culture, "neighborhood")
                if self.plays_planning_rules()
                    && g.base_ruleset.uses_bbg()
                    && !threatened
                    && Self::city_holds_district_family(g, city, "theater_square")
                    && !Self::city_holds_district_family(g, city, "neighborhood") =>
            {
                if g.players[pid].civics.contains(&crate::name!("capitalism")) {
                    260.0
                } else {
                    140.0
                }
            }
            (GrandStrategy::Culture, "preserve") => 210.0,
            (GrandStrategy::Culture, "commercial_hub" | "harbor")
                if self.plays_planning_rules()
                    && !Self::city_holds_district_family(g, city, "commercial_hub")
                    && !Self::city_holds_district_family(g, city, "harbor")
                    && (g.trade_capacity(pid).max(0) as usize)
                        < g.players
                            .iter()
                            .filter(|p| p.id != pid && p.alive && p.is_major())
                            .count() =>
            {
                190.0
            }
            // Culture seats need Flight (Improvement Tourism), Radio (Broadcast
            // Centers + Seaside Resorts), and Computers (+25% empire Tourism)
            // before rival domestic bars explode. Keep a bounded Campus core
            // until those three techs land; on large No-Barbarians empires allow
            // up to 6 Campuses and permit Campus placement directly once three
            // Theater Squares already stand.
            (GrandStrategy::Culture, "campus")
                if self.plays_planning_rules()
                    && !self.culture_releases_science_claims(g, pid)
                    && (Self::city_holds_district_family(g, city, "theater_square")
                        || (self.large_no_barbarians_planning_game(g)
                            && g.player_city_ids(pid)
                                .into_iter()
                                .filter(|c| {
                                    g.city_has_district_family(
                                        &g.cities[c],
                                        crate::name!("theater_square"),
                                    )
                                })
                                .count()
                                >= 3))
                    && g.player_city_ids(pid)
                        .into_iter()
                        .filter(|c| {
                            g.city_has_district_family(&g.cities[c], crate::name!("campus"))
                                || g.cities[c].queue.iter().any(|queued| {
                                    matches!(queued, Item::District { district, .. }
                                        if g.district_family(*district) == "campus")
                                })
                        })
                        .count()
                        < if self.large_no_barbarians_planning_game(g) {
                            ((city_count * 2) / 3).clamp(3, 6)
                        } else {
                            (city_count / 2).clamp(2, 4)
                        } =>
            {
                170.0
            }
            (GrandStrategy::Diplomacy, "diplomatic_quarter") => 360.0,
            (GrandStrategy::Diplomacy, "commercial_hub") => 150.0,
            (GrandStrategy::Diplomacy, "harbor") => 130.0,
            (GrandStrategy::Diplomacy, "theater_square") => 100.0,
            // See `air_surge_2`: the loop's wars must not starve the
            // labs that armed them. A Conquest window otherwise
            // prices no Campus at all, and a long Exploit is exactly
            // when conquered cities join the empire unlabbed. Below
            // the Encampment, so war infrastructure keeps first
            // claim.
            (GrandStrategy::Conquest, "campus") if self.air_surge_2 => 140.0,
            (GrandStrategy::Conquest, "campus") if self.large_no_barbarians_planning_game(g) => {
                120.0
            }
            (GrandStrategy::Conquest, "encampment") => 170.0,
            (GrandStrategy::Conquest, "aerodrome") => 280.0,
            (GrandStrategy::Conquest, "harbor") => 150.0,
            (GrandStrategy::Conquest, "industrial_zone") => 160.0,
            (GrandStrategy::Conquest, "canal") => 120.0,
            (GrandStrategy::Recovery, "industrial_zone") => 190.0,
            (GrandStrategy::Recovery, "dam") => 180.0,
            (GrandStrategy::Recovery, "aqueduct") => 120.0,
            // See `campus_through_expansion`: the Science lane's
            // Campus arm while the Science seat's plan still expands.
            (GrandStrategy::Expansion, "campus") if pricing_lane == GrandStrategy::Science => {
                CAMPUS_THROUGH_EXPANSION_DISTRICT
            }
            (GrandStrategy::Expansion, "commercial_hub" | "harbor") if trade_network_district => {
                TRADE_NETWORK_DISTRICT
            }
            (GrandStrategy::Expansion, "commercial_hub" | "harbor") => 90.0,
            (GrandStrategy::Expansion, "industrial_zone")
                if self.large_no_barbarians_planning_game(g) && !core_capped =>
            {
                110.0
            }
            (GrandStrategy::Expansion, "aqueduct" | "neighborhood") => 110.0,
            _ => 0.0,
        } + if self.plays_planning_rules()
            && family == "theater_square"
            && plan.threatened_city != Some(cid)
            && !(city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            Self::homeless_theater_square_bonus(g, pid, cid)
        } else {
            0.0
        };
        let first_copy = match family.as_str() {
            "government_plaza" if district_count == 0 => 420.0,
            "diplomatic_quarter" if district_count == 0 => 180.0,
            "aerodrome" if district_count == 0 && counts.aircraft > 0 => 260.0,
            _ => 0.0,
        };
        // `first-district-first`: THIS city's first specialty district.
        // `first_copy` above pays only the empire's first Government
        // Plaza, Diplomatic Quarter or Aerodrome, which is why the
        // capital's first district was the Plaza in eight of ten King
        // runs while every other city's first district waited a median
        // 19 turns behind Settlers, Walls, Archers and Granaries. A
        // town of one may still grow first; from two the district wins
        // the tie with the filler and loses to a real emergency.
        let first_district = if self.first_district_first
            && spec.specialty
            && city.districts.is_empty()
            && city.pop >= 2
        {
            180.0
        } else {
            0.0
        };
        let development_penalty = if spec.specialty
            && !city.districts.is_empty()
            && city.buildings.len() <= city.districts.len()
        {
            -120.0
        } else {
            0.0
        };
        // Campus coverage, priced in every lane. `balanced_core` above
        // already wants one Campus per two cities, but it stops there
        // and it is shared with three other families; this says the
        // quieter thing that a city without a Campus is an empire-wide
        // research hole whatever the empire is currently playing for.
        // Scaled by the horizon so a Campus begun at turn 240 does not
        // outbid a defender.
        let research_coverage = if self.research_economy
            && family == "campus"
            && !city
                .districts
                .keys()
                .any(|built| g.district_family(*built) == family)
        {
            // ⚠ A PAYBACK horizon, not a game-fraction one. See
            // `RESEARCH_CAMPUS_PAYBACK`: the old scaling priced this at
            // 0.40 with a hundred turns of compounding left, while every
            // rival term is a flat constant that never decays.
            RESEARCH_CAMPUS_COVERAGE * self.chain_horizon(g, ChainRung::District)
        } else {
            0.0
        };
        // See `campus_adjacency_threshold`: crossing 4 raw Science
        // doubles every Campus building this city will ever hold, and
        // the linear yield above cannot see a threshold.
        let adjacency_threshold = self.yield_value(
            Yields {
                science: self.campus_threshold_bonus(g, *district, *pos),
                ..Yields::default()
            },
            pricing_lane,
        ) * 42.0
            * Self::campus_payback_horizon(g);
        // On an assigned Science seat, placing a non-Campus district next to a
        // standing Campus whose raw adjacency is just below Rationalism's +4
        // threshold unlocks +50% on every Campus building in that city.
        let rationalism_triangle_bonus: f64 = if self.victory_target == Some(VictoryTarget::Science)
            && family != "campus"
            && g.nbrs(*pos).into_iter().any(|adj_pos| {
                let Some(tile) = g.map.get(adj_pos) else {
                    return false;
                };
                let Some(adj_dist) = tile.district else {
                    return false;
                };
                if g.district_family(adj_dist) != "campus"
                    || tile
                        .owner_city
                        .and_then(|c| g.cities.get(&c))
                        .is_none_or(|c| c.owner != pid)
                {
                    return false;
                }
                let raw: f64 = g
                    .district_adjacency_sources(adj_dist, adj_pos)
                    .into_iter()
                    .filter(|src| src.source != "adjacency_bonus")
                    .map(|src| src.yields.science)
                    .sum();
                let lift = if family == "government_plaza"
                    || (self.plays_planning_rules()
                        && g.base_ruleset.uses_bbg()
                        && family == "neighborhood")
                {
                    1.0
                } else {
                    0.5
                };
                raw < g.rules.abilities.requires_campus_has_high_adjacency
                    && raw + lift >= g.rules.abilities.requires_campus_has_high_adjacency
            }) {
            85.0
        } else {
            0.0
        };
        let mut site = g.district_yields(district, *pos);
        if family == "campus" {
            let alternative = BasicAi::sheltered_campus_site(g, pid, cid, *district, *pos, None);
            if alternative != *pos
                && !self.culture_preserves_resort_site(g, pid, cid, *district, alternative)
            {
                // Let the sheltered alternative narrowly win a tie in the
                // ordinary queue and in the next-turn production forecast.
                site.science = site
                    .science
                    .min(g.district_yields(district, alternative).science - 0.25);
            }
        }
        let bounded_neighbor_nudge =
            self.iz_support_neighbor_adjacency_nudge(g, pid, *district, *pos, pricing_lane)
                + self.district_cluster_diamond_bonus(g, pid, cid, *district, *pos, pricing_lane);
        self.yield_value(site, pricing_lane) * 60.0
            + bounded_neighbor_nudge
            - self.seowon_site_loss_value(g, pid, *district, *pos, pricing_lane) * 60.0
            + adjacency_threshold
            + rationalism_triangle_bonus
            + self.yield_value(spec.citizen_yields, pricing_lane) * 24.0
            + spec.defense * if threatened { 5.0 } else { 1.5 }
            + housing_gain * (32.0 + housing_need * 18.0)
            + amenity_gain * (55.0 + amenity_need * 35.0)
            + expansion_path
            + spec.loyalty * if city.loyalty < 76.0 { 22.0 } else { 7.0 }
            + spec.air_slots.max(0) as f64
                * if plan.strategy == GrandStrategy::Conquest || counts.aircraft > 0 {
                    95.0
                } else {
                    25.0
                }
            + spec.appeal
                * if plan.strategy == GrandStrategy::Culture {
                    35.0
                } else {
                    8.0
                }
            + great_people * 30.0
            + relevant_great_people * 85.0
            + balanced_core
            + strategic_family
            + first_copy
            + first_district
            + effect_value
            + development_penalty
            + research_coverage
            + self.culture_floor_district_bonus(g, pid, family)
            + self.science_drive_production_bonus(g, pid, cid, item)
            + self.asymmetric_civ_district_bonus(
                g,
                pid,
                cid,
                *district,
                family,
                *pos,
                pricing_lane,
            )
            // `encampment-seals-the-pass`: 0.0 with the gene off and
            // for every other family. See `advanced/chokepoints.rs`.
            + self.encampment_seal_bonus(g, pid, family.as_str(), *pos)
    }

    /// Asymmetric civilization-unique district value and site-ring synergy:
    /// - **Babylon (`enuma_anu_enlil` / `Ninu Ilu Sirum`):** first specialty
    ///   district of each family grants its cheapest Tier-1 building for free,
    ///   and first non-specialty district grants a free Envoy.
    /// - **Korea (`three_kingdoms` / `seowon`):** adjacent Hills/Mines gain
    ///   `+1 Science` and adjacent flat Farms gain `+1 Food`.
    /// - **Maya (`mayab` / `observatory`):** adjacent Farms gain `+1 Production`
    ///   and `+1 Gold`.
    /// - **Gaul (`hallstatt_culture`):** specialty districts receive `+0.5`
    ///   adjacency from each adjacent Hill once mined (and `0` from districts).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn asymmetric_civ_district_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
        family: Name,
        pos: Pos,
        pricing_lane: GrandStrategy,
    ) -> f64 {
        if !self.plays_planning_rules() {
            return 0.0;
        }
        let mut bonus = 0.0;

        // 1. Babylon Ninu Ilu Sirum: first district of each family grants a
        //    free Tier-1 building (specialty) or +1 Envoy (non-specialty).
        if g.has_ability(pid, "enuma_anu_enlil") {
            let family_exists_or_queued = g.player_city_ids(pid).into_iter().any(|other_cid| {
                let c = &g.cities[&other_cid];
                c.districts
                    .keys()
                    .any(|built| g.district_family(*built) == family)
                    || (other_cid != cid
                        && c.queue.iter().any(|q| {
                            matches!(q, Item::District { district: qd, .. }
                                if g.district_family(*qd) == family)
                        }))
            });
            if !family_exists_or_queued {
                bonus += if g.rules.districts[district].specialty {
                    match family.as_str() {
                        "industrial_zone" | "commercial_hub" | "harbor" => 125.0,
                        _ => 90.0,
                    }
                } else {
                    45.0
                };
            }
        }

        // 2. Korea Three Kingdoms: Seowon grants +1 Science to adjacent Mines
        //    and +1 Food to adjacent Farms.
        if district == crate::name!("seowon") && g.has_ability(pid, "three_kingdoms") {
            let mut mine_sci = 0.0;
            let mut farm_food = 0.0;
            for adj in g.nbrs(pos) {
                let Some(tile) = g.map.get(adj) else {
                    continue;
                };
                if g.rules.is_water(tile)
                    || !g.rules.is_passable(tile)
                    || tile.district.is_some()
                    || tile.district_foundation.is_some()
                    || tile.wonder.is_some()
                    || (tile.owner_city.is_some()
                        && tile
                            .owner_city
                            .and_then(|oc| g.cities.get(&oc))
                            .is_some_and(|c| c.owner != pid))
                {
                    continue;
                }
                if tile.improvement == Some(crate::name!("mine")) || tile.hills {
                    mine_sci += 1.0;
                } else if tile.improvement == Some(crate::name!("farm"))
                    || (matches!(tile.terrain.as_str(), "grassland" | "plains")
                        && tile.resource.is_none())
                {
                    farm_food += 1.0;
                }
            }
            bonus += self.yield_value(
                Yields {
                    science: mine_sci,
                    food: farm_food,
                    ..Yields::default()
                },
                pricing_lane,
            ) * 30.0;
        }

        // 3. Maya Mayab: Observatory grants +1 Production & +1 Gold to adjacent Farms.
        if district == crate::name!("observatory") && g.has_ability(pid, "mayab") {
            let mut farms = 0.0;
            for adj in g.nbrs(pos) {
                let Some(tile) = g.map.get(adj) else {
                    continue;
                };
                if g.rules.is_water(tile)
                    || !g.rules.is_passable(tile)
                    || tile.district.is_some()
                    || tile.district_foundation.is_some()
                    || tile.wonder.is_some()
                {
                    continue;
                }
                if tile.improvement == Some(crate::name!("farm"))
                    || (!tile.hills
                        && matches!(tile.terrain.as_str(), "grassland" | "plains")
                        && tile.resource.is_none())
                {
                    farms += 1.0;
                }
            }
            bonus += self.yield_value(
                Yields {
                    production: farms,
                    gold: farms,
                    ..Yields::default()
                },
                pricing_lane,
            ) * 28.0;
        }

        // 4. Gaul Hallstatt Culture: unimproved adjacent Hills become Mines (+0.5 adjacency).
        if g.has_ability(pid, "hallstatt_culture") && g.rules.districts[district].specialty {
            let unmined_hills = g
                .nbrs(pos)
                .into_iter()
                .filter(|&adj| {
                    g.map.get(adj).is_some_and(|tile| {
                        tile.hills
                            && tile.improvement.is_none()
                            && tile.district.is_none()
                            && tile.district_foundation.is_none()
                            && tile.wonder.is_none()
                    })
                })
                .count() as f64;
            if unmined_hills > 0.0 {
                let adj_gain = 0.5 * unmined_hills;
                let yields = match family.as_str() {
                    "campus" => Yields {
                        science: adj_gain,
                        ..Yields::default()
                    },
                    "industrial_zone" => Yields {
                        production: adj_gain,
                        ..Yields::default()
                    },
                    "theater_square" => Yields {
                        culture: adj_gain,
                        ..Yields::default()
                    },
                    "commercial_hub" | "harbor" => Yields {
                        gold: adj_gain,
                        ..Yields::default()
                    },
                    "holy_site" => Yields {
                        faith: adj_gain,
                        ..Yields::default()
                    },
                    _ => Yields::default(),
                };
                bonus += self.yield_value(yields, pricing_lane) * 28.0;
            }
        }

        bonus
    }

    /// The `Item::Wonder` arm: what `wonder` is worth to this city.
    pub(super) fn wonder_production_value(
        &self,
        frame: &ProductionFrame<'_>,
        wonder: &Name,
    ) -> f64 {
        let ProductionFrame {
            g,
            pid,
            cid,
            item,
            plan,
            city,
            city_count,
            turns,
            remaining_turns,
            threatened,
            ..
        } = *frame;
        let spec = &g.rules.wonders[wonder];
        let science_target = self.victory_target == Some(VictoryTarget::Science);
        let wonder_civ = matches!(g.players[pid].civ.as_str(), "Egypt" | "China");
        let continuing_wonder = city.queue.first() == Some(item)
            || (self.victory_planning && g.item_invested_production(cid, item) > 0.0);
        let at_major_war = g.at_war_with_a_major(pid);
        // A Domination contract needs production for its campaign,
        // not a new race for fifteen score points. Likewise, an active war
        // with a major civilization must not open brand-new score-padding
        // wonder races across interior cities. Keep an existing investment's
        // valuation so adopting the target or entering a war does not cancel
        // a wonder already under construction.
        let score_race_allowed = !science_target
            && ((self.victory_target != Some(VictoryTarget::Domination) && !at_major_war)
                || continuing_wonder);
        let already_queued = g.cities.values().any(|other| {
            (!self.victory_planning || other.owner == pid)
                && other.id != cid
                && matches!(
                    other.queue.first(),
                    Some(Item::Wonder { wonder: queued, .. }) if queued == wonder
                )
        });
        // See `lane_release_when_hopeless`: a released lane plays for
        // score, and a wonder is fifteen score points -- the largest
        // single item on the board, against two for a district and
        // three for a civic. The live King seat finished seven to the
        // leader's thirteen. Do not start new score-padding wonders while
        // actively at war with a major civilization.
        let lane_opens = plan.strategy == GrandStrategy::Culture
            || (!at_major_war
                && (self.victory_target == Some(VictoryTarget::Score)
                    || self.lane_lost
                    || (wonder_civ && self.victory_target.is_none())));
        // `religion_founding_site` is the data-level marker for a
        // Stonehenge-like wonder, rather than a name check. Once this
        // civilization has founded its religion, that site and its
        // free-Prophet payoff are spent. In the live trace Rome founded
        // Buddhism at t41, then put 60/90 production into Stonehenge at
        // t65--69 before replacing it at t70. Keep this live-only: a
        // modded equivalent receives the same protection without moving
        // the frozen controller's historical wonder choices.
        let spent_religion_founding_site = self.live_wonder_race
            && (g.players[pid].religion.is_some()
                || (self.plays_planning_rules() && g.religions_founded() >= g.max_religions()))
            && spec
                .effects
                .get("religion_founding_site")
                .is_some_and(|value| *value > 0.0);
        // When Diplomatic Victory is disabled (e.g. CPL tournament rules), do
        // not start brand-new Statue of Liberty races for four dead DVP on
        // non-Score seats; an in-progress wonder still finishes normally.
        let dead_diplo_wonder = self.plays_planning_rules()
            && !continuing_wonder
            && !g.victory_conditions.diplomatic
            && self.victory_target != Some(VictoryTarget::Score)
            && *wonder == "statue_of_liberty";
        // Once a Science seat enters the Industrial+ Science stretch
        // (Industrialization, Scientific Theory, Rocketry, or a met rival
        // entering space), do not start brand-new non-Science/non-Production
        // Wonders (e.g., Broadway, Cristo Redentor, Orszaghaz, Panama Canal,
        // Torre de Belem) in core cities that should build Research Labs,
        // Power, Spaceports, Spies, or Space Projects.
        let rival_in_space = self.plays_planning_rules()
            && !continuing_wonder
            && (science_target || plan.strategy == GrandStrategy::Science)
            && (g.players[pid].techs.contains(&crate::name!("rocketry"))
                || g.players[pid]
                    .techs
                    .contains(&crate::name!("industrialization"))
                || g.players[pid]
                    .techs
                    .contains(&crate::name!("scientific_theory"))
                || g.players.iter().any(|other| {
                    other.id != pid
                        && other.alive
                        && other.is_major()
                        && g.has_met(pid, other.id)
                        && (other.techs.contains(&crate::name!("rocketry"))
                            || !other.science_projects.is_empty())
                }));
        let late_science_off_lane_wonder = rival_in_space
            && !spec.effects.iter().any(|(k, v)| {
                *v > 0.0
                    && matches!(
                        k.as_str(),
                        "city_science_pct"
                            | "empire_science_pct"
                            | "city_production_pct"
                            | "empire_production_pct"
                            | "city_mine_quarry_production"
                            | "space_race_production"
                            | "space_race_production_pct"
                            | "free_random_techs"
                            | "suzerain_type_city_bonus_pct"
                            | "suzerain_type_empire_bonus_pct"
                            | "wildcard_policy_slots"
                            | "economic_policy_slots"
                            | "great_engineer_charges"
                    )
            });
        // The live seat's race: see `live_wonder_race`. One wonder in
        // production empire-wide, in a city with three buildings, once
        // the empire holds three cities — a race the plan does not
        // choose must not out-bid settlers, districts or defenders
        // in more than one queue at a time.
        // And only wonders no more than two eras behind the world's:
        // the one live run whose plan did open the arm asked for six
        // ANCIENT wonders at turn 129 (world era 4) and the host
        // answered `offered: 0` twenty-one times — the Firaxis rivals
        // had long since finished them, and every such refusal hands
        // that city's queue to the mod's fallback for a turn. Two eras
        // rather than one because the live seat itself runs one to two
        // eras behind the world (18 techs at world era 3, 24 at 4 on
        // run civvis-20260815T182350Z), so a one-era floor left it
        // nothing it could actually build.
        let wonder_era = spec
            .tech
            .as_deref()
            .and_then(|tech| g.rules.techs.get(tech).map(|node| node.era))
            .or_else(|| {
                spec.civic
                    .as_deref()
                    .and_then(|civic| g.rules.civics.get(civic).map(|node| node.era))
            })
            .unwrap_or(0);
        // ★★★★ ONE LANE PER SIX CITIES, NOT ONE EMPIRE-WIDE. Measured on
        // run civvis-20260816T011314Z (eight cities, t250 tally 740
        // against 1015): six wonders started, four finished, and a
        // 56-turn stretch (t128–t184) with no wonder in production
        // anywhere while the one racing city took 19–22 turns per
        // wonder. A wonder is fifteen host score points for 400–700
        // production; a Library is one for 90. With eight developed
        // cities the single lane is the binding limit, so a second
        // opens at six cities and a third at twelve — still in cities
        // with three buildings, still never in the same city twice.
        let wonders_in_flight = g
            .cities
            .values()
            .filter(|other| {
                other.owner == pid
                    && other.id != cid
                    && matches!(other.queue.first(), Some(Item::Wonder { .. }))
            })
            .count();
        // `duel-peace-takes-the-bargain-wonders`: a Domination seat in a
        // two-player game at peace takes the same bargain, and only the
        // bargain, with or without `cheapest-wonder-first`, and an older
        // wonder when the host's own build menu offers it in this city. See
        // `advanced/duel_peace_takes_the_bargain_wonders.rs`.
        let duel_bargain = !score_race_allowed && self.duel_peace_bargain_wonders(g, pid);
        let bargain_race = (score_race_allowed || duel_bargain)
            && duel_bargain
            && self.live_wonder_race
            && !lane_opens
            && plan.strategy != GrandStrategy::Recovery
            && turns <= CHEAPEST_WONDER_TURNS
            && (wonder_era + 2 >= g.world_era
                || (duel_bargain && g.host_production_turns(cid, item).is_some()))
            && wonders_in_flight < Self::live_wonder_race_lanes(city_count).max(1)
            && self.wonder_bargain_city(g, pid, cid);
        let live_race_opens = (duel_bargain && bargain_race)
            || (score_race_allowed
                && (bargain_race
                    || (self.live_wonder_race
                        && !lane_opens
                        && plan.strategy != GrandStrategy::Recovery
                        && city_count >= 3
                        && city.buildings.len() >= 3
                        && wonder_era + 2 >= g.world_era
                        && wonders_in_flight < Self::live_wonder_race_lanes(city_count))));
        // See `strategic_wonder_value`. The lane the agent is actually
        // trying to win is its target when it has one, and its plan's
        // strategy when it does not — a targeted agent whose plan has
        // swung to Conquest under pressure is still playing for the
        // target, and `Recovery` refuses the lane outright below.
        let strategic_lane = self
            .victory_target
            .map(VictoryTarget::strategy)
            .unwrap_or(plan.strategy);
        // ⚠ THE BARS GATE THE VALUE, NOT ONLY THE LANE. An earlier draft
        // applied them to `strategic_opens` alone and still added the
        // raw figure to the score, so a wonder the bars had just
        // refused was boosted anyway wherever some other gate had
        // already opened a lane — the live seat's race, or a Culture
        // plan. The Potala Palace is exactly that case: 1 060
        // production for one of twenty diplomatic points, refused by
        // the cost bar and then handed +1 220 by the live race. One
        // qualification, used for both.
        let strategic_value = if self.strategic_wonders {
            let value = self.strategic_wonder_value(g, pid, cid, spec, strategic_lane);
            if value >= STRATEGIC_WONDER_MIN_VALUE
                && value >= spec.cost * STRATEGIC_WONDER_VALUE_PER_COST
            {
                value
            } else {
                0.0
            }
        } else {
            0.0
        };
        // The same development guards the live race earned the hard
        // way: three cities, three buildings in this one, and one
        // concurrent lane per six cities. A wonder that decides a
        // victory is still 400 to 1 600 production, and an empire that
        // cannot afford a second Settler cannot afford it.
        let strategic_opens = self.strategic_wonders
            && !lane_opens
            && plan.strategy != GrandStrategy::Recovery
            && strategic_value > 0.0
            && city_count >= 3
            && city.buildings.len() >= 3
            && wonders_in_flight < Self::live_wonder_race_lanes(city_count);
        // See `wonder_score_tally`. The fourth gate, and the only one
        // any civilization can pass on merit: the fifteen points
        // `Game::score_parts` pays for a finished wonder, against the
        // production it costs. `&&` short-circuits on the flag, so
        // with the gene off nothing below the first conjunct is
        // evaluated and the arm is byte-identical.
        //
        // ⚠ It never stacks. `!lane_opens` and `!live_race_opens` mean
        // the tally price is added exactly where no other gate already
        // paid for the same wonder, so the Potala Palace cannot be
        // refused by one bar and handed a bonus by another — the
        // mistake the `strategic_value` comment above records.
        let tally_opens = self.wonder_score_tally
            && score_race_allowed
            && !lane_opens
            && !live_race_opens
            && plan.strategy != GrandStrategy::Recovery
            && city_count >= 3
            && city.buildings.len() >= 3
            && wonders_in_flight < Self::live_wonder_race_lanes(city_count)
            && Self::wonder_tally_value()
                + strategic_value
                + self.wonder_ordinary_value(spec, plan.strategy)
                >= spec.cost * WONDER_TALLY_MIN_DENSITY;
        if already_queued
            || threatened
            || spent_religion_founding_site
            || dead_diplo_wonder
            || late_science_off_lane_wonder
            || city.buildings.len() < 2
            || turns > remaining_turns * 0.65
            // Lane selection authorizes starting a race; a changed
            // preference alone does not invalidate its existing build.
            || !(continuing_wonder
                || lane_opens
                || live_race_opens
                || strategic_opens
                || tally_opens)
        {
            -10_000.0
        } else {
            self.wonder_ordinary_value(spec, plan.strategy)
                + if live_race_opens {
                    // Priced in the same units as the rest of this
                    // function, which is normalised by (7 + build
                    // turns) before ranking: a Library the live journal
                    // reports "worth 74" carries a raw of ~960, a
                    // Settler "worth 130" ~1 560. The Score lane's
                    // +180 never wins that contest — which is why the
                    // Score lane builds no wonders either. Fifteen
                    // host score points at ~100 raw each puts a
                    // 220-cost wonder at ~80 in a 20-production city
                    // (above a Library, below a Settler) and ~30 in a
                    // 5-production one (below both) — strong cities
                    // race, weak ones keep developing.
                    //
                    // ★★★★ AND HIGHER AS THE TALLY APPROACHES. The
                    // fifteen points are the same whatever the wonder
                    // costs, but the cost climbs by era (220 ancient,
                    // 700–1 000 renaissance and later) while this
                    // seat's production stays at 15–40, so at a fixed
                    // +1 500 the arm went quiet exactly when the tally
                    // was near: run civvis-20260816T030249Z (918
                    // against 967 at t243, eleven techs ahead) started
                    // no wonder at all between t112 and t174, and
                    // finished four. Late in the game a building's
                    // yields have little left to compound, and a
                    // wonder's fifteen points are the densest score
                    // production buys, so the bonus rises with the
                    // game's progress: ×1 at the start, ×2 at the
                    // midpoint, ×3 at the tally. The completion guards
                    // above (a wonder that cannot finish, or would take
                    // most of what is left) still refuse.
                    LIVE_WONDER_RACE_BONUS
                        * Self::live_wonder_race_scale(g)
                        * if bargain_race {
                            (CHEAPEST_WONDER_TURNS / turns.max(1.0)).min(4.0)
                        } else {
                            1.0
                        }
                } else if tally_opens {
                    // The fifteen points, and nothing else. No lane
                    // ramp and no flat sweetener: the density bar in
                    // `tally_opens` has already established that this
                    // wonder is worth its production, so the ranking's
                    // own `raw / (7 + turns)` is left to decide whether
                    // it beats the Settler or the district beside it.
                    Self::wonder_tally_value()
                } else if plan.strategy == GrandStrategy::Culture {
                    320.0
                } else if self.victory_target == Some(VictoryTarget::Score) {
                    180.0
                } else {
                    0.0
                }
                + if wonder_civ { 120.0 } else { 0.0 }
                // Priced whichever gate opened the lane: on a Culture
                // plan or a Score target the arm was already willing to
                // build a wonder, and this is what decides *which* one.
                + strategic_value
        }
    }

    /// The `Item::Project` arm: what `project` is worth to this city.
    pub(super) fn project_production_value(
        &self,
        frame: &ProductionFrame<'_>,
        project: &Name,
    ) -> f64 {
        let ProductionFrame {
            g,
            pid,
            cid,
            plan,
            city,
            turns,
            remaining_turns,
            threatened,
            strategic_land_force_gap,
            ..
        } = *frame;
        let spec = &g.rules.projects[project];
        let space_race = Game::is_space_race_project(project.as_str());
        let repeatable_economic_project =
            spec.repeatable && (!spec.completion_gpp.is_empty() || !spec.ongoing_yields.is_empty());
        // On large No-Barbarians planning boards, Industrial Zone Logistics
        // powering completed Terrestrial Laser Stations is an active Space
        // Race accelerator (Projects_XP2 gives full Power while active).
        // Scoring it at -10,000 under `strategic_land_force_gap` triggered
        // `recovery_preemption` and ping-ponged it against unpowered lasers.
        let powers_terrestrial_lasers = self.large_no_barbarians_planning_game(g)
            && project == "industrial_zone_logistics"
            && g.laser_power_shortfall(cid)
            && g.players[pid]
                .science_projects
                .contains("exoplanet_expedition");
        let forbidden_project = (!powers_terrestrial_lasers
            && strategic_land_force_gap
            && repeatable_economic_project)
            // Never destroy our own Power Plants for a Climate Accords
            // competition score (mirrors `diplo_competition_claim.rs`, which
            // explicitly skips `consumes_buildings` projects; Game 4 p5
            // Thessalonica t231 scored decommission_coal_power_plant at 546).
            || (self.plays_planning_rules()
                && spec.requires_host_competition()
                && !spec.consumes_buildings.is_empty())
            // Do not spend city queues on scored World Congress competitions
            // (`send_aid`, `train_athletes`, `train_astronauts`) while the
            // empire is in Recovery losing ground at home or this city itself
            // is threatened or recently attacked (Series 3 Game 3 p1/p4 and
            // Game 4 p5 queued 340 wartime competition projects during Recovery,
            // displacing walls and defenses while losing 6-8 cities).
            || (self.plays_planning_rules()
                && spec.requires_host_competition()
                && (plan.strategy == GrandStrategy::Recovery
                    || threatened
                    || (city.last_attacked > 0
                        && g.turn.saturating_sub(city.last_attacked) <= 4)))
            || (space_race
                && (!g.victory_conditions.science
                    || (self.victory_target.is_some()
                        && self.victory_target != Some(VictoryTarget::Science)
                        // See `lane_release_when_hopeless`. The live King seat
                        // stood a Spaceport at turn 225 and launched nothing from
                        // it: on `--victory diplomatic` every launch project this
                        // arm can offer is refused here, whatever the seat's
                        // science lead. A lost lane does not get to forbid the
                        // victory that is still open, and a Domination seat
                        // answering the space race (`!space_race_unavailable`)
                        // must not have its launches vetoed here either.
                        && ((self.victory_target == Some(VictoryTarget::Domination)
                            && self.space_race_unavailable(g))
                            || (self.victory_target != Some(VictoryTarget::Domination)
                                && !self.lane_lost)))))
            || turns > remaining_turns * 0.8;
        if forbidden_project {
            -10_000.0
        } else {
            let completed = g.players[pid].science_projects.len() as f64;
            match project.as_str() {
                "repair_outer_defenses" => {
                    900.0
                        + f64::from(g.broken_wall(city)) * 12.0
                        + if threatened { 1_500.0 } else { 0.0 }
                }
                // Nobody has priced a new seat for the Capital.
                "cothon_capital_move" => -10_000.0,
                // Nor a leader's own project.
                _ if spec.leader.is_some() => -10_000.0,
                "recommission_reactor" => {
                    if city.reactor_age <= 12 {
                        -10_000.0
                    } else {
                        // Maintenance becomes urgent as the reactor's
                        // per-turn accident risk compounds. A fresh
                        // plant must never monopolize production just
                        // because this is a repeatable project.
                        500.0 + (city.reactor_age - 10) as f64 * 75.0
                    }
                }
                "convert_reactor_to_coal"
                | "convert_reactor_to_oil"
                | "convert_reactor_to_uranium" => {
                    let target = match project.as_str() {
                        "convert_reactor_to_coal" => "coal",
                        "convert_reactor_to_oil" => "oil",
                        _ => "uranium",
                    };
                    // Live Series 4 Game 5 (HolyRoller Amsterdam t145, SiegeTheDay
                    // three cities at once): during an active major war, never start
                    // a reactor conversion under Recovery survival or convert an
                    // already-powered plant to Uranium (which burns 200 Prod and
                    // Uranium income needed for defense).
                    let wartime_skip = self.plays_planning_rules()
                        && g.item_invested_production(city.id, frame.item) <= 0.0
                        && g.at_war_with_a_major(pid)
                        && (plan.strategy == GrandStrategy::Recovery
                            || (target == "uranium" && g.city_is_powered(city)));
                    if wartime_skip
                        || (target != "uranium"
                            && self.diplomatic_lane_refuses_fossil_power("coal_power_plant"))
                        || Self::reactor_switch_gains_nothing(g, pid, city, frame.item, target)
                    {
                        -10_000.0
                    } else {
                        Self::stock_power_plant_value(g, pid, target)
                    }
                }
                "carbon_recapture" => {
                    if (g.global_co2_emissions() <= f64::EPSILON
                        && plan.strategy != GrandStrategy::Diplomacy)
                        || (self.plays_planning_rules()
                            && (!g.victory_conditions.diplomatic
                                || (plan.strategy == GrandStrategy::Recovery
                                    && g.at_war_with_a_major(pid))))
                    {
                        -10_000.0
                    } else {
                        450.0
                            + g.climate_phase as f64 * 260.0
                            + (g.players[pid].co2_emissions.max(0.0) / 500.0).min(800.0)
                            + if plan.strategy == GrandStrategy::Diplomacy {
                                900.0
                            } else {
                                0.0
                            }
                    }
                }
                "manhattan_project"
                | "operation_ivy"
                | "build_nuclear_device"
                | "build_thermonuclear_device" => {
                    let space_race_nuclear_hold = self.large_no_barbarians_planning_game(g)
                        && plan.strategy != GrandStrategy::Conquest
                        && self.active_victory_target(g) != Some(VictoryTarget::Domination)
                        && (Self::holds_a_spaceport(g, cid)
                            || g.players[pid]
                                .science_projects
                                .contains("launch_mars_colony")
                            || g.players[pid]
                                .science_projects
                                .contains("exoplanet_expedition"));
                    if space_race_nuclear_hold {
                        -10_000.0
                    } else {
                        self.nuclear_project_value(g, pid, project, plan)
                    }
                }
                "industrial_zone_logistics" if powers_terrestrial_lasers => 1_800.0,
                _ if spec.requires_host_competition() => {
                    // See `competition_victory_points`: first place in
                    // a scored competition pays one or two of the
                    // twenty a diplomatic victory needs, and only the
                    // competition's own score was ever priced.
                    //
                    // When Diplomatic Victory is disabled (e.g. CPL tournament
                    // rules), pure DVP competitions (`send_aid`, military aid,
                    // Climate Accords) pay zero victory value, and World Games
                    // / Space Station only pay for their matching Culture /
                    // Science lanes. Skip them so core cities stop sinking
                    // dozens of late-game turns into dead Aid projects.
                    let racing_culture = plan.strategy == GrandStrategy::Culture
                        || self.active_victory_target(g) == Some(VictoryTarget::Culture);
                    let racing_science = plan.strategy == GrandStrategy::Science
                        || self.active_victory_target(g) == Some(VictoryTarget::Science);
                    let value = spec
                        .host_competition_kinds()
                        .filter(|kind| {
                            if !self.plays_planning_rules() || g.victory_conditions.diplomatic {
                                return true;
                            }
                            match *kind {
                                "EMERGENCY_SEND_AID"
                                | "EMERGENCY_SEND_MILITARY_AID"
                                | "EMERGENCY_CLIMATE_ACCORDS" => false,
                                "EMERGENCY_WORLD_GAMES" => racing_culture,
                                "EMERGENCY_SPACE_STATION" => racing_science,
                                _ => true,
                            }
                        })
                        .map(|kind| {
                            self.host_competition_score_value(
                                g,
                                pid,
                                kind,
                                spec.competition_score,
                                turns,
                            ) + self.competition_victory_point_value(
                                g,
                                pid,
                                plan,
                                kind,
                                spec.competition_score,
                            )
                        })
                        .fold(0.0, f64::max);
                    // A host-unlocked project that cannot complete
                    // before the current competition expires is not a
                    // neutral fallback: letting it win a tie would
                    // replace a real build with a refused stale order.
                    if value > 0.0 {
                        value
                    } else {
                        -10_000.0
                    }
                }
                _ if space_race => {
                    3_300.0
                        + completed * 220.0
                        + if plan.strategy == GrandStrategy::Science {
                            650.0
                        } else {
                            0.0
                        }
                }
                _ if !spec.completion_gpp.is_empty()
                    || !spec.ongoing_yields.is_empty()
                    || spec.full_power_while_active
                    || project == "bread_and_circuses" =>
                {
                    self.district_project_value(g, pid, cid, project, plan)
                }
                // Scenario and future projects without an understood
                // economic effect remain legal, but cannot crowd out
                // infrastructure solely because they are repeatable.
                _ => 180.0,
            }
        }
    }
}

#[cfg(test)]
mod first_campus_theater_credit_tests {
    use super::*;
    use crate::game::{HostMenuEntry, VictoryConditions};
    use crate::setup::{GameSpeed, MapScript};
    use std::sync::Arc;

    fn native_campus_fixture(major_seats: usize) -> (Game, u32, u32) {
        let mut g = Game::new_full(major_seats, 40, 24, 18_420, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        let cid = g.found_city_for(0, (5, 5), None);
        let other = g.found_city_for(0, (15, 8), None);
        g.found_city_for(1, (18, 13), None);
        if major_seats == 3 {
            g.found_city_for(2, (26, 10), None);
        }
        g.players[0].civ = "Scythia".into();
        g.players[0].techs.insert(crate::name!("writing"));
        g.game_speed = GameSpeed::Online;
        g.map_script = MapScript::Pangaea;
        g.difficulty = "deity".into();
        g.turn = 65;
        g.victory_conditions = VictoryConditions {
            domination: true,
            score: true,
            science: false,
            culture: false,
            diplomatic: false,
            religious: false,
        };
        g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        g.cities.get_mut(&cid).unwrap().pop = 4;
        g.cities.get_mut(&cid).unwrap().production = 20.0;
        let campus = BasicAi::first_campus_item(&g, 0, cid).unwrap();
        Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(&campus),
                HostMenuEntry {
                    cost: Some(52.0),
                    turns: Some(5.0),
                },
            );
        (g, cid, other)
    }

    fn discount(g: &Game, cid: u32, threatened: bool, item: &Item) -> bool {
        let ai = AdvancedAi::targeting(VictoryTarget::Domination);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let counts = EmpireCounts::default();
        ai.native_small_pangaea_theater_yields_to_first_campus(&ProductionFrame {
            g,
            pid: 0,
            cid,
            item,
            plan: &plan,
            counts: &counts,
            city: &g.cities[&cid],
            city_count: g.player_city_ids(0).len(),
            specialization_active: false,
            turns: 5.0,
            remaining_turns: 185.0,
            threatened,
            strategic_land_force_gap: false,
        })
    }

    fn theater() -> Item {
        Item::District {
            district: crate::name!("theater_square"),
            pos: (6, 5),
        }
    }

    #[test]
    fn only_a_short_host_quoted_first_campus_in_a_safe_native_duel_discounts_theater() {
        let (mut g, cid, other) = native_campus_fixture(2);
        let item = theater();
        assert!(discount(&g, cid, false, &item));
        assert!(!discount(&g, cid, true, &item));
        g.victory_conditions.culture = true;
        assert!(!discount(&g, cid, false, &item));
        g.victory_conditions.culture = false;
        g.cities
            .get_mut(&other)
            .unwrap()
            .districts
            .insert(crate::name!("campus"), (16, 8));
        assert!(!discount(&g, cid, false, &item));
    }

    #[test]
    fn a_three_seat_empire_with_one_campus_may_begin_its_second_but_not_its_third() {
        let (mut g, cid, other) = native_campus_fixture(3);
        let item = theater();
        let campus = crate::name!("campus");
        g.cities
            .get_mut(&other)
            .unwrap()
            .districts
            .insert(campus, (16, 8));
        assert!(
            !discount(&g, cid, false, &item),
            "leave the small opening unchanged"
        );

        let third = g.found_city_for(0, (8, 13), None);
        g.found_city_for(0, (3, 19), None);
        let menu = Arc::make_mut(&mut g.host_buildable).get_mut(&cid).unwrap();
        menu.insert(
            Game::production_block_key(&item),
            HostMenuEntry {
                cost: Some(52.0),
                turns: None,
            },
        );
        assert!(discount(&g, cid, false, &item));
        assert!(!discount(&g, cid, true, &item));

        let campus_item = BasicAi::first_campus_item(&g, 0, cid).unwrap();
        Arc::make_mut(&mut g.host_buildable)
            .get_mut(&cid)
            .unwrap()
            .get_mut(&Game::production_block_key(&campus_item))
            .unwrap()
            .turns = None;
        assert!(
            !discount(&g, cid, false, &item),
            "do not invent a Production quote"
        );
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                production: 12.0,
                ..Default::default()
            },
        );
        assert!(
            discount(&g, cid, false, &item),
            "equal-price host menu and observed Production"
        );
        let idle_production = g.cities[&cid].production;
        let city = g.cities.get_mut(&cid).unwrap();
        city.queue = vec![item.clone()];
        city.production = 2.0;
        assert!(
            !discount(&g, cid, false, &item),
            "paid Theater cannot be displaced by this preference"
        );
        let city = g.cities.get_mut(&cid).unwrap();
        city.queue.clear();
        city.production = idle_production;

        g.cities.get_mut(&third).unwrap().queue = vec![Item::District {
            district: campus,
            pos: (9, 13),
        }];
        assert!(
            !discount(&g, cid, false, &item),
            "honor the second Campus already in progress"
        );
    }

    #[test]
    fn iz_support_nudge_rewards_aqueduct_beside_industrial_zone_and_caps_cleanly() {
        let mut g = Game::new_full(2, 24, 16, 44_341, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.improvement = None;
            tile.district = None;
            tile.district_foundation = None;
        }
        let cid = g.found_city_for(0, (8, 8), None);
        let iz_pos = (9, 8);
        let near_aq = (9, 7);
        let far_aq = (7, 8);
        for pos in [iz_pos, near_aq, far_aq] {
            let tiles = &mut g.cities.get_mut(&cid).unwrap().owned_tiles;
            if !tiles.contains(&pos) {
                tiles.push(pos);
            }
            g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(cid);
        }
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("industrial_zone"), iz_pos);
        g.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));

        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        let near = ai.iz_support_neighbor_adjacency_nudge(
            &g,
            0,
            crate::name!("aqueduct"),
            near_aq,
            GrandStrategy::Science,
        );
        let far = ai.iz_support_neighbor_adjacency_nudge(
            &g,
            0,
            crate::name!("aqueduct"),
            far_aq,
            GrandStrategy::Science,
        );
        let campus = ai.iz_support_neighbor_adjacency_nudge(
            &g,
            0,
            crate::name!("campus"),
            near_aq,
            GrandStrategy::Science,
        );
        assert!(
            near > 0.0 && near <= 24.0,
            "Aqueduct beside IZ gets a positive bounded nudge (got {near})"
        );
        assert_eq!(far, 0.0, "Aqueduct away from IZ gets no nudge");
        assert_eq!(campus, 0.0, "non-support districts get no nudge");

        let legacy = AdvancedAi::legacy();
        assert_eq!(
            legacy.iz_support_neighbor_adjacency_nudge(
                &g,
                0,
                crate::name!("aqueduct"),
                near_aq,
                GrandStrategy::Science,
            ),
            0.0,
            "AdvancedAi::legacy() stays bit-identical"
        );
    }

    #[test]
    fn climate_accords_decommission_does_not_score_positive_on_planning_seats() {
        let mut g = Game::new_full(2, 24, 16, 88_421, 300, 0, false);
        g.players[0].civ = "Rome".to_string();
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let center = g.units[&settler].pos;
        let cid = g.found_city_for(0, center, None);
        let iz_pos = g
            .nbrs(center)
            .into_iter()
            .find(|pos| g.map.get(*pos).is_some_and(|t| !g.rules.is_water(t)))
            .unwrap();
        g.map.tiles.get_mut(&iz_pos).unwrap().owner_city = Some(cid);
        g.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));
        let city = g.cities.get_mut(&cid).unwrap();
        if !city.owned_tiles.contains(&iz_pos) {
            city.owned_tiles.push(iz_pos);
        }
        city.districts
            .insert(crate::name!("industrial_zone"), iz_pos);
        city.buildings.extend([
            crate::name!("workshop"),
            crate::name!("factory"),
            crate::name!("coal_power_plant"),
        ]);
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                production: 80.0,
                ..Default::default()
            },
        );
        g.turn = 200;
        g.competition = Some(crate::game::Competition {
            kind: "EMERGENCY_CLIMATE_ACCORDS".to_string(),
            ends: 225,
            target: None,
            scores: BTreeMap::from([(1, 100.0)]),
            members: Default::default(),
        });
        g.board_written();

        let item = Item::Project {
            project: crate::name!("decommission_coal_power_plant"),
        };
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        let live = AdvancedAi::targeting(VictoryTarget::Religion);
        let counts = live.counts(&g, 0);
        assert!(
            live.production_value(&g, 0, cid, &item, &plan, &counts) < -1_000.0,
            "planning seat never scores decommissioning its own Coal Power Plant positive"
        );

        let mut frozen = AdvancedAi::targeting(VictoryTarget::Religion);
        frozen.set_rival_rules_frozen();
        assert!(
            frozen.production_value(&g, 0, cid, &item, &plan, &counts) > 0.0,
            "frozen rival preserves legacy Climate Accords project valuation parity"
        );
    }

    #[test]
    fn scored_competition_projects_stand_down_in_recovery_and_threatened_cities() {
        let mut g = Game::new_full(2, 20, 14, 9_156, 300, 0, false);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let center = g.units[&settler].pos;
        let cid = g.found_city_for(0, center, None);
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                production: 80.0,
                ..Default::default()
            },
        );
        g.turn = 200;
        g.replace_host_competitions(vec![
            crate::game::HostCompetition {
                kind: "EMERGENCY_WORLD_GAMES".to_string(),
                ends: 225,
                ours: 0.0,
                leader: 50.0,
                rival: None,
            },
            crate::game::HostCompetition {
                kind: "EMERGENCY_SEND_AID".to_string(),
                ends: 225,
                ours: 0.0,
                leader: 200.0,
                rival: None,
            },
        ]);
        g.board_written();

        let athletes = Item::Project {
            project: crate::name!("train_athletes"),
        };
        let send_aid = Item::Project {
            project: crate::name!("send_aid"),
        };
        let recovery = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        let threatened_peace = StrategicPlan {
            strategy: GrandStrategy::Diplomacy,
            target_player: None,
            target_city: None,
            threatened_city: Some(cid),
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        let calm_peace = StrategicPlan {
            strategy: GrandStrategy::Diplomacy,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };

        let live = AdvancedAi::targeting(VictoryTarget::Science);
        let counts = live.counts(&g, 0);
        for item in [&athletes, &send_aid] {
            assert!(
                live.production_value(&g, 0, cid, item, &recovery, &counts) < -1_000.0,
                "planning seat forbids scored competition projects during Recovery"
            );
            assert!(
                live.production_value(&g, 0, cid, item, &threatened_peace, &counts) < -1_000.0,
                "planning seat forbids scored competition projects in a threatened city"
            );
            assert!(
                live.production_value(&g, 0, cid, item, &calm_peace, &counts) > 0.0,
                "planning seat still prices scored competition projects in calm peacetime cities"
            );
        }

        let mut frozen = live.clone();
        frozen.set_rival_rules_frozen();
        let legacy = AdvancedAi::legacy();
        for item in [&athletes, &send_aid] {
            assert!(
                frozen.production_value(&g, 0, cid, item, &recovery, &counts) > 0.0,
                "frozen rival preserves pre-fix Recovery competition valuation"
            );
            assert!(
                legacy.production_value(&g, 0, cid, item, &recovery, &counts) > 0.0,
                "legacy controller preserves pre-fix Recovery competition valuation"
            );
        }
    }

    #[test]
    fn diplo_off_forbids_send_aid_and_filters_off_lane_competitions() {
        let mut g = Game::new_full(2, 20, 14, 9_157, 300, 0, false);
        g.victory_conditions.diplomatic = false;
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let center = g.units[&settler].pos;
        let cid = g.found_city_for(0, center, None);
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                production: 80.0,
                ..Default::default()
            },
        );
        g.turn = 140;
        g.replace_host_competitions(vec![
            crate::game::HostCompetition {
                kind: "EMERGENCY_SEND_AID".to_string(),
                ends: 165,
                ours: 0.0,
                leader: 200.0,
                rival: None,
            },
            crate::game::HostCompetition {
                kind: "EMERGENCY_WORLD_GAMES".to_string(),
                ends: 165,
                ours: 0.0,
                leader: 50.0,
                rival: None,
            },
            crate::game::HostCompetition {
                kind: "EMERGENCY_SPACE_STATION".to_string(),
                ends: 165,
                ours: 0.0,
                leader: 50.0,
                rival: None,
            },
        ]);
        g.board_written();

        let send_aid = Item::Project {
            project: crate::name!("send_aid"),
        };
        let athletes = Item::Project {
            project: crate::name!("train_athletes"),
        };
        let astronauts = Item::Project {
            project: crate::name!("train_astronauts"),
        };

        let sci_ai = AdvancedAi::targeting(VictoryTarget::Science);
        let sci_plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let counts = sci_ai.counts(&g, 0);
        assert!(
            sci_ai.production_value(&g, 0, cid, &send_aid, &sci_plan, &counts) < -1_000.0,
            "send_aid is forbidden when Diplomatic Victory is off"
        );
        assert!(
            sci_ai.production_value(&g, 0, cid, &athletes, &sci_plan, &counts) < -1_000.0,
            "World Games is skipped by Science seats when Diplomatic Victory is off"
        );
        assert!(
            sci_ai.production_value(&g, 0, cid, &astronauts, &sci_plan, &counts) > 0.0,
            "Space Station stays valuable for Science seats even when Diplomatic Victory is off"
        );

        let cul_ai = AdvancedAi::targeting(VictoryTarget::Culture);
        let cul_plan = StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        assert!(
            cul_ai.production_value(&g, 0, cid, &send_aid, &cul_plan, &counts) < -1_000.0,
            "send_aid is forbidden for Culture seats when Diplomatic Victory is off"
        );
        assert!(
            cul_ai.production_value(&g, 0, cid, &athletes, &cul_plan, &counts) > 0.0,
            "World Games stays valuable for Culture seats (Tourism/Amenities) when Diplomatic Victory is off"
        );
        assert!(
            cul_ai.production_value(&g, 0, cid, &astronauts, &cul_plan, &counts) < -1_000.0,
            "Space Station is skipped by Culture seats when Diplomatic Victory is off"
        );
    }

    #[test]
    fn planning_science_seat_allows_trade_and_civic_support_beside_standing_campus() {
        let mut g = Game::new_full(2, 24, 16, 77_321, 250, 0, false);
        g.turn = 100;
        let cid = g.found_city_for(0, (8, 8), None);
        g.found_city_for(0, (14, 8), None);
        g.found_city_for(0, (8, 13), None);
        let cap_pos = g.cities[&cid].pos;
        g.players[0].techs.insert(crate::name!("writing"));
        g.players[0].techs.insert(crate::name!("currency"));
        g.players[0].civics.insert(crate::name!("drama_poetry"));
        let nbrs: Vec<Pos> = g.nbrs(cap_pos).to_vec();
        let campus_pos = nbrs[0];
        let hub_pos = nbrs[1];
        let theater_pos = nbrs[2];
        for p in [campus_pos, hub_pos, theater_pos] {
            let t = g.map.tiles.get_mut(&p).unwrap();
            t.terrain = crate::name!("grassland");
            t.feature = None;
            t.hills = false;
            t.resource = None;
            t.owner_city = Some(cid);
            let owned = &mut g.cities.get_mut(&cid).unwrap().owned_tiles;
            if !owned.contains(&p) {
                owned.push(p);
            }
        }
        g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("campus"), campus_pos);
        g.board_written();

        let hub = Item::District {
            district: crate::name!("commercial_hub"),
            pos: hub_pos,
        };
        let theater = Item::District {
            district: crate::name!("theater_square"),
            pos: theater_pos,
        };
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_science_specializes_earlier();
        assert!(ai.phase_specialization_active(&g));
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let counts = ai.counts(&g, 0);
        assert!(
            ai.production_value(&g, 0, cid, &hub, &plan, &counts) > 0.0,
            "planning Science seat does not hard-veto Commercial Hub beside standing Campus"
        );
        assert!(
            ai.production_value(&g, 0, cid, &theater, &plan, &counts) > 0.0,
            "planning Science seat does not hard-veto Theater Square beside standing Campus before Globalization/Synthetic Technocracy"
        );

        let mut frozen = ai;
        frozen.set_rival_rules_frozen();
        assert!(
            frozen.production_value(&g, 0, cid, &hub, &plan, &counts) < -5_000.0,
            "frozen rival preserves legacy Science hard-veto on Commercial Hub without trade-route-network"
        );
        assert!(
            frozen.production_value(&g, 0, cid, &theater, &plan, &counts) < -5_000.0,
            "frozen rival preserves legacy Science hard-veto on Theater Square"
        );
    }

    #[test]
    fn industrial_science_skips_off_lane_wonders_and_culture_prices_trade_hub_with_frozen_parity() {
        let mut g = Game::new_full(4, 28, 18, 77_901, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
        }
        g.turn = 115;
        let cid = g.found_city_for(0, (6, 6), None);
        let pos = g.cities[&cid].pos;
        let nbrs: Vec<Pos> = g.nbrs(pos).to_vec();
        let hub_pos = nbrs[0];
        let wonder_pos = nbrs[1];
        for p in [hub_pos, wonder_pos] {
            g.map.tiles.get_mut(&p).unwrap().owner_city = Some(cid);
            if !g.cities[&cid].owned_tiles.contains(&p) {
                g.cities.get_mut(&cid).unwrap().owned_tiles.push(p);
            }
        }
        g.players[0].techs.insert(crate::name!("industrialization"));
        g.players[0].techs.insert(crate::name!("currency"));
        g.players[0].civics.insert(crate::name!("mass_media"));
        g.board_written();

        let sci_ai = AdvancedAi::targeting(VictoryTarget::Science);
        let sci_plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let broadway = Item::Wonder {
            wonder: crate::name!("broadway"),
            pos: wonder_pos,
        };
        let counts = sci_ai.counts(&g, 0);
        assert!(
            sci_ai.production_value(&g, 0, cid, &broadway, &sci_plan, &counts) < -5_000.0,
            "planning Industrial+ Science seat declines off-lane Broadway wonder"
        );

        let cul_ai = AdvancedAi::targeting(VictoryTarget::Culture);
        let cul_plan = StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let hub = Item::District {
            district: crate::name!("commercial_hub"),
            pos: hub_pos,
        };
        let cul_counts = cul_ai.counts(&g, 0);
        let live_hub = cul_ai.production_value(&g, 0, cid, &hub, &cul_plan, &cul_counts);
        let mut frozen_cul = cul_ai;
        frozen_cul.set_rival_rules_frozen();
        let frozen_hub = frozen_cul.production_value(&g, 0, cid, &hub, &cul_plan, &cul_counts);
        assert!(
            live_hub > frozen_hub + 5.0,
            "planning Culture seat with trade capacity below rival count boosts Commercial Hub ({live_hub} vs {frozen_hub})"
        );
    }

    #[test]
    fn no_diplo_skips_carbon_recapture_and_wartime_recovery_skips_reactor_switches() {
        let mut g = Game::new_full(2, 28, 18, 77_902, 250, 0, false);
        g.turn = 145;
        let cid = g.found_city_for(0, (6, 6), None);
        let _rival = g.found_city_for(1, (20, 12), None);
        crate::game::install_test_district(&mut g, cid, "industrial_zone");
        g.cities.get_mut(&cid).unwrap().buildings.extend([
            crate::name!("workshop"),
            crate::name!("factory"),
            crate::name!("coal_power_plant"),
        ]);
        g.players[0].techs.insert(crate::name!("nuclear_fission"));
        g.players[0]
            .civics
            .insert(crate::name!("global_warming_mitigation"));
        g.climate_phase = 5;
        g.players[0].co2_emissions = 500.0;
        g.players[0].city_power.insert(cid, 5.0);
        std::sync::Arc::make_mut(&mut g.observed_strategic_income_adjustments)
            .entry(0)
            .or_default()
            .insert(crate::name!("uranium"), 4.0);
        g.board_written();

        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        let carbon = Item::Project {
            project: crate::name!("carbon_recapture"),
        };
        let to_uranium = Item::Project {
            project: crate::name!("convert_reactor_to_uranium"),
        };
        let peace_plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let counts = ai.counts(&g, 0);

        // Diplomatic ON in peacetime: both projects still price positively.
        g.victory_conditions.diplomatic = true;
        assert!(ai.production_value(&g, 0, cid, &carbon, &peace_plan, &counts) > 0.0);
        assert!(ai.production_value(&g, 0, cid, &to_uranium, &peace_plan, &counts) > 0.0);

        // Diplomatic OFF (CPL rules): planning seat refuses carbon_recapture, frozen keeps legacy.
        g.victory_conditions.diplomatic = false;
        assert!(ai.production_value(&g, 0, cid, &carbon, &peace_plan, &counts) < -5_000.0);
        assert!(frozen.production_value(&g, 0, cid, &carbon, &peace_plan, &counts) > 0.0);

        // Active major war: already-powered plant skips Uranium conversion; Recovery skips
        // both carbon_recapture (even with Diplo ON) and any unstarted reactor conversion.
        g.victory_conditions.diplomatic = true;
        g.at_war.insert((0, 1));
        assert!(ai.production_value(&g, 0, cid, &to_uranium, &peace_plan, &counts) < -5_000.0);
        let recovery_plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: Some(1),
            target_city: None,
            threatened_city: Some(cid),
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        g.players[0].city_power.insert(cid, 0.0);
        assert!(ai.production_value(&g, 0, cid, &to_uranium, &recovery_plan, &counts) < -5_000.0);
        assert!(ai.production_value(&g, 0, cid, &carbon, &recovery_plan, &counts) < -5_000.0);
        assert!(frozen.production_value(&g, 0, cid, &carbon, &recovery_plan, &counts) > 0.0);
    }

    #[test]
    fn large_nobarb_culture_campus_cap_conquest_campus_and_answering_domination_launch() {
        let mut g = Game::new_full(6, 74, 46, 903_109, 250, 0, false);
        g.barb_pid = None;
        g.victory_conditions.science = true;
        g.victory_conditions.culture = true;
        g.players[0].techs = g.rules.techs.keys().copied().collect();
        g.players[0].techs.remove(&crate::name!("computers"));

        let mut cids = Vec::new();
        for i in 0..8 {
            let cid = g.found_city_for(0, (4 + i * 7, 8), None);
            cids.push(cid);
        }
        for &cid in &cids[0..4] {
            let pos = g.cities[&cid].pos;
            let nbrs = g.nbrs(pos);
            g.cities
                .get_mut(&cid)
                .unwrap()
                .districts
                .insert(crate::name!("theater_square"), nbrs[0]);
            g.cities
                .get_mut(&cid)
                .unwrap()
                .districts
                .insert(crate::name!("campus"), nbrs[1]);
        }
        // Fifth city has no Theater Square yet; large No-Barbarians Culture
        // seat with 4 standing Campuses and 4 Theater Squares still values a 5th Campus.
        let fifth = cids[4];
        let site = g.nbrs(g.cities[&fifth].pos)[0];
        g.map.tiles.get_mut(&site).unwrap().terrain = crate::name!("plains");
        g.map.tiles.get_mut(&site).unwrap().feature = None;
        g.board_written();

        let campus = Item::District {
            district: crate::name!("campus"),
            pos: site,
        };
        let cul_ai = AdvancedAi::targeting(VictoryTarget::Culture);
        let cul_plan = StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 8,
            assessed_turn: g.turn,
        };
        let cul_counts = cul_ai.counts(&g, 0);
        let cul_val = cul_ai.production_value(&g, 0, fifth, &campus, &cul_plan, &cul_counts);
        let mut frozen_cul = cul_ai.clone();
        frozen_cul.set_rival_rules_frozen();
        let frozen_cul_val =
            frozen_cul.production_value(&g, 0, fifth, &campus, &cul_plan, &cul_counts);
        assert!(
            cul_val > frozen_cul_val + 1.0,
            "large No-Barbarians Culture seat should still prize a 5th Campus before Computers ({cul_val} vs {frozen_cul_val})"
        );

        // Answering Domination seat must not have Space Race projects vetoed at -10,000.
        let pad_city = cids[0];
        let pad_pos = g.nbrs(g.cities[&pad_city].pos)[2];
        let iz_pos = g.nbrs(g.cities[&pad_city].pos)[3];
        {
            let city = g.cities.get_mut(&pad_city).unwrap();
            city.pop = 8;
            city.districts.insert(crate::name!("spaceport"), pad_pos);
            city.districts
                .insert(crate::name!("industrial_zone"), iz_pos);
            city.buildings.push(crate::name!("workshop"));
            city.buildings.push(crate::name!("factory"));
        }
        g.board_written();
        let mut dom_ai = AdvancedAi::targeting(VictoryTarget::Domination);
        dom_ai.enable_domination_joins_the_race();
        let sat = Item::Project {
            project: crate::name!("launch_earth_satellite"),
        };
        let conq_plan = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 8,
            assessed_turn: g.turn,
        };
        let dom_counts = dom_ai.counts(&g, 0);
        assert!(
            dom_ai.production_value(&g, 0, pad_city, &sat, &conq_plan, &dom_counts) < -5_000.0,
            "non-answering Domination keeps Space Race project veto"
        );
        dom_ai.science_drive = Some(super::science_victory_drive::ScienceDrive {
            since: 120,
            reviewed: 120,
            standing: super::science_victory_drive::ScienceStanding::default(),
            launch_city: Some(pad_city),
            assigned: false,
            answering: true,
        });
        assert!(
            dom_ai.production_value(&g, 0, pad_city, &sat, &conq_plan, &dom_counts) > 0.0,
            "answering Domination must not veto Space Race projects"
        );
    }

    #[test]
    fn large_nobarb_science_lifts_specialization_city_and_trade_district_caps() {
        let mut g = Game::new_full(6, 74, 46, 914_302, 250, 0, false);
        g.game_speed = crate::setup::GameSpeed::Online;
        g.turn = 130; // past specialization_active
        g.players[0].techs.insert(crate::name!("writing"));
        g.players[0].techs.insert(crate::name!("currency"));
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        for pos in g.map.tiles.keys().copied().collect::<Vec<_>>() {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.owner_city = None;
            g.players[0].explored.insert(pos);
        }
        let mut cids = Vec::new();
        for idx in 0..6 {
            let pos = (10 + idx * 6, 14);
            let cid = g.found_city_for(0, pos, None);
            let nbrs = g.nbrs(pos);
            let city = g.cities.get_mut(&cid).unwrap();
            city.pop = 7;
            city.districts.insert(crate::name!("campus"), nbrs[0]);
            if idx < 4 {
                city.districts
                    .insert(crate::name!("commercial_hub"), nbrs[1]);
                city.buildings.push(crate::name!("market"));
            }
            cids.push(cid);
        }
        g.board_written();

        let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
        sci.enable_wide_map_capacity();
        sci.plan_city_target = true;
        sci.enable_land_grab();
        sci.enable_good_land_lifts_the_city_target();
        let mut frozen = sci.clone();
        frozen.set_rival_rules_frozen();

        // 1. Large No-Barbarians assigned Science seat keeps desired_cities >= 10
        //    past specialization_active, while frozen rivals clamp to the legacy cap.
        let sci_plan = sci.assess(&g, 0);
        let frozen_plan = frozen.assess(&g, 0);
        assert!(
            sci_plan.desired_cities >= 10,
            "large No-Barbarians Science should not clamp below 10 cities: {}",
            sci_plan.desired_cities
        );
        assert!(
            frozen_plan.desired_cities <= super::SCIENCE_CITY_TARGET_CAP,
            "frozen Science keeps legacy specialization cap: {}",
            frozen_plan.desired_cities
        );

        // 2. With 6 cities and 5 trade capacity (>= 6/2 + 1 = 4, < 6), the 5th
        //    Campus city still admits Commercial Hub while frozen vetoes it.
        assert!(g.trade_capacity(0) >= 4 && (g.trade_capacity(0) as usize) < 6);
        let fifth = cids[4];
        let hub_pos = g.nbrs(g.cities[&fifth].pos)[1];
        let hub = Item::District {
            district: crate::name!("commercial_hub"),
            pos: hub_pos,
        };
        let counts = sci.counts(&g, 0);
        let live_val = sci.production_value(&g, 0, fifth, &hub, &sci_plan, &counts);
        let frozen_val = frozen.production_value(&g, 0, fifth, &hub, &frozen_plan, &counts);
        assert!(
            live_val > -5_000.0 && frozen_val <= -9_999.0,
            "planning Science should allow Commercial Hub up to city_count trade capacity (live={live_val}, frozen={frozen_val})"
        );
    }

    #[test]
    fn large_nobarb_preserves_laser_power_logistics_and_blocks_spaceport_manhattan() {
        let mut g = Game::new_full(6, 74, 46, 914_411, 250, 0, false);
        g.barb_pid = None;
        g.turn = 152;
        g.game_speed = crate::setup::GameSpeed::Online;
        g.victory_conditions.science = true;
        g.players[0].techs = g.rules.techs.keys().copied().collect();
        g.players[0]
            .science_projects
            .insert("exoplanet_expedition".to_string());
        for pos in g.map.tiles.keys().copied().collect::<Vec<_>>() {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.owner_city = None;
            g.players[0].explored.insert(pos);
        }
        let cid = g.found_city_for(0, (12, 12), None);
        let nbrs = g.nbrs((12, 12));
        {
            let city = g.cities.get_mut(&cid).unwrap();
            city.pop = 12;
            city.districts.insert(crate::name!("spaceport"), nbrs[0]);
            city.districts
                .insert(crate::name!("industrial_zone"), nbrs[1]);
            city.buildings.push(crate::name!("workshop"));
            city.buildings.push(crate::name!("factory"));
        }
        g.host_laser_power_shortfalls.insert(cid);
        // Enemy military gap puts `strategic_land_force_gap = true` and opens
        // nuclear war demand against rival 1.
        let rival_city = g.found_city_for(1, (20, 12), None);
        g.cities.get_mut(&rival_city).unwrap().pop = 12;
        g.record_contact(0, 1);
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        for idx in 0..8 {
            g.spawn_test_unit("modern_armor", 1, (20 + (idx % 4), 13 + (idx / 4)));
        }
        g.players[0].city_power.insert(cid, 0.0);
        g.board_written();
        assert!(g.laser_power_shortfall(cid), "fixture: unpowered laser");

        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        let dom_ai = AdvancedAi::targeting(VictoryTarget::Domination);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: Some(1),
            target_city: Some(rival_city),
            threatened_city: None,
            desired_cities: 8,
            assessed_turn: g.turn,
        };
        let counts = ai.counts(&g, 0);
        let logistics = Item::Project {
            project: crate::name!("industrial_zone_logistics"),
        };
        let manhattan = Item::Project {
            project: crate::name!("manhattan_project"),
        };

        // 1. Laser-powering Industrial Zone Logistics is exempt from
        //    `strategic_land_force_gap` -10,000 veto on large No-Barbarians
        //    boards, while frozen rivals and Barbarian games keep parity.
        let live_log = ai.production_value(&g, 0, cid, &logistics, &plan, &counts);
        let frozen_log = frozen.production_value(&g, 0, cid, &logistics, &plan, &counts);
        assert!(
            live_log > 0.0 && frozen_log <= -9_999.0,
            "laser-powering logistics must not be vetoed on large No-Barbarians (live={live_log}, frozen={frozen_log})"
        );
        let mut barb_g = g.clone();
        barb_g.barb_pid = Some(99);
        assert!(
            ai.production_value(&barb_g, 0, cid, &logistics, &plan, &counts) <= -9_999.0,
            "Barbarian game keeps historical logistics parity"
        );

        // 2. Non-Domination Spaceport city refuses Manhattan Project on large
        //    No-Barbarians boards; Domination, Barbarian, and frozen rivals keep parity.
        let live_nuke = ai.production_value(&g, 0, cid, &manhattan, &plan, &counts);
        let frozen_nuke = frozen.production_value(&g, 0, cid, &manhattan, &plan, &counts);
        let barb_nuke = ai.production_value(&barb_g, 0, cid, &manhattan, &plan, &counts);
        let dom_nuke = dom_ai.production_value(&g, 0, cid, &manhattan, &plan, &counts);
        assert!(
            live_nuke <= -9_999.0,
            "non-Domination Spaceport city must refuse Manhattan Project ({live_nuke})"
        );
        assert_eq!(
            barb_nuke, frozen_nuke,
            "Barbarian game preserves exact nuclear scoring parity"
        );
        assert_eq!(
            dom_nuke, frozen_nuke,
            "Domination seat preserves exact nuclear scoring parity"
        );
    }
}
