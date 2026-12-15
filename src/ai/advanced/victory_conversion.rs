//! Ten independent experiments that convert an empire into a victory.
//! Forecasts are estimates, never legality overrides. All effects are zero
//! with their switch off; the existing recovery, capture and purchase gates
//! remain authoritative. No win-rate uplift is assumed by these constants.

use super::*;
use crate::game::{expected_damage, QuickDeal};
use crate::shared_sort::SharedSort;
use std::collections::VecDeque;

/// The production picker has already priced construction and its raw value.
#[derive(Clone, Copy)]
pub(super) struct ProductionQuote {
    pub(super) turns: f64,
    pub(super) raw: f64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct ConversionState {
    samples: BTreeMap<usize, VecDeque<(u32, GrandStrategy, f64)>>,
    pub(super) horizon: Option<f64>,
    pub(super) parks: BTreeSet<Pos>,
    pub(super) resorts: BTreeSet<Pos>,
    woods: BTreeSet<Pos>,
    pub(super) upgrade_goal: Option<Name>,
    pub(super) upgrade_units: Vec<u32>,
    pub(super) upgrade_reserve: f64,
    upgrade_started: Option<u32>,
}

/// At least five turns of movement in the *same* victory counter are needed.
/// Flat or falling progress supplies no deadline, rather than an infinite
/// urgency. Values above 100 are useful for the strict culture finish line.
fn closing_eta(samples: &VecDeque<(u32, GrandStrategy, f64)>) -> Option<f64> {
    let &(now, lane, progress) = samples.back()?;
    let &(then, _, before) = samples
        .iter()
        .find(|(turn, old_lane, _)| *old_lane == lane && now.saturating_sub(*turn) >= 5)?;
    let rate = (progress - before) / now.saturating_sub(then).max(1) as f64;
    (rate > 0.05).then(|| ((101.0 - progress) / rate).max(1.0))
}

impl AdvancedAi {
    fn conversion_culture(&self, g: &Game) -> bool {
        g.victory_conditions.culture
            && self.active_victory_target(g) == Some(VictoryTarget::Culture)
    }

    fn conversion_domination(&self, g: &Game) -> bool {
        self.active_victory_target(g) == Some(VictoryTarget::Domination)
    }

    /// Called once at turn start, before research, diplomacy or spending.
    pub(super) fn observe_victory_conversion(&mut self, g: &Game, pid: usize) {
        self.conversion.horizon = None;
        if self.victory_deadline_budget
            && (self.conversion_culture(g) || self.conversion_domination(g))
        {
            for player in &g.players {
                if !player.alive
                    || player.is_minor
                    || player.is_barbarian
                    || (player.id != pid
                        && (!g.has_met(pid, player.id) || g.same_team(pid, player.id)))
                {
                    continue;
                }
                let focus = self.rival_victory_pressure(g, player.id);
                let (lane, progress) = if player.id == pid && self.conversion_culture(g) {
                    let bar = g
                        .players
                        .iter()
                        .filter(|p| {
                            p.id != pid
                                && p.alive
                                && !p.is_minor
                                && !p.is_barbarian
                                && !g.same_team(pid, p.id)
                        })
                        .map(|p| g.domestic_tourists(p.id))
                        .max()
                        .unwrap_or(1)
                        .max(1);
                    (
                        GrandStrategy::Culture,
                        100.0 * g.foreign_tourists(pid) as f64 / bar as f64,
                    )
                } else if player.id == pid && self.conversion_domination(g) {
                    let capitals: Vec<_> = g
                        .cities
                        .values()
                        .filter(|c| {
                            c.is_capital
                                && !g.players[c.original_owner].is_minor
                                && !g.players[c.original_owner].is_barbarian
                        })
                        .collect();
                    (
                        GrandStrategy::Conquest,
                        100.0 * capitals.iter().filter(|c| c.owner == pid).count() as f64
                            / capitals.len().max(1) as f64,
                    )
                } else {
                    (focus.strategy, focus.progress as f64)
                };
                let samples = self.conversion.samples.entry(player.id).or_default();
                if samples
                    .back()
                    .is_some_and(|(t, l, _)| *t > g.turn || *l != lane)
                {
                    samples.clear();
                }
                if samples.back().is_some_and(|(t, _, _)| *t == g.turn) {
                    samples.pop_back();
                }
                samples.push_back((g.turn, lane, progress));
                while samples.front().is_some_and(|(t, _, _)| {
                    g.turn.saturating_sub(*t) > g.standard_duration(30).max(10)
                }) {
                    samples.pop_front();
                }
            }
            let ours = self
                .conversion
                .samples
                .get(&pid)
                .and_then(closing_eta)
                .unwrap_or(f64::INFINITY);
            let rival = self
                .conversion
                .samples
                .iter()
                .filter(|(other, samples)| {
                    **other != pid
                        && g.players[**other].alive
                        && !g.same_team(pid, **other)
                        && samples.back().is_some_and(|(turn, _, _)| *turn == g.turn)
                })
                .filter_map(|(_, samples)| closing_eta(samples))
                .min_by(f64::total_cmp);
            self.conversion.horizon = rival.filter(|eta| *eta < ours);
        }
        self.plan_tourism_land(g, pid);
        self.plan_upgrade_window(g, pid);
    }

    pub(super) fn conversion_horizon(&self, g: &Game) -> f64 {
        let remaining = g
            .max_turns
            .min(g.game_speed.turn_limit())
            .saturating_sub(g.turn) as f64;
        if self.victory_deadline_budget {
            self.conversion
                .horizon
                .unwrap_or(remaining)
                .min(remaining)
                .max(1.0)
        } else {
            remaining.max(1.0)
        }
    }

    /// A legal building preview uses the engine's real housing, theming,
    /// power and tourism modifiers. The delta is native-model minus native-
    /// model, so live yield corrections cannot masquerade as an improvement.
    fn building_tourism_gain(g: &Game, pid: usize, cid: u32, building: Name) -> (f64, bool) {
        if g.cities[&cid].buildings.contains(&building) {
            return (0.0, false);
        }
        let mut after = g.speculative_clone();
        // A live housing snapshot pins existing placements. Compare both
        // counterfactuals using automatic housing, so adding a legal slot can
        // activate a work without claiming credit for unrelated rearranging.
        let (before, housing) = if g.observed_great_work_housing.is_none() {
            let _memo = g.query_memo();
            (g.tourism_per_turn_model(pid), g.housed_great_works(pid))
        } else {
            after.observed_great_work_housing = None;
            let _memo = after.query_memo();
            (
                after.tourism_per_turn_model(pid),
                after.housed_great_works(pid),
            )
        };
        after.cities.get_mut(&cid).unwrap().buildings.push(building);
        // A host-reported blocked creator is concrete supply. Count one
        // usable work conservatively; do not fabricate creator/era metadata
        // and thus do not invent a theme from an unidentified work.
        for need in &g.players[pid].live_great_person_activation_needs {
            if let Some(kind) = &need.required_great_work {
                let slots = &g.rules.buildings[building].great_work_slots;
                if (slots.contains_key(kind) || slots.contains_key("any"))
                    && after.can_house_additional_great_work(pid, kind)
                {
                    *after.players[pid]
                        .counters
                        .entry(format!("great_work:{kind}"))
                        .or_default() += 1;
                }
            }
        }
        let _memo = after.query_memo();
        (
            (after.tourism_per_turn_model(pid) - before).max(0.0),
            after.housed_great_works(pid) != housing,
        )
    }

    pub(super) fn conversion_production_adjustment(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        plan: &StrategicPlan,
        quote: ProductionQuote,
    ) -> f64 {
        let ProductionQuote { turns, raw } = quote;
        if raw <= 0.0 || plan.strategy == GrandStrategy::Recovery {
            return 0.0;
        }
        let culture = self.conversion_culture(g);
        let domination = self.conversion_domination(g);
        let mut bonus = 0.0;
        let horizon = self.conversion_horizon(g);
        if self.victory_deadline_budget
            && (culture || domination)
            && self.conversion.horizon.is_some()
        {
            let military = matches!(item, Item::Unit { unit } | Item::Formation { unit, .. } if g.rules.units[*unit].class == "military");
            let survival = plan.threatened_city == Some(cid)
                && (military || matches!(item, Item::Repair { .. } | Item::Building { .. }));
            if !survival {
                let long_investment = matches!(item, Item::Unit { unit } if *unit == "settler")
                    || matches!(item, Item::Wonder { .. });
                if turns >= horizon
                    || (long_investment && turns + g.standard_duration(25) as f64 >= horizon)
                {
                    bonus -= raw * 0.8;
                } else if (domination && military)
                    || (culture
                        && matches!(item, Item::Building { building } if !g.rules.buildings[*building].great_work_slots.is_empty()))
                {
                    bonus += raw * 0.25 * (1.0 - turns / horizon);
                }
            }
        }
        if culture && (self.culture_tourism_payback || self.great_work_completion_value) {
            if let Item::Building { building } = item {
                let spec = &g.rules.buildings[*building];
                if !spec.great_work_slots.is_empty()
                    || spec.effects.keys().any(|k| k.contains("tourism"))
                {
                    let (gain, completes_housing) =
                        Self::building_tourism_gain(g, pid, cid, *building);
                    if self.culture_tourism_payback {
                        let markets: f64 = g
                            .players
                            .iter()
                            .filter(|p| {
                                p.id != pid
                                    && p.alive
                                    && !p.is_minor
                                    && !p.is_barbarian
                                    && !g.same_team(pid, p.id)
                                    && g.has_met(pid, p.id)
                            })
                            .map(|p| g.international_tourism_multiplier(pid, p.id, false))
                            .sum();
                        bonus += (gain * (horizon - turns).max(0.0) * markets * 2.0).min(raw * 1.5);
                        if gain == 0.0 && spec.great_person_points.is_empty() {
                            bonus -= raw * 0.25;
                        }
                    }
                    if self.great_work_completion_value
                        && gain > 0.0
                        && !spec.great_work_slots.is_empty()
                        && completes_housing
                    {
                        bonus += (gain * 100.0).min(raw * 0.75);
                    }
                }
            }
        }
        if domination && (self.reinforce_before_stall || self.siege_positive_damage_budget) {
            bonus += self.conversion_reinforcement_bonus(g, pid, cid, item, plan, quote);
        }
        if self.capture_hold_chain && domination && g.cities[&cid].occupied_from.is_some() {
            let city = &g.cities[&cid];
            let rate = g.city_loyalty_per_turn(city);
            if matches!(item, Item::Repair { .. }) && (city.hp < CITY_MAX_HP || rate < 0.0) {
                bonus += raw * 0.75;
            }
            if let Item::Building { building } = item {
                let spec = &g.rules.buildings[*building];
                if rate < 0.0
                    && (spec.effects.get("loyalty_per_turn").copied().unwrap_or(0.0) > 0.0
                        || spec.amenity > 0.0)
                {
                    bonus += raw * 0.75;
                }
            }
        }
        if culture && self.tourism_land_reservation {
            if let Item::District { pos, .. } | Item::Wonder { pos, .. } = item {
                if self.conversion.parks.contains(pos) || self.conversion.resorts.contains(pos) {
                    bonus -= raw * 0.8;
                }
            }
        }
        bonus.clamp(-raw * 0.9, raw * 2.5)
    }

    /// Price the exact offered work transfer, including identity-based themes.
    /// The hypothetical trade never executes on the real game.
    pub(super) fn completion_deal_bonus(&self, g: &Game, pid: usize, deal: &QuickDeal) -> f64 {
        if !self.great_work_completion_value
            || !self.conversion_culture(g)
            || deal.category != "great_work"
            || deal.direction != "buy"
        {
            return 0.0;
        }
        let mut after = g.speculative_clone();
        if after
            .apply(
                pid,
                &Action::Trade {
                    player: deal.partner,
                    offer: Box::new(deal.offer.clone()),
                    request: Box::new(deal.request.clone()),
                },
            )
            .is_err()
        {
            return 0.0;
        }
        let after_tourism = {
            let _memo = after.query_memo();
            after.tourism_per_turn_model(pid)
        };
        let delta = (after_tourism - g.tourism_per_turn_model(pid)).max(0.0);
        let cost = deal.offer.gold.max(0.0)
            + deal.offer.gold_per_turn.max(0.0) * g.standard_duration(30) as f64;
        delta * self.conversion_horizon(g) / (1.0 + cost)
    }

    /// Reserve only for usable sites, shortly before their unlock. The clone
    /// grants the civic for *planning* and never changes the player's tree.
    fn tourism_opportunity(&self, g: &Game, pid: usize) -> Option<(Name, f64, u32)> {
        if !self.conversion_culture(g) {
            return None;
        }
        let mut choices = Vec::new();
        let has_conservation = g.players[pid]
            .civics
            .contains(&crate::name!("conservation"));
        let park_window =
            has_conservation || g.players[pid].civic.as_deref() == Some("conservation");
        let band_window = g.players[pid].civics.contains(&crate::name!("cold_war"))
            || g.players[pid].civic.as_deref() == Some("cold_war");
        if !park_window && !band_window {
            return None;
        }
        let mut future = g.speculative_clone();
        if park_window {
            future.players[pid]
                .civics
                .insert(crate::name!("conservation"));
        }
        if band_window {
            future.players[pid].civics.insert(crate::name!("cold_war"));
        }
        let mut parks = if park_window {
            future.national_park_sites(pid)
        } else {
            Vec::new()
        };
        parks.sort_by_key_shared(|site| {
            (
                std::cmp::Reverse(site.iter().map(|pos| g.tile_appeal(*pos)).sum::<i32>()),
                *site,
            )
        });
        parks.truncate(3);
        let active_naturalist = g
            .units
            .values()
            .any(|u| u.owner == pid && u.kind == "naturalist");
        let horizon = self.conversion_horizon(g);
        // Give each unit up to three purchase cities in the existing order.
        // A city with no offer should not consume one of its route probes.
        let mut cities = g.player_city_ids(pid);
        cities.sort_by_key_shared(|cid| {
            (
                parks
                    .iter()
                    .map(|site| g.wdist(g.cities[cid].pos, site[0]))
                    .min()
                    .unwrap_or(0),
                *cid,
            )
        });
        if park_window && !active_naturalist && !parks.is_empty() {
            // 023755Z, turns 163 and 177. Aduatuca was closest to the park
            // but could sell neither unit. The one empire-wide price made
            // that impossible purchase win over every actual Band and park.
            // Keep banking while Conservation is in research or we are
            // still short of Faith. The host omits unaffordable purchases,
            // but an actual (possibly discounted) quote takes precedence.
            let nominal = g.naturalist_purchase_cost(pid);
            let forecast = !has_conservation
                || (g.players[pid].faith < nominal
                    && !g.host_purchasable.is_empty()
                    && !cities.iter().any(|&cid| {
                        g.unit_purchase_cost(pid, cid, "naturalist", "faith")
                            .is_some()
                    }));
            let naturalist_moves = future.rules.units["naturalist"].moves.max(1.0);
            let park_appeals: Vec<f64> = parks
                .iter()
                .map(|site| {
                    site.iter()
                        .map(|pos| g.tile_appeal(*pos).max(0) as f64)
                        .sum::<f64>()
                })
                .collect();
            let sellers = cities.iter().copied().filter_map(|cid| {
                let cost = if !forecast && g.host_purchasable.contains_key(&cid) {
                    g.unit_purchase_cost(pid, cid, "naturalist", "faith")?
                } else {
                    nominal
                };
                Some((cid, cost))
            });
            for (cid, cost) in sellers.take(3) {
                let mut probe = future.speculative_clone();
                let uid = probe.spawn_unit("naturalist", pid, g.cities[&cid].pos);
                let best = parks
                    .iter()
                    .zip(&park_appeals)
                    .filter_map(|(site, &appeal)| {
                        let distance = site
                            .iter()
                            .filter_map(|pos| probe.route_distance(uid, *pos, 0))
                            .min()? as f64;
                        let active = (horizon - distance / naturalist_moves - 1.0).max(0.0);
                        Some(appeal * active)
                    })
                    .max_by(f64::total_cmp);
                // The next city's probe forks from `future` too: hand it the
                // region labels this one drew (see `adopt_routing_zones_of`).
                future.adopt_routing_zones_of(&probe);
                if let Some(value) = best.filter(|value| *value > 0.0) {
                    choices.push((value / cost.max(1.0), crate::name!("naturalist"), cost, cid));
                }
            }
        }
        if band_window {
            // The park shortlist can be on a different continent from
            // every stage. Give the three tour probes their own origins,
            // still requiring a real offer and a reachable venue below.
            if self.band_buys_near_the_stage {
                cities = self.band_purchase_cities(g, pid);
            }
            let band_moves = future.rules.units["rock_band"].moves.max(1.0);
            let mut base_venues: Option<Vec<(Pos, f64)>> = None;
            let mut probed = 0;
            for cid in cities {
                if probed == 3 {
                    break;
                }
                let Some(cost) = future.unit_purchase_cost(pid, cid, "rock_band", "faith") else {
                    continue;
                };
                probed += 1;
                let mut probe = future.speculative_clone();
                let uid = probe.spawn_unit("rock_band", pid, g.cities[&cid].pos);
                // A new band must take its free promotion before it can perform.
                // Use an actually offered starter promotion only in the preview.
                if let Some(promotion) = probe.available_promotions(uid).first().copied() {
                    probe
                        .units
                        .get_mut(&uid)
                        .unwrap()
                        .promotions
                        .insert(promotion);
                }
                // Every probe clones `future` with identical `next_id`, so each
                // spawned band gets the same `uid` and starter promotion, and
                // `rock_concert_ai_value` does not depend on the band's city.
                let cached_venues = base_venues.get_or_insert_with(|| {
                    probe
                        .map
                        .tiles
                        .iter()
                        .filter_map(|(pos, tile)| {
                            tile.owner_city?;
                            if !g.players[pid].explored.contains(pos) {
                                return None;
                            }
                            let value = probe.rock_concert_ai_value(pid, uid, *pos)?;
                            Some((*pos, value))
                        })
                        .collect()
                });
                if cached_venues.is_empty() {
                    break;
                }
                let city_pos = g.cities[&cid].pos;
                let mut venues: Vec<_> = cached_venues
                    .iter()
                    .map(|&(pos, value)| {
                        (value / (1.0 + g.wdist(city_pos, pos) as f64), value, pos)
                    })
                    .collect();
                venues.sort_by_shared(|a, b| b.0.total_cmp(&a.0).then(a.2.cmp(&b.2)));
                let best = venues
                    .into_iter()
                    .take(12)
                    .filter_map(|(_, value, pos)| {
                        let distance = probe.route_distance(uid, pos, 0)? as f64 / band_moves;
                        (distance + 1.0 < horizon).then_some(value / (1.0 + distance))
                    })
                    .max_by(f64::total_cmp);
                future.adopt_routing_zones_of(&probe);
                if let Some(value) = best {
                    choices.push((value / cost.max(1.0), crate::name!("rock_band"), cost, cid));
                }
            }
        }
        choices
            .into_iter()
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
            .map(|(_, kind, cost, cid)| (kind, cost, cid))
    }

    pub(super) fn conversion_faith_reserve(&self, g: &Game, pid: usize, ordinary: f64) -> f64 {
        if !self.culture_faith_reservation || !self.conversion_culture(g) {
            return ordinary;
        }
        self.tourism_opportunity(g, pid)
            .map(|(_, cost, _)| cost)
            .unwrap_or(0.0)
    }

    pub(super) fn conversion_culture_purchase(&self, g: &mut Game, pid: usize) -> bool {
        if !self.culture_faith_reservation || !self.conversion_culture(g) {
            return false;
        }
        if let Some((kind, _, cid)) = self.tourism_opportunity(g, pid) {
            let action = Action::Buy {
                city: cid,
                unit: kind,
                formation: 0,
                currency: "faith".into(),
            };
            if g.apply(pid, &action).is_ok() {
                return true;
            }
        }
        // The gene owns this purchase pass even when banking for an unlock.
        true
    }

    fn plan_tourism_land(&mut self, g: &Game, pid: usize) {
        self.conversion.parks.clear();
        self.conversion.resorts.clear();
        self.conversion.woods.clear();
        if !self.tourism_land_reservation
            || !self.conversion_culture(g)
            || !g.players[pid].civics.contains(&crate::name!("humanism"))
        {
            return;
        }
        let own_cities = g.player_city_ids(pid);
        if own_cities.is_empty() {
            return;
        }
        let mut future = g.speculative_clone();
        future.players[pid]
            .civics
            .insert(crate::name!("conservation"));
        let plantable: BTreeSet<_> = own_cities
            .iter()
            .flat_map(|cid| g.cities[cid].owned_tiles.iter().copied())
            .filter(|pos| {
                let tile = &g.map.tiles[pos];
                tile.improvement.is_none()
                    && tile.feature.is_none()
                    && tile.resource.is_none()
                    && matches!(tile.terrain.as_str(), "grassland" | "plains" | "tundra")
                    && future
                        .builder_operations(pid, *pos)
                        .iter()
                        .any(|op| op == "plant_woods")
            })
            .collect();
        for pos in &plantable {
            future.map.tiles.get_mut(pos).unwrap().feature = Some(crate::name!("forest"));
        }
        let mut sites = future.national_park_sites(pid);
        sites.sort_by_key_shared(|site| {
            (
                std::cmp::Reverse(site.iter().map(|p| g.tile_appeal(*p)).sum::<i32>()),
                *site,
            )
        });
        let mut cities = BTreeSet::new();
        for site in sites {
            let cid = g.map.tiles[&site[0]].owner_city.unwrap();
            if cities.len() < 3 && cities.insert(cid) {
                for pos in site.iter().flat_map(|pos| g.nbrs(*pos)).chain(site) {
                    if plantable.contains(&pos) {
                        self.conversion.woods.insert(pos);
                    }
                }
                self.conversion.parks.extend(site);
            }
        }
        for cid in own_cities {
            let best = g.cities[&cid]
                .owned_tiles
                .iter()
                .copied()
                .filter(|pos| {
                    let tile = &g.map.tiles[pos];
                    tile.improvement.is_none()
                        && tile.district.is_none()
                        && tile.wonder.is_none()
                        && tile.resource.is_none()
                        && !tile.hills
                        && !tile.flooded
                        && !tile.submerged
                        && matches!(tile.terrain.as_str(), "grassland" | "plains" | "desert")
                        && g.tile_appeal(*pos) >= 4
                        && !self.conversion.parks.contains(pos)
                        && g.nbrs(*pos)
                            .iter()
                            .any(|p| g.map.get(*p).is_some_and(|t| g.rules.is_water(t)))
                })
                .max_by_key(|pos| (g.tile_appeal(*pos), std::cmp::Reverse(*pos)));
            if let Some(pos) = best {
                self.conversion.resorts.insert(pos);
            }
        }
    }

    pub(super) fn conversion_land_penalty(&self, g: &Game, pos: Pos, improvement: &str) -> f64 {
        if !self.tourism_land_reservation {
            return 0.0;
        }
        let tourism = g.rules.improvements[improvement]
            .effects
            .get("appeal_tourism")
            .copied()
            .unwrap_or(0.0)
            > 0.0;
        let damages_appeal = g.rules.improvements[improvement]
            .effects
            .get("adjacent_appeal")
            .copied()
            .unwrap_or(0.0)
            < 0.0
            && self.conversion_preserves_woods(g, pos);
        if damages_appeal
            || self.conversion.parks.contains(&pos)
            || (self.conversion.resorts.contains(&pos) && !tourism)
        {
            -10_000.0
        } else {
            0.0
        }
    }

    pub(super) fn conversion_land_builder(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.tourism_land_reservation || !self.conversion_culture(g) {
            return None;
        }
        let from = g.units.get(&uid)?.pos;
        let target = self
            .conversion
            .woods
            .iter()
            .copied()
            .filter(|pos| {
                g.builder_operations(pid, *pos)
                    .iter()
                    .any(|op| op == "plant_woods")
            })
            .filter(|pos| g.wdist(from, *pos) <= 8)
            .filter_map(|pos| g.route_distance(uid, pos, 0).map(|d| (d, pos)))
            .min()?
            .1;
        if target == from {
            let applied = g
                .apply(
                    pid,
                    &Action::Improve {
                        unit: uid,
                        improvement: crate::name!("plant_woods"),
                    },
                )
                .is_ok();
            if applied {
                self.builder_targets.remove(&uid);
            }
            return applied.then_some(true);
        }
        self.builder_step_toward_barbarian_safe(g, pid, uid, target)
            .then_some(true)
    }

    pub(super) fn conversion_plot_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        pos: Pos,
        cost: f64,
    ) -> f64 {
        if !self.tourism_land_reservation
            || !self.conversion_culture(g)
            || !g.players[pid].civics.contains(&crate::name!("humanism"))
        {
            return 0.0;
        }
        let tile = &g.map.tiles[&pos];
        if tile.flooded
            || tile.submerged
            || tile.improvement.is_some()
            || tile.district.is_some()
            || tile.district_foundation.is_some()
            || tile.wonder.is_some()
            || g.city_at(pos).is_some()
        {
            return 0.0;
        }
        let mut after = g.speculative_clone();
        after.players[pid]
            .civics
            .insert(crate::name!("conservation"));
        after.map.tiles.get_mut(&pos).unwrap().owner_city = Some(cid);
        after.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        let value = after
            .national_park_sites(pid)
            .iter()
            .filter(|site| site.contains(&pos))
            .map(|site| {
                site.iter()
                    .map(|p| after.tile_appeal(*p).max(0) as f64)
                    .sum::<f64>()
            })
            .max_by(f64::total_cmp)
            .unwrap_or(0.0);
        if value > 0.0 {
            (value * self.conversion_horizon(g) * 0.5 - cost).clamp(0.0, 600.0)
        } else {
            0.0
        }
    }

    pub(super) fn conversion_preserves_woods(&self, g: &Game, pos: Pos) -> bool {
        self.tourism_land_reservation
            && (self.conversion.parks.contains(&pos)
                || g.nbrs(pos).iter().any(|p| {
                    self.conversion.parks.contains(p) || self.conversion.resorts.contains(p)
                }))
    }

    /// A bounded campaign beam: the next capital plus one subsequent capital.
    /// Only seen cities and actual approach routes are considered. Existing
    /// war/forced-target selection still chooses the opponent.
    pub(super) fn conversion_campaign_cost(
        &self,
        g: &Game,
        pid: usize,
        city: &crate::game::City,
    ) -> Option<f64> {
        if !self.capital_campaign_router || !self.conversion_domination(g) || city.owner == pid {
            return None;
        }
        let visible = g.player_visibility(pid);
        if !visible.contains(&city.pos) && self.remembered_city(city.id).is_none() {
            return None;
        }
        let mut units: Vec<_> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|id| {
                let spec = &g.rules.units[g.units[id].kind];
                spec.class == "military" && spec.is_melee_capable()
            })
            .collect();
        units.sort_by_key_shared(|id| (g.wdist(g.units[id].pos, city.pos), *id));
        let march = units
            .into_iter()
            .take(4)
            .filter_map(|id| {
                let distance = if g.is_at_war(pid, city.owner) {
                    g.route_distance(id, city.pos, 1)
                } else {
                    let mut posts: Vec<_> = g
                        .wdisk(city.pos, 5)
                        .into_iter()
                        .filter(|pos| {
                            self.campaign_staging_position(g, pid, city.owner, id, city.pos, *pos)
                        })
                        .collect();
                    posts.sort_by_key_shared(|pos| (g.wdist(g.units[&id].pos, *pos), *pos));
                    posts
                        .into_iter()
                        .take(4)
                        .filter_map(|pos| g.route_distance(id, pos, 0))
                        .min()
                }?;
                Some(distance as f64 / g.rules.units[g.units[&id].kind].moves.max(1.0))
            })
            .min_by(f64::total_cmp)?;
        let onward = g
            .cities
            .values()
            .filter(|c| {
                c.id != city.id
                    && c.is_capital
                    && c.owner != pid
                    && !g.players[c.original_owner].is_minor
                    && !g.players[c.original_owner].is_barbarian
                    && !g.same_team(pid, c.owner)
                    && (visible.contains(&c.pos) || self.remembered_city(c.id).is_some())
            })
            .map(|c| g.wdist(city.pos, c.pos))
            .min()
            .unwrap_or(0) as f64
            / 2.0;
        let (hp, walls) = self
            .remembered_city(city.id)
            .map(|c| (c.hp, c.wall_hp))
            .unwrap_or((city.hp, city.wall_hp));
        let reduction = hp.max(0) as f64 / 35.0 + walls.max(0) as f64 / 25.0;
        let hold = if Self::should_defer_city_capture(g, pid, city.id) {
            10_000.0
        } else {
            self.conversion_hold_cost(g, pid, city.id) / 15.0
        };
        Some(march + reduction + onward + hold + if city.is_capital { 0.0 } else { 8.0 })
    }

    pub(super) fn conversion_campaign_target(
        &self,
        g: &Game,
        pid: usize,
        target: Option<usize>,
    ) -> Option<u32> {
        if !self.capital_campaign_router || !self.conversion_domination(g) {
            return None;
        }
        let target = target?;
        g.cities
            .values()
            .filter(|city| city.owner == target)
            .filter_map(|city| {
                self.conversion_campaign_cost(g, pid, city)
                    .map(|cost| (cost, city.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, cid)| cid)
    }

    fn plan_upgrade_window(&mut self, g: &Game, pid: usize) {
        let old_goal = self.conversion.upgrade_goal;
        self.conversion.upgrade_goal = None;
        self.conversion.upgrade_units.clear();
        self.conversion.upgrade_reserve = 0.0;
        if !self.upgrade_window_campaign || !self.conversion_domination(g) {
            return;
        }
        let mut packages: BTreeMap<Name, Vec<(u32, f64)>> = BTreeMap::new();
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" || unit.hp < 60 {
                continue;
            }
            let Some(next) = spec.upgrade_to.map(|n| g.player_unit_replacement(pid, n)) else {
                continue;
            };
            let Some(tech) = g.rules.units[next].tech else {
                continue;
            };
            if Self::war_remaining_research_cost(g, pid, tech) / Self::war_science_per_turn(g, pid)
                > g.standard_duration(15).max(5) as f64
            {
                continue;
            }
            let Some((gold, _)) =
                g.unit_upgrade_price_in_formation(pid, unit.kind, next, unit.formation)
            else {
                continue;
            };
            packages.entry(tech).or_default().push((uid, gold));
        }
        let best = packages
            .into_iter()
            .filter(|(_, units)| units.len() >= 2)
            .min_by(|a, b| {
                let value = |(tech, units): &(Name, Vec<(u32, f64)>)| {
                    (Self::war_remaining_research_cost(g, pid, *tech)
                        / Self::war_science_per_turn(g, pid)
                        + units.iter().map(|(_, gold)| gold).sum::<f64>() / 100.0)
                        / units.len() as f64
                };
                value(a).total_cmp(&value(b)).then(a.0.cmp(&b.0))
            });
        if let Some((tech, units)) = best {
            if old_goal != Some(tech) {
                self.conversion.upgrade_started = Some(g.turn);
            }
            self.conversion.upgrade_goal = Some(tech);
            // An unaffordable or resource-starved upgrade cannot freeze war
            // forever. A timed-out package relinquishes its spending reserve.
            if self
                .conversion
                .upgrade_started
                .is_some_and(|turn| g.turn.saturating_sub(turn) > g.standard_duration(20).max(5))
            {
                return;
            }
            self.conversion.upgrade_goal = Some(tech);
            for (uid, gold) in units.into_iter().take(4) {
                self.conversion.upgrade_units.push(uid);
                self.conversion.upgrade_reserve += gold;
            }
        }
    }

    pub(super) fn conversion_upgrade_research(&self) -> Option<&str> {
        (self.upgrade_window_campaign && !self.conversion.upgrade_units.is_empty())
            .then_some(self.conversion.upgrade_goal)
            .flatten()
            .map(|n| n.as_str())
    }

    pub(super) fn conversion_upgrade_first(&self, g: &mut Game, pid: usize) {
        if !self.upgrade_window_campaign {
            return;
        }
        let Some(goal) = self.conversion.upgrade_goal else {
            return;
        };
        if !g.players[pid].techs.contains(&goal) {
            return;
        }
        for uid in &self.conversion.upgrade_units {
            let Some((target, _, resources)) = g.unit_gold_upgrade_offer(pid, *uid) else {
                continue;
            };
            if !self.air_resource_upgrade_preserves_wing(g, pid, *uid, target, resources) {
                continue;
            }
            let _ = g.apply(pid, &Action::UpgradeUnit { unit: *uid });
        }
    }

    pub(super) fn conversion_upgrade_launch_ready(&self, g: &Game, pid: usize) -> bool {
        if !self.upgrade_window_campaign || self.threatened_city(g, pid).is_some() {
            return true;
        }
        let Some(goal) = self.conversion.upgrade_goal else {
            return true;
        };
        if self.conversion.upgrade_units.is_empty() {
            return true;
        }
        if !g.players[pid].techs.contains(&goal) {
            return false;
        }
        let waiting = self
            .conversion
            .upgrade_units
            .iter()
            .filter(|id| {
                g.units.get(id).is_some_and(|u| {
                    g.rules.units[u.kind]
                        .upgrade_to
                        .map(|n| g.player_unit_replacement(pid, n))
                        .is_some_and(|n| g.rules.units[n].tech == Some(goal))
                })
            })
            .count();
        waiting <= self.conversion.upgrade_units.len() / 3
    }

    pub(super) fn conversion_hold_cost(&self, g: &Game, pid: usize, cid: u32) -> f64 {
        if !self.capture_hold_chain || !self.conversion_domination(g) {
            return 0.0;
        }
        let city = &g.cities[&cid];
        // Do not read the hidden live city, and never postpone the last capital.
        if city.owner == pid
            || !g.player_visibility(pid).contains(&city.pos)
            || (city.is_capital
                && g.cities
                    .values()
                    .filter(|c| {
                        c.is_capital
                            && c.owner != pid
                            && !g.same_team(pid, c.owner)
                            && !g.players[c.original_owner].is_minor
                    })
                    .count()
                    <= 1)
        {
            return 0.0;
        }
        let mut after = g.speculative_clone();
        let captured = after.cities.get_mut(&cid).unwrap();
        captured.owner = pid;
        captured.occupied_from = Some(city.owner);
        captured.loyalty = 50.0;
        Arc::make_mut(&mut after.observed_city_loyalty_per_turn).remove(&cid);
        let rate = after.city_loyalty_per_turn(&after.cities[&cid]);
        let relief = g
            .cities
            .values()
            .filter(|c| c.owner == pid)
            .map(|c| g.wdist(c.pos, city.pos))
            .min()
            .unwrap_or(30) as f64
            / 2.0
            + 3.0;
        if rate < 0.0 && 50.0 / -rate < relief {
            600.0
        } else {
            0.0
        }
    }

    pub(super) fn conversion_garrison_priority(&self, g: &Game, city: &crate::game::City) -> f64 {
        if !self.capture_hold_chain {
            return city.loyalty;
        }
        let rate = g.city_loyalty_per_turn(city);
        if rate < 0.0 {
            city.loyalty / -rate
        } else {
            1000.0 + city.loyalty
        }
    }

    /// Stage and production share the same health budget. Damage uses the
    /// engine's strength and mean-roll functions; the wall reduction factors
    /// are those documented at `Game::city_take_damage`.
    pub(super) fn conversion_siege_budget(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        force: &[u32],
    ) -> Option<(f64, f64)> {
        self.conversion_siege_budget_within(g, pid, cid, force, 5)
    }

    /// [`Self::conversion_siege_budget`] over the members within `radius` of
    /// the city. `stage-musters-out-of-reach` reads it at its muster radius:
    /// the train as it would stand on its staging ring.
    pub(super) fn conversion_siege_budget_within(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        force: &[u32],
        radius: i32,
    ) -> Option<(f64, f64)> {
        self.siege_budget_reading(g, pid, cid, force, radius, false)
    }

    /// The budget the siege's entry reads — Stage -> Invest
    /// (`conversion_siege_ready`) and the muster's close — over the members
    /// within `radius`. It is [`Self::conversion_siege_budget_within`] but
    /// for `unwalled-city-spares-the-train`; the production reads keep the
    /// shipped budget, so the guns bought for a target that walls up do not
    /// change.
    pub(super) fn conversion_siege_entry_budget(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        force: &[u32],
        radius: i32,
    ) -> Option<(f64, f64)> {
        self.siege_budget_reading(g, pid, cid, force, radius, true)
    }

    fn siege_budget_reading(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        force: &[u32],
        radius: i32,
        entry: bool,
    ) -> Option<(f64, f64)> {
        let city = g.cities.get(&cid)?;
        // A siege staged outside the city's strike radius can lose current
        // sight of a city it has already found. Requiring live visibility
        // here trapped the column in Stage and also disabled its siege-unit
        // production bonus. Use the last-seen health budget until a unit
        // closes to refresh it; unknown cities still have no estimate.
        let (wall_hp, city_hp) = if g.player_visibility(pid).contains(&city.pos) {
            (city.wall_hp, city.hp)
        } else {
            let memory = g.players[pid]
                .remembered_cities
                .get(&cid)
                .filter(|memory| memory.owner == city.owner && memory.pos == city.pos)?;
            (memory.wall_hp, memory.hp)
        };
        let mut wall_dps = 0.0;
        let mut city_dps = 0.0;
        let mut endurance = 0.0_f64;
        let mut taker = false;
        // `siege-budget-counts-what-fires`: the strongest melee blow, struck
        // once the city is low (see `finishing_blow` below).
        let mut finishing_blow = 0.0_f64;
        let counts_what_fires = self.siege_budget_counts_what_fires;
        // `unwalled-city-takes-the-swarm`: a city with no standing wall,
        // never built (`walls 0/0`) or breached to 0, has nothing to absorb a
        // melee blow and cannot strike (`Game::city_can_strike`), so every fit
        // melee member swings each turn (`siege_train::swarm_blow`) and its
        // blow is per-turn fire, not only the last one. A breached wall is
        // repaired only after three turns unattacked.
        let swarm = self.unwalled_city_takes_the_swarm && wall_hp <= 0;
        // `unwalled-city-spares-the-train`: the same city strikes nobody
        // (`Game::city_can_strike`, `BasicAi::city_centre_strikes`), so on
        // the entry reads its strike costs the train no endurance, unless a
        // walled Encampment shoots in its place. Charged a strike at the
        // owner's best ranged strength, a train read about three turns of
        // endurance a member: over the 10-13 Immortal control runs 21
        // objectives stood unwalled at full health, a shooter in range on 2,
        // and 30 of the 70 muster holds read a finite budget short of its
        // endurance — Jenne (civvis-20261013T184508Z) at turn 110 met its
        // bill, 166 against 115, and held at 6.2 turns against 3.5.
        let spared = entry
            && self.unwalled_city_spares_the_train
            && wall_hp <= 0
            && !(city.encampment_hp > 0
                && city.encampment_wall_hp > 0
                && !city.encampment_pillaged
                && g.city_district_family_position(city, crate::name!("encampment"))
                    .is_some());
        // `siege-counts-posted-shooters`: a shooter with no firing post fires
        // nothing, and one with a hostile unit in reach shoots that first
        // while the walls stand. See `siege_train::posted_shooters`.
        let posted = self
            .siege_counts_posted_shooters
            .then(|| super::siege_train::posted_shooters(g, pid, cid, force));
        // `siege-budget-counts-the-ram`: a Ram or Tower the train holds
        // within `radius` that works on these walls. The host resolves a
        // melee swing beside a Ram at whole wall damage and one beside a
        // Tower past the walls into the city (`Game::siege_support_effects`,
        // `Game::city_take_damage`); `melee_wall_attack_allowed` reads the
        // support only once it stands beside the city, so a train whose Ram
        // was still a tile or two out priced its melee at no wall damage and
        // never invested to bring it in.
        let (ram_at_hand, tower_at_hand) = if self.siege_budget_counts_the_ram && wall_hp > 0 {
            super::siege_train::breach_support_at_hand(g, pid, cid, radius)
        } else {
            (false, false)
        };
        let mut tower_city_dps = 0.0;
        let mut tower_swingers = false;
        // The fit melee that swarm the city once a Ram has opened its walls
        // (`unwalled-city-takes-the-swarm`, `siege_train::swarm_blow`).
        let mut ram_swarm_dps = 0.0;
        for uid in force {
            let Some(unit) = g
                .units
                .get(uid)
                .filter(|u| u.owner == pid && g.wdist(u.pos, city.pos) <= radius)
            else {
                continue;
            };
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" {
                continue;
            }
            let ranged = spec.ranged_strength > 0.0 || spec.bombard_strength > 0.0;
            // `siege-needs-a-breaker`: a gun or shooter the battle planner
            // holds out to heal fires nothing, however near it stands. Live
            // King civvis-20261003T135713Z read Kwadukuza "damage ready" for
            // ten turns off a Bombard healing from 29 to 89 five tiles out.
            if self.siege_needs_a_breaker && ranged && !self.siege_member_fit(g, *uid) {
                continue;
            }
            let mut attack = if ranged {
                g.unit_ranged_attack_strength(unit)
            } else {
                g.unit_strength(unit, true)
            };
            // `siege-budget-counts-what-fires`: a land ranged unit strikes a
            // city at 17 less, as `do_ranged` resolves it (Civilization VI's
            // ranged-against-districts penalty). Live King
            // civvis-20261003T110427Z-cont1 (game 33): Archers at 25 against
            // Tenochtitlan's 45 previewed 5 damage a shot, the budget read
            // the siege ready in 2.8 turns, and the city healed back to 200
            // every turn until it built Walls.
            if counts_what_fires
                && ranged
                && spec.ranged_strength > 0.0
                && spec.domain.as_deref() != Some("sea")
            {
                attack += g.promotion_effect(unit, "ranged_vs_district") - 17.0;
                if self.capital_breach_reads_wing_and_robot {
                    attack += Self::gdr_city_ranged_bonus(g, unit);
                }
            }
            let damage = expected_damage(attack, g.city_strength(cid));
            let shooter = posted.is_some() && super::siege_train::is_siege_shooter(g, *uid);
            if shooter
                && posted
                    .as_ref()
                    .is_some_and(|(posted, _)| !posted.contains(uid))
            {
                continue;
            }
            // `unwalled-city-takes-the-swarm`: the city's reply to this
            // member's blow, when the member swings every turn: it stands at
            // `ROTATE_HP` (`siege_member_fit`) and the reply leaves it at
            // `ASSAULT_SURVIVOR_HP`. A wounded member rotates out instead and
            // stays the shipped finishing blow.
            let melee_reply = (swarm && !ranged && spec.is_melee_capable())
                .then(|| expected_damage(g.city_strength(cid), attack));
            // `siege-budget-counts-the-ram`: a melee member able to swing
            // beside the train's Ram or Tower.
            let supported = (ram_at_hand || tower_at_hand)
                && !ranged
                && spec.is_melee_capable()
                && super::siege_train::breach_support_user(g, *uid);
            let swarm_reply = melee_reply.filter(|reply| {
                self.siege_member_fit(g, *uid)
                    && f64::from(unit.hp) - reply
                        >= f64::from(super::siege_train::ASSAULT_SURVIVOR_HP)
            });
            if swarm_reply.is_some() {
                city_dps += damage;
            } else if counts_what_fires && !ranged {
                // The train holds melee on the ring until a blow pays
                // (`siege_blow`): against a healthy city that is the last
                // one, not one every turn.
                finishing_blow = finishing_blow.max(damage);
            } else {
                city_dps += damage;
            }
            // A melee body the train holds at a strong wall cannot supply
            // the wall damage that would make the siege ready to invest.
            let wall_multiplier = if spec.siege
                || (self.capital_breach_reads_wing_and_robot && Self::is_particle_beam_gdr(g, unit))
            {
                1.0
            } else if shooter
                && posted
                    .as_ref()
                    .is_some_and(|(_, walls)| !walls.contains(uid))
            {
                0.0
            } else if ranged {
                0.5
            } else if supported && ram_at_hand {
                1.0
            } else if super::siege_train::melee_wall_attack_allowed(g, pid, *uid, cid) {
                0.15
            } else {
                0.0
            };
            wall_dps += damage * wall_multiplier;
            if supported && tower_at_hand && !ram_at_hand {
                tower_city_dps += damage;
                tower_swingers = true;
            }
            if ram_at_hand
                && self.unwalled_city_takes_the_swarm
                && !ranged
                && spec.is_melee_capable()
                && self.siege_member_fit(g, *uid)
            {
                ram_swarm_dps += damage;
            }
            let mut incoming = if spared {
                0.0
            } else {
                expected_damage(g.city_ranged_strength(cid), g.unit_strength(unit, false))
            };
            // `unwalled-city-takes-the-swarm`: a member that swings every turn
            // takes the city's reply on every swing.
            if let Some(reply) = if spared { melee_reply } else { swarm_reply } {
                incoming += reply;
            } else if supported {
                // `siege-budget-counts-the-ram`: a supported member swings
                // every turn and takes the city's reply on each swing.
                incoming += expected_damage(g.city_strength(cid), attack);
            }
            endurance += (unit.hp as f64 - 20.0).max(0.0) / incoming.max(1.0);
            taker |= (!ranged && spec.is_melee_capable())
                || (self.capital_breach_reads_wing_and_robot
                    && unit.kind == "giant_death_robot"
                    && spec.is_melee_capable());
        }
        // `breach-reads-the-air`: the air wing's sorties bring the walls down
        // too. See `siege_train::air_breach_walls`.
        let air = self.air_breach_walls(g, pid, cid);
        wall_dps += air;
        // `air-fire-counts-on-the-city`: once the walls are down the same
        // sorties strike the city's health, a bombard blow with no district
        // penalty. Counted only on the walls, a train of melee and bombers
        // read its fire short of the city's heal (the melee blow is the last
        // one, not one every turn) and the budget infinite: live King
        // civvis-20261006T015347Z (game 181) read Rome "inf turns" from t203
        // to t215 under 41-63 aircraft wall a turn, and 83% of the 10-05/06
        // Stage siege-turns with air support read infinite.
        if self.air_fire_counts_on_the_city {
            city_dps += air;
        }
        let (sealed, ring) = super::siege_train::ring_state(g, cid);
        // `siege-budget-projects-the-seal`: a city whose ring is sealed does
        // not heal (`Game::city_under_siege`), and a train that holds off the
        // ring until its entry reads ready never sealed it, so its entry
        // reads priced every turn at the open ring's heal of 20. On the entry
        // reads a train with the melee bodies to seal the ring
        // (`train_seals_the_ring`) prices the city at no heal; the walk to
        // the ring is not priced, as the shipped budget prices no march.
        // Live Immortal Jenne (civvis-20261013T184508Z) held turns 111-117
        // with seven to nine units at 23.7-65.0 turns and the ring 0/6.
        let projects_the_seal = entry
            && self.siege_budget_projects_the_seal
            && self.train_seals_the_ring(g, pid, cid, force, radius);
        let heal = if (ring > 0 && sealed == ring) || projects_the_seal {
            0.0
        } else {
            20.0
        };
        // `siege-budget-counts-what-fires`: the finishing blow takes the last
        // of the city's health in one stroke; the rest must come from fire.
        let city_left = (f64::from(city_hp.max(0)) - finishing_blow).max(0.0);
        let fire_short = if counts_what_fires {
            city_left > 0.0 && city_dps <= heal
        } else {
            city_dps <= heal
        };
        // `siege-budget-counts-the-ram`: Tower-supported swings reach the
        // city's health through standing walls every turn; Ram-supported
        // swings bring the walls down, after which the fit melee swarm the
        // open city every turn rather than wait to land one finishing blow.
        let towered = if tower_swingers && tower_city_dps > heal {
            f64::from(city_hp.max(0)) / (tower_city_dps - heal) + 1.0
        } else {
            f64::INFINITY
        };
        let rammed = if ram_at_hand && taker && wall_dps > 0.0 && city_dps + ram_swarm_dps > heal {
            f64::from(wall_hp.max(0)) / wall_dps.max(1.0)
                + f64::from(city_hp.max(0)) / (city_dps + ram_swarm_dps - heal)
                + 1.0
        } else {
            f64::INFINITY
        };
        let supported_turns = towered.min(rammed);
        if !taker || fire_short || (wall_hp > 0 && wall_dps <= 0.0) {
            return Some((supported_turns, endurance));
        }
        let city_turns = if counts_what_fires {
            if city_left > 0.0 {
                city_left / (city_dps - heal)
            } else {
                0.0
            }
        } else {
            city_hp.max(0) as f64 / (city_dps - heal)
        };
        let turns = wall_hp.max(0) as f64 / wall_dps.max(1.0) + city_turns;
        Some(((turns + 1.0).min(supported_turns), endurance))
    }

    pub(super) fn conversion_siege_ready(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        force: &[u32],
    ) -> bool {
        !self.siege_positive_damage_budget
            || self
                .conversion_siege_entry_budget(g, pid, cid, force, 5)
                .is_some_and(|(turns, endurance)| turns <= endurance * 0.8)
    }

    fn conversion_reinforcement_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        plan: &StrategicPlan,
        quote: ProductionQuote,
    ) -> f64 {
        let ProductionQuote { turns, raw } = quote;
        let (Item::Unit { unit } | Item::Formation { unit, .. }) = item else {
            return 0.0;
        };
        let spec = &g.rules.units[*unit];
        if spec.class != "military" {
            return 0.0;
        }
        let Some(target) = plan
            .target_city
            .filter(|id| g.cities.get(id).is_some_and(|c| g.is_at_war(pid, c.owner)))
        else {
            return 0.0;
        };
        let pos = g.cities[&target].pos;
        let force: Vec<_> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|id| g.wdist(g.units[id].pos, pos) <= 5)
            .collect();
        let Some((finish, endurance)) = self.conversion_siege_budget(g, pid, target, &force) else {
            return 0.0;
        };
        let march = g.wdist(g.cities[&cid].pos, pos) as f64 / spec.moves.max(1.0);
        let arrival = turns + march;
        if arrival >= self.conversion_horizon(g) {
            return 0.0;
        }
        let missing_siege = g.cities[&target].wall_hp > 0
            && !force.iter().any(|id| g.rules.units[g.units[id].kind].siege);
        let missing_taker = !force.iter().any(|id| {
            let s = &g.rules.units[g.units[id].kind];
            s.class == "military"
                && s.is_melee_capable()
                && s.ranged_strength == 0.0
                && s.bombard_strength == 0.0
        });
        let fills_role = (missing_siege && spec.siege)
            || (missing_taker
                && spec.is_melee_capable()
                && spec.ranged_strength == 0.0
                && spec.bombard_strength == 0.0);
        let queued = g.player_city_ids(pid).into_iter().filter(|id| *id != cid).filter(|id| g.cities[id].queue.first().is_some_and(|i| matches!(i, Item::Unit { unit: other } | Item::Formation { unit: other, .. } if g.rules.units[*other].siege == spec.siege && g.rules.units[*other].class == "military"))).count();
        if queued >= 2 {
            return 0.0;
        }
        // One wall-breaker is not enough when the measured breach time still
        // exceeds the train's remaining health. Keep buying a second gun
        // (subject to the queue cap above) instead of treating the first
        // gun's mere presence as a completed siege arm.
        let breach_shortfall =
            spec.siege && g.cities[&target].wall_hp > 0 && finish > endurance * 0.8;
        if self.siege_positive_damage_budget && (fills_role || breach_shortfall) {
            return raw * 1.25 / (1.0 + arrival / 10.0);
        }
        if self.reinforce_before_stall
            && (fills_role || finish >= endurance * 0.8 || arrival >= endurance * 0.5)
        {
            raw * 0.8 / (1.0 + arrival / 15.0)
        } else {
            0.0
        }
    }

    pub(super) fn conversion_hold_governor_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        governor: &str,
    ) -> f64 {
        if !self.capture_hold_chain || !self.conversion_domination(g) || governor != "victor" {
            return 0.0;
        }
        let city = &g.cities[&cid];
        if city.owner != pid || city.occupied_from.is_none() {
            return 0.0;
        }
        let delta = g.city_loyalty_per_turn(city);
        if delta < 0.0 {
            800.0 + 400.0 / (1.0 + city.loyalty / -delta)
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod ram_tests;
#[cfg(test)]
mod tests;
