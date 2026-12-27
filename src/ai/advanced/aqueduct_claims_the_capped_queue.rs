//! `aqueduct-claims-the-capped-queue`: a city within one of its housing,
//! with its Granary built (or none to build) and no Aqueduct, whose legal
//! Aqueduct (Rome's Bath) it can finish within
//! [`CAPPED_AQUEDUCT_MAX_STANDARD`] standard turns, puts that Aqueduct at the
//! head of its queue ahead of the delegated governor's rescoring, over an idle
//! queue or a deferrable head. One claim a turn, for the most capped city. A
//! Settler, a Builder or Trader, Walls, a wonder, a project, the faith
//! defence's Holy Site, Shrine or Temple, the science and culture items
//! (Campus, Theater Square, Government Plaza, Industrial Zone, Monument,
//! Library, University, Amphitheater), a claimed Granary, deterrent, Trader or
//! backlog Builder, the early Settler floor's city, a threatened or freshly
//! attacked city, a wall breaker the siege reservation queued (any siege
//! unit; [`AdvancedAi::queued_wall_breaker`]), and anything finishing this
//! turn keep their queue; at war with a major a military unit keeps its
//! queue too. The displaced item keeps its progress.
//!
//! **Why (2026-10-11 census, 19 live Immortal and 45 Emperor GC runs).**
//! Food per citizen is at parity with the AI (gross food per population, ours
//! 2.67 vs the most populous rival's 2.63 at t100 at Immortal), yet our
//! population runs 0.57-0.67× theirs at equal city counts, and the housing
//! ceiling is the binder: at Immortal t100, 34% of our cities grow at the
//! host's ×0.25 (at or over housing) and 25% at ×0.5 (one under), and only
//! 8% hold an Aqueduct (18% at t125). Of the capped cities without one, 22 of
//! 67 at t100 (Emperor 39 of 139) had a LEGAL Aqueduct in the host's
//! buildable list, 20 of them with the Granary already built. They sat on a
//! Campus, Holy Site, Settler, Builder, Library or an idle frame instead.
//! `housing-cap-builds-the-aqueduct` already puts the Aqueduct first in
//! `BasicAi::pick_item`, but that step reads an idle queue the controller's
//! claims take first, so it journalled 37 Aqueducts across 19 Immortal games.
//!
//! The claim runs after the backlog Builder and before the Prophet race and
//! the routine claims, so a due Settler, the Granary, the deterrent, the
//! Trader and the backlog Builder keep their order; the deterrent and the
//! governor's rescoring then leave the claimed Aqueduct alone
//! ([`AdvancedAi::capped_aqueduct_holds`]). Off, nothing runs.
//!
//! A depleted treasury with negative income uses an available ordinary
//! recovery build at the already-selected city first. Without a recovery
//! option the housing reservation and its hold remain; funded and break-even
//! cities keep their existing order.

use super::*;

/// The longest the claimed Aqueduct may take, in standard turns (24 live
/// turns at the seat's speed): a city at its housing grows at a quarter to a
/// half of its rate, so the district pays for its own turns there; the cap
/// keeps a tiny city from spending half the game on it.
pub(crate) const CAPPED_AQUEDUCT_MAX_STANDARD: u32 = 36;

/// The smallest city the claim builds for: a newly founded one reaches its
/// housing on its first improvements.
pub(crate) const CAPPED_AQUEDUCT_MIN_POP: i32 = 3;

impl AdvancedAi {
    /// Housing-side admission without repeating district-site selection.
    /// A recovery district may consume the former Aqueduct site, so an
    /// accepted recovery reservation cannot reconstruct that site afterward.
    fn capped_aqueduct_city_need(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<f64> {
        if !self.aqueduct_claims_the_capped_queue {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || city.pop < CAPPED_AQUEDUCT_MIN_POP
        {
            return None;
        }
        let housing = g.city_housing(city);
        let over = city.pop as f64 + 1.0 - housing;
        if over < 0.0
            || BasicAi::civ_building(g, pid, cid, "granary").is_some()
            || g.city_has_district_family(city, crate::name!("aqueduct"))
        {
            return None;
        }
        Some(over)
    }

    /// `aqueduct-places-for-industry`: pick the legal Aqueduct (or Bath) tile
    /// for `cid`. With the gene off, preserves the historical coordinate
    /// `.min()`. With it on, ranks legal sites by adjacent standing/queued
    /// Industrial Zones (+2/+4/+8 Production), adjacent legal future IZ sites,
    /// Geothermal Fissures (+1 Amenity), neighboring specialty districts,
    /// saved progress, and preserved tile yields/improvements/non-lowlands.
    pub(super) fn best_aqueduct_site(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
    ) -> Option<Pos> {
        let sites: Vec<Pos> = g
            .district_sites(cid, district)
            .into_iter()
            .filter(|pos| {
                g.can_produce(
                    pid,
                    cid,
                    &Item::District {
                        district,
                        pos: *pos,
                    },
                )
            })
            .collect();
        if !self.aqueduct_places_for_industry {
            return sites.into_iter().min();
        }
        let city = g.cities.get(&cid)?;
        let city_has_iz = g.city_has_district_family(city, crate::name!("industrial_zone"));
        let queued_iz_sites: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|other| {
                g.cities[&other].queue.iter().find_map(|item| match item {
                    Item::District { district: d, pos }
                        if g.district_family(*d) == "industrial_zone" =>
                    {
                        Some(*pos)
                    }
                    _ => None,
                })
            })
            .collect();
        let score_site = |pos: Pos| -> f64 {
            let mut score = 0.0;
            let item = Item::District { district, pos };
            if g.item_invested_production(cid, &item) > 0.0 {
                score += 8.0;
            }
            let mut adj_iz = 0usize;
            let mut has_future_iz = false;
            let mut has_geothermal = false;
            let mut adj_specialty = 0usize;
            for nb in g.nbrs(pos) {
                let Some(tile) = g.map.tiles.get(&nb) else {
                    continue;
                };
                if tile.feature.as_deref() == Some("geothermal_fissure") {
                    has_geothermal = true;
                }
                let friendly = tile
                    .owner_city
                    .and_then(|owner_cid| g.cities.get(&owner_cid))
                    .is_some_and(|owner_city| owner_city.owner == pid);
                let standing_or_founded = tile
                    .district
                    .or_else(|| tile.district_foundation.as_ref().map(|f| f.district));
                let is_iz = (friendly
                    && standing_or_founded
                        .is_some_and(|d| g.district_family(d) == "industrial_zone"))
                    || queued_iz_sites.contains(&nb);
                if is_iz {
                    adj_iz += 1;
                } else if friendly
                    && standing_or_founded
                        .and_then(|d| g.rules.districts.get(d))
                        .is_some_and(|spec| spec.specialty)
                {
                    adj_specialty += 1;
                } else if !city_has_iz
                    && tile.owner_city == Some(cid)
                    && nb != city.pos
                    && !g.rules.is_water(tile)
                    && tile.terrain != crate::name!("mountain")
                    && tile.district.is_none()
                    && tile.district_foundation.is_none()
                    && tile.wonder.is_none()
                    && tile.resource.as_ref().is_none_or(|res| {
                        matches!(g.rules.resources[res].class.as_str(), "bonus" | "artifact")
                    })
                {
                    has_future_iz = true;
                }
            }
            score += 12.0 * adj_iz as f64;
            if adj_iz == 0 && has_future_iz {
                score += 6.0;
            }
            if has_geothermal {
                score += 6.0;
            }
            score += 1.5 * adj_specialty as f64;
            if let Some(tile) = g.map.tiles.get(&pos) {
                let y = g.rules.tile_yields(tile);
                score -= 2.5 * y.production
                    + 1.2 * y.food
                    + 0.8 * (y.science + y.culture + y.faith)
                    + 0.4 * y.gold;
                if tile.improvement.is_some() {
                    score -= 6.0;
                }
                if tile.resource.is_some() {
                    score -= 3.0;
                }
                if tile.coastal_lowland > 0 {
                    score -= 3.0;
                }
            }
            score
        };
        let mut best: Option<(f64, Pos)> = None;
        for pos in sites {
            let s = score_site(pos);
            let better = best.as_ref().is_none_or(|(best_s, best_p)| {
                s.total_cmp(best_s).is_gt() || (s.total_cmp(best_s).is_eq() && pos < *best_p)
            });
            if better {
                best = Some((s, pos));
            }
        }
        best.map(|(_, pos)| pos)
    }

    /// The Aqueduct `cid` would claim, how long it takes, and how far over
    /// its housing the city stands: an unthreatened city within one of its
    /// housing, with its Granary built or unbuildable and no Aqueduct, whose
    /// legal Aqueduct finishes in time. `None` with the gene off.
    pub(super) fn capped_aqueduct_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<(Item, f64, f64)> {
        let over = self.capped_aqueduct_city_need(g, pid, cid, plan)?;
        let aqueduct = BasicAi::civ_district(g, pid, "aqueduct");
        let pos = self.best_aqueduct_site(g, pid, cid, aqueduct)?;
        let item = Item::District {
            district: aqueduct,
            pos,
        };
        let production = g.city_yields(cid).production;
        let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
            let remaining =
                g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
            remaining.max(0.0) / production.max(0.5)
        });
        (turns <= g.standard_duration(CAPPED_AQUEDUCT_MAX_STANDARD) as f64)
            .then_some((item, turns, over))
    }

    fn capped_aqueduct_recovery_due(g: &Game, pid: usize) -> bool {
        g.players[pid].gold_per_turn < -0.5
            && g.players[pid].gold < 100.0 + 25.0 * g.player_city_ids(pid).len() as f64
    }

    /// The ordinary recovery choice for an already-eligible capped city,
    /// only while the governor's depleted-deficit condition holds. No legal
    /// recovery choice leaves its housing investment available.
    fn capped_aqueduct_recovery_item(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        if Self::capped_aqueduct_recovery_due(g, pid) {
            self.base
                .economic_recovery_item(g, pid, cid, self.counts(g, pid).traders)
        } else {
            None
        }
    }

    /// Whether `item` is the Aqueduct this eligible city still wants, or a
    /// recovery replacement actually accepted by this reservation. The replacement keeps the
    /// same reservation against later routine claims and rescoring.
    /// Always false with the gene off.
    pub(super) fn capped_aqueduct_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.aqueduct_claims_the_capped_queue {
            return false;
        }
        let is_aqueduct = matches!(item, Item::District { district, .. }
            if g.district_family(*district) == crate::name!("aqueduct"));
        if !is_aqueduct {
            if !Self::capped_aqueduct_recovery_due(g, pid) {
                return false;
            }
            let Some(city) = g.cities.get(&cid) else {
                return false;
            };
            let recorded = self
                .aqueduct_recovery_reservations
                .borrow()
                .get(&city.pos)
                .is_some_and(|(owner, reserved)| *owner == pid && reserved == item);
            return recorded
                && city.queue.first() == Some(item)
                && self.capped_aqueduct_city_need(g, pid, cid, plan).is_some()
                && self.capped_aqueduct_recovery_item(g, pid, cid).as_ref() == Some(item)
                && g.can_produce(pid, cid, item);
        }
        self.capped_aqueduct_item(g, pid, cid, plan)
            .is_some_and(|(aqueduct, _, _)| aqueduct == *item)
            && self.capped_aqueduct_recovery_item(g, pid, cid).is_none()
    }

    /// Whether the queue head `item` may wait for the Aqueduct: a routine
    /// military unit at peace or a scout, a non-wonder building outside the
    /// defence, faith, housing, science and culture lists, or an uninvested
    /// district outside them; never anything finishing this turn.
    pub(super) fn capped_aqueduct_may_defer(
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        at_major_war: bool,
    ) -> bool {
        if Self::live_gp_cultural_building_commitment(g, pid, cid, item) {
            return false;
        }
        let remaining =
            g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item);
        if remaining <= g.city_yields(cid).production {
            return false;
        }
        match item {
            Item::Unit { unit } => match g.rules.units.get(unit) {
                Some(spec) if spec.class == "military" => !at_major_war,
                Some(_) => *unit == "scout",
                None => false,
            },
            Item::Building { building } => g.rules.buildings.get(building).is_some_and(|spec| {
                spec.district.as_deref() != Some("government_plaza")
                    && !spec.is_wall()
                    && ![
                        "shrine",
                        "temple",
                        "granary",
                        "water_mill",
                        "monument",
                        "library",
                        "university",
                        "research_lab",
                        "amphitheater",
                        "factory",
                        "coal_power_plant",
                        "oil_power_plant",
                        "nuclear_power_plant",
                        "arena",
                        "zoo",
                        "stadium",
                        "ferris_wheel",
                        "aquarium",
                        "aquatics_center",
                    ]
                    .iter()
                    .any(|family| g.building_is_family(*building, Name::new(family)))
            }),
            Item::District { district, .. } => {
                let family = g.district_family(*district);
                g.item_invested_production(cid, item) <= 0.0
                    && ![
                        crate::name!("aqueduct"),
                        crate::name!("holy_site"),
                        crate::name!("campus"),
                        crate::name!("theater_square"),
                        crate::name!("government_plaza"),
                        crate::name!("industrial_zone"),
                        crate::name!("spaceport"),
                        crate::name!("entertainment_complex"),
                        crate::name!("water_park"),
                    ]
                    .contains(&family)
            }
            _ => false,
        }
    }

    /// Higher-tier cultural buildings that Aqueduct and Neighborhood housing
    /// claims must not preempt, while still allowing producer-zone Workshop
    /// claims when no Great Person is waiting on that building.
    pub(super) fn housing_claim_protects(g: &Game, item: &Item) -> bool {
        let Item::Building { building } = item else {
            return false;
        };
        ["art_museum", "archaeological_museum", "broadcast_center"]
            .iter()
            .any(|family| g.building_is_family(*building, Name::new(family)))
    }

    fn prune_capped_aqueduct_recovery_reservations(&self, g: &Game, pid: usize) {
        let mut reservations = self.aqueduct_recovery_reservations.borrow_mut();
        if reservations.is_empty() {
            return;
        }
        if !Self::capped_aqueduct_recovery_due(g, pid) {
            reservations.clear();
            return;
        }
        let cities: BTreeMap<_, _> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| (g.cities[&cid].pos, cid))
            .collect();
        reservations.retain(|pos, (owner, item)| {
            *owner == pid
                && cities
                    .get(pos)
                    .is_some_and(|cid| g.cities[cid].queue.first() == Some(item))
        });
    }

    /// See the module: the most capped city with a legal, timely Aqueduct
    /// puts it at the head of its queue, idle or over a deferrable item. One
    /// claim a turn. Exact no-op with the gene off.
    pub(super) fn claim_capped_aqueduct(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.aqueduct_claims_the_capped_queue {
            self.aqueduct_recovery_reservations.borrow_mut().clear();
            return;
        }
        self.prune_capped_aqueduct_recovery_reservations(g, pid);
        let at_major_war = g.at_war_with_a_major(pid);
        let city_ids = g.player_city_ids(pid);
        let n_cities = city_ids.len();
        let settlers = self.counts(g, pid).settlers;
        let mut best: Option<(f64, f64, u32, Item)> = None;
        for cid in city_ids {
            let Some((aqueduct, turns, over)) = self.capped_aqueduct_item(g, pid, cid, plan) else {
                continue;
            };
            if self.early_settler_floor_holds(g, pid, cid, plan) {
                continue;
            }
            if self.plays_planning_rules()
                && (self.pillaged_repair_item(g, pid, cid).is_some()
                    || self.paused_district_finish_item(g, pid, cid).is_some())
            {
                continue;
            }
            match g.cities[&cid].queue.first() {
                Some(item) => {
                    if *item == aqueduct
                        || self.deterrence_unit_holds(g, pid, item)
                        || self.bound_granary_holds(g, pid, cid, plan, item)
                        || self.idle_route_trader_holds(g, pid, cid, plan, item)
                        || self.charting_hull_holds(g, pid, cid, plan, item)
                        || self.backlog_builder_holds(g, pid, cid, plan, item)
                        || (self.plays_planning_rules()
                            && (self.near_done_head_holds(g, pid, cid, plan, item)
                                || self.stuck_trade_slot_market_holds(g, pid, cid, plan, item)
                                || self.science_road_build_holds(g, pid, cid, plan, item)
                                || self.capital_door_defender_holds(g, pid, cid, item)
                                || self.post_peace_defender_holds(g, pid, item)))
                        || Self::queued_wall_breaker(g, item)
                        || Self::housing_claim_protects(g, item)
                        || !Self::capped_aqueduct_may_defer(g, pid, cid, item, at_major_war)
                    {
                        continue;
                    }
                }
                // An idle city with a Settler due leaves its queue to the
                // Settler step: the Settler relieves the housing too, and the
                // city count is what the gate reads.
                None => {
                    if self.base.settler_due(g, pid, cid, n_cities, settlers) {
                        continue;
                    }
                }
            }
            // The most capped city first; then the quickest; then the lowest
            // id, so the claim is deterministic.
            if best
                .as_ref()
                .is_none_or(|(old_over, old_turns, old_city, _)| {
                    (-over, turns, cid) < (-*old_over, *old_turns, *old_city)
                })
            {
                best = Some((over, turns, cid, aqueduct));
            }
        }
        let Some((_, turns, cid, aqueduct)) = best else {
            return;
        };
        let head = g.cities[&cid].queue.first().cloned();
        let (name, pop, housing) = {
            let city = &g.cities[&cid];
            (city.name.clone(), city.pop, g.city_housing(city))
        };
        let recovery = self.capped_aqueduct_recovery_item(g, pid, cid);
        let recovery_name = recovery.as_ref().map(Self::plain_item);
        let accepted_recovery = recovery.clone();
        let item = recovery.unwrap_or(aqueduct);
        if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
            let city_pos = g.cities[&cid].pos;
            if let Some(recovery) = accepted_recovery {
                self.aqueduct_recovery_reservations
                    .borrow_mut()
                    .insert(city_pos, (pid, recovery));
            } else {
                self.aqueduct_recovery_reservations
                    .borrow_mut()
                    .remove(&city_pos);
            }
            if let Some(recovery_name) = recovery_name {
                think!(self.journal(), Economy, Decision,
                       "{name} starts {recovery_name} for treasury recovery";
                       "{:.0} Gold at {:.1}/turn: its available recovery build precedes the Aqueduct",
                       g.players[pid].gold, g.players[pid].gold_per_turn);
            } else {
                think!(self.journal(), Cities, Decision,
                       "{name} claims its Aqueduct at its housing";
                       "aqueduct-claims-the-capped-queue: population {pop} against housing \
                        {housing:.0} with its Granary built, {turns:.1} turns, ahead of {}",
                       head.map_or_else(|| "an idle queue".to_string(), |item| format!(
                           "{} (it keeps its progress)", Self::plain_item(&item))));
            }
        }
    }
}

#[cfg(test)]
mod tests;
