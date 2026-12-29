//! `backlog-builder-takes-the-queue`: while the worked backlog runs ahead of
//! the Builder charges (`builders-cover-the-worked-backlog`'s own gate: four
//! or more worked tiles unimproved and the charges in hand and queued below
//! 60% of them, fewer Builders afield and in training than cities), the city
//! that trains the Builder soonest puts one at the head of its queue, over an
//! idle queue or a deferrable head, ahead of the delegated governor's
//! rescoring. One claim a turn. A Settler, a Builder, a Trader, Walls, a
//! wonder, a project, the faith defence's Holy Site, Shrine or Temple, a
//! Granary or Water Mill, an Aqueduct, a claimed Granary or deterrent, the
//! early Settler floor's city, a threatened or freshly attacked city, and
//! anything finishing this turn keep their queue; at war with a major a
//! military unit keeps its queue too (and the backlog gate itself stands
//! down while the army is short). The displaced item keeps its progress.
//! A Granary with nothing paid into it does give way while the charges cover a
//! third of the backlog or less (`BasicAi::granary_waits_for_the_builder`).
//!
//! **Why (2026-10-09 eco7 census, 103 live Emperor GC runs since 10-09).**
//! Per citizen our Production is 2.0 against the rivals' 2.7-2.9 at t50-t100,
//! which is the Emperor handicap's +40% to the AI and nothing more; the gap
//! we can close is the tiles. At t40 only a quarter of our worked non-centre
//! tiles are improved (a third at t60), the empire holds a median 1 Builder
//! (0.25-0.4 per city) and 1-3 charges, and the unimproved worked tiles run
//! 6 (t30) → 8 → 11 → 13 → 14 (t70) against 1 → 1 → 2 → 3 → 4 charges: the
//! backlog gate wants a Builder on 93% of turns t30-t90. Its existing claim
//! (`claim_idle_queue_for_worked_backlog`) fires a median 8 times a game, but
//! only on an idle queue, and the Settler floor, the Granary, the deterrent,
//! the Trader and the routine claims take the idle queues first; its Gold
//! purchase fired 0 times (the reserve holds). An improved tile is worth
//! about one Food (Farm) or one to two Production (Mine, Lumber Mill) a turn
//! for the rest of the game.
//!
//! The claim runs after the Trader claim and before the Prophet race and the
//! routine claims, so a due Settler, the Granary, the deterrent and the Trader
//! keep their order; the governor's rescoring then leaves the claimed Builder
//! alone ([`AdvancedAi::backlog_builder_holds`]). Off, nothing runs.

use super::*;

pub(super) struct BankedFirstBacklogBuilder {
    city: u32,
    paid: f64,
    free_overflow: f64,
}

impl AdvancedAi {
    /// Resume the first Builder on the next safe, uncommitted capital turn
    /// if it is already paid to a single turn. Native Istanbul (2026-12-03 t42)
    /// had an 18/25 Builder after an emergency Warrior, no Builders afield,
    /// and an empty queue. A Monument then a Granary took the opening; the
    /// capital did not verify another Builder order until t116.
    pub(super) fn banked_first_backlog_builder(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<BankedFirstBacklogBuilder> {
        if !self.backlog_builder_takes_the_queue
            || !self.conquest_or_score_seat(g)
            || plan.strategy == GrandStrategy::Recovery
            || g.max_turns.saturating_sub(g.turn) <= 12
            || g.at_war_with_a_major(pid)
        {
            return None;
        }
        let cities = g.player_city_ids(pid);
        if cities.len() < 2 || Self::backlog_builders_in_hand(g, pid, None) > 0 {
            return None;
        }
        let city = cities
            .iter()
            .map(|cid| &g.cities[cid])
            .find(|city| city.is_capital && city.original_owner == pid)?;
        if plan.threatened_city == Some(city.id)
            || city.hp < CITY_MAX_HP
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || city.queue.first().is_some_and(|item| {
                !Self::unpaid_foundation_yields_to_builder(g, city.id, item, 0.0)
            })
        {
            return None;
        }
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        let native = !g.host_observed.is_empty();
        let (paid, eta) = if native {
            (
                *g.host_saved_work
                    .get(&city.id)?
                    .get(&Game::item_progress_key(&builder))?,
                g.host_production_turns(city.id, &builder)?,
            )
        } else {
            (
                g.item_invested_production(city.id, &builder),
                self.production_build_turns(g, pid, city.id, &builder),
            )
        };
        if !(0.0 < paid
            && paid < g.item_cost_for_city(pid, city.id, &builder)
            && 0.0 < eta
            && eta <= 1.0)
            || !g.can_produce(pid, city.id, &builder)
            || BasicAi::unimproved_worked_tiles(g, pid) < 2
            // A seven-tile camp alarm can hold a fresh civilian build for
            // several turns. This build finishes in one. Keep the city's
            // actual attack-reach alarm and planned emergency above.
            || Self::imminent_city_attack(g, pid, city.id, &g.player_vision_frame(pid))
        {
            return None;
        }
        Some(BankedFirstBacklogBuilder {
            city: city.id,
            paid,
            free_overflow: city.production,
        })
    }

    fn unpaid_foundation_yields_to_builder(
        g: &Game,
        cid: u32,
        item: &Item,
        free_overflow: f64,
    ) -> bool {
        if !matches!(item, Item::Building { building } if matches!(building.as_str(), "monument" | "granary"))
        {
            return false;
        }
        if g.host_observed.is_empty() {
            g.item_invested_production(cid, item) <= free_overflow
        } else {
            g.host_saved_work
                .get(&cid)
                .and_then(|bank| bank.get(&Game::item_progress_key(item)))
                .is_none_or(|paid| *paid <= 0.0)
        }
    }

    /// A new Monument or Granary may wait one turn, but paid builds,
    /// Settlers and emergency claims still win. Retain unassigned production
    /// and use the host's saved-work amount once.
    pub(super) fn resume_banked_first_backlog_builder(
        &self,
        g: &mut Game,
        pid: usize,
        candidate: Option<BankedFirstBacklogBuilder>,
    ) {
        let Some(BankedFirstBacklogBuilder {
            city: cid,
            paid,
            free_overflow,
        }) = candidate
        else {
            return;
        };
        let Some(city) = g.cities.get(&cid) else {
            return;
        };
        let displaced = match city.queue.first() {
            None => None,
            Some(item)
                if Self::unpaid_foundation_yields_to_builder(g, cid, item, free_overflow) =>
            {
                Some((Game::item_progress_key(item), city.production))
            }
            _ => return,
        };
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        if city.owner != pid
            || Self::backlog_builders_in_hand(g, pid, None) > 0
            || !g.can_produce(pid, cid, &builder)
        {
            return;
        }
        let modeled_paid = g.item_invested_production(cid, &builder);
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: builder,
            },
        )
        .is_ok()
        {
            let city = g
                .cities
                .get_mut(&cid)
                .expect("produced in the owned capital");
            city.production += paid - modeled_paid;
            if let Some((key, overflow)) = displaced {
                city.production += overflow;
                city.production_progress.remove(&key);
            }
            think!(self.journal(), Economy, Decision, "{} resumes its paid first Builder", city.name;
                "a one-turn Builder with {paid:.0} production already banked; no other Builder is available for the worked backlog");
        }
    }

    /// Builders afield plus cities with a Builder at the head of the queue,
    /// `except` excluded.
    fn backlog_builders_in_hand(g: &Game, pid: usize, except: Option<u32>) -> usize {
        let builder = crate::name!("builder");
        let afield = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && unit.kind == builder)
            .count();
        let training = g
            .cities
            .values()
            .filter(|city| {
                city.owner == pid
                    && Some(city.id) != except
                    && matches!(
                        city.queue.first(),
                        Some(Item::Unit { unit }) if *unit == builder
                    )
            })
            .count();
        afield + training
    }

    /// The Builder `cid` would train for the backlog and how long it takes,
    /// under the backlog gate of `builders-cover-the-worked-backlog`.
    /// `None` with this gene off.
    #[cfg(test)]
    fn backlog_builder_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<(Item, f64)> {
        if !self.backlog_builder_takes_the_queue {
            return None;
        }
        let counts = self.counts(g, pid);
        let n_cities = g.cities.values().filter(|city| city.owner == pid).count();
        let builders = Self::backlog_builders_in_hand(g, pid, Some(cid));
        self.backlog_builder_item_with_counts(
            g,
            pid,
            cid,
            plan,
            n_cities,
            counts.settlers,
            builders,
            counts.military,
            crate::name!("builder"),
        )
    }

    /// Planning-mode cap on concurrent backlog Builders (afield + in training):
    /// keeps 2-4 active Builders cycling charges across 2-12+ cities without
    /// driving global Builder cost up or hijacking every core queue to hit
    /// `n_cities` simultaneous Builders. Preserves 2-city caps (`2`) verbatim.
    pub(super) fn planning_backlog_builder_cap(&self, n_cities: usize) -> usize {
        if self.plays_planning_rules() {
            n_cities.div_ceil(2).clamp(2, 4)
        } else {
            n_cities
        }
    }

    /// Under planning rules, whether the empire already has enough backlog
    /// Builders underway or is in a major war where core queues belong to
    /// defense and infrastructure rather than additional Builders.
    pub(super) fn planning_backlog_builder_saturated(
        &self,
        g: &Game,
        pid: usize,
        n_cities: usize,
        afield_builders: usize,
        training_builders: usize,
    ) -> bool {
        if !self.plays_planning_rules() {
            return false;
        }
        let total = afield_builders + training_builders;
        if total >= self.planning_backlog_builder_cap(n_cities) || training_builders >= 1 {
            return true;
        }
        if g.at_war_with_a_major(pid) {
            if total >= 2 {
                return true;
            }
            if total >= 1 {
                let own_power = g.military_power(pid);
                let strongest_enemy = g
                    .players
                    .iter()
                    .filter(|other| {
                        other.id != pid
                            && other.alive
                            && other.is_major()
                            && g.is_at_war(pid, other.id)
                    })
                    .map(|other| g.military_power(other.id))
                    .fold(0.0_f64, f64::max);
                if strongest_enemy > own_power {
                    return true;
                }
            }
        }
        false
    }

    /// Live count wrapper around [`Self::planning_backlog_builder_saturated`]
    /// for callers that do not already hold `afield_builders` and
    /// `training_builders` (such as `delegated_cities`).
    pub(super) fn planning_backlog_builders_saturated_now(&self, g: &Game, pid: usize) -> bool {
        if !self.plays_planning_rules() {
            return false;
        }
        let city_ids = g.player_city_ids(pid);
        let n_cities = city_ids.len();
        if n_cities < 2 {
            return false;
        }
        let builder_name = crate::name!("builder");
        let afield = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && unit.kind == builder_name)
            .count();
        let training = city_ids
            .iter()
            .filter(|cid| {
                matches!(
                    g.cities[cid].queue.first(),
                    Some(Item::Unit { unit }) if *unit == builder_name
                )
            })
            .count();
        self.planning_backlog_builder_saturated(g, pid, n_cities, afield, training)
    }

    #[allow(clippy::too_many_arguments)]
    fn backlog_builder_item_with_counts(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        n_cities: usize,
        settlers: usize,
        builders: usize,
        military: usize,
        builder: Name,
    ) -> Option<(Item, f64)> {
        if builders >= self.planning_backlog_builder_cap(n_cities) {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return None;
        }
        let turns = self
            .base
            .worked_backlog_claim_turns(g, pid, cid, n_cities, settlers, builders, military)?;
        Some((Item::Unit { unit: builder }, turns))
    }

    /// Whether `item` at the head of `cid` is the Builder this gene claims
    /// and the backlog still wants it: the governor's rescoring leaves it
    /// alone. Always false with the gene off.
    pub(super) fn backlog_builder_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.backlog_builder_takes_the_queue
            || !matches!(item, Item::Unit { unit } if *unit == "builder")
        {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return false;
        }
        // The gate as `worked_backlog_builder` reads it, with this city's own
        // queued Builder taken back out of the cover and the count.
        let n_cities = g.cities.values().filter(|city| city.owner == pid).count();
        if n_cities < 2
            || Self::backlog_builders_in_hand(g, pid, Some(cid))
                >= self.planning_backlog_builder_cap(n_cities)
        {
            return false;
        }
        let backlog = BasicAi::unimproved_worked_tiles(g, pid);
        let own = if city.queue.first() == Some(item) {
            g.builder_charges(pid).max(1)
        } else {
            0
        };
        let cover = BasicAi::builder_charge_cover(g, pid) - own;
        // `the-worked-backlog-gets-its-builder-first`: the gene's quota, so
        // the Builder it called is held too. Always false with the gene off.
        if self.base.worked_backlog_runs_ahead(backlog, cover) {
            return true;
        }
        // `prod-tiles-call-the-builders`: the quota the claim was made under,
        // so a Builder claimed for the production ground is held too. Off,
        // `wanted` is the stock `backlog x WORKED_BACKLOG_COVER`.
        let (wanted, production) = self.base.worked_backlog_charges_wanted(g, pid, backlog);
        let enough = match production {
            None => backlog >= BasicAi::WORKED_BACKLOG_MIN_TILES,
            Some(_) => {
                wanted >= BasicAi::WORKED_BACKLOG_MIN_TILES as f64 * BasicAi::WORKED_BACKLOG_COVER
            }
        };
        enough && f64::from(cover) < wanted
    }

    /// Changsha had paid into its first Amphitheater on native t81 and t87.
    /// The city had intact walls and cover, but both backlog passes can give
    /// its queue back to a Builder. Leave the claim open in other cities.
    /// This exception does not compete with a defender or interrupt a Builder
    /// that the host has already started.
    fn native_backlog_spares_first_amphitheater(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        let amphitheater = crate::name!("amphitheater");
        let general = self.plays_planning_rules();
        if !matches!(item, Item::Building { building } if g.building_is_family(*building, amphitheater))
            || !self.culture_theater_buildings_pass_the_claims
            || self.lane_lost
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.is_arena()
            || (!general
                && (g.difficulty != "deity"
                    || g.game_speed != crate::setup::GameSpeed::Online
                    || g.map_script != crate::setup::MapScript::Continents
                    || crate::mirror::modeled_major_player_count(g) != 6))
            || !g.victory_conditions.culture
        {
            return false;
        }
        let max_turns = if general {
            6.0_f64.max(g.game_speed.scale(6.0))
        } else {
            6.0
        };
        let city = &g.cities[&cid];
        if city.hp < CITY_MAX_HP
            || city.wall_hp < 100
            || city.wall_hp < g.city_max_wall_hp(city)
            || !g
                .host_saved_work
                .get(&cid)
                .and_then(|paid| paid.get(&Game::item_progress_key(item)))
                .is_some_and(|&paid| paid.is_finite() && paid > 0.0)
            || !g
                .host_production_turns(cid, item)
                .is_some_and(|turns| turns > 0.0 && turns <= max_turns)
            || BasicAi::builder_charge_cover(g, pid) < 5
            || g.player_city_ids(pid).into_iter().any(|home| {
                g.cities[&home]
                    .buildings
                    .iter()
                    .any(|built| g.building_is_family(*built, amphitheater))
            })
        {
            return false;
        }
        let mut screen = 0;
        for unit in g.units.values() {
            let distance = g.wdist_capped(unit.pos, city.pos, 4);
            if distance > 4 || unit.hp <= 0 || g.is_embarked(unit) {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" {
                continue;
            }
            if unit.owner == pid {
                if distance <= 2
                    && unit.hp >= 65
                    && spec.domain.as_deref().is_none_or(|d| d == "land")
                    && (spec.is_melee_capable() || spec.has_ranged_attack())
                    && !spec.siege
                    && spec.promotion_class != "recon"
                {
                    screen += 1;
                }
            } else if g.host_observed.contains(&unit.pos)
                && g.unit_visible_to(unit.id, pid)
                && g.is_at_war(pid, unit.owner)
                && (spec.siege
                    || (distance <= 2 && (spec.is_melee_capable() || spec.has_ranged_attack())))
            {
                return false;
            }
        }
        screen >= 2
    }

    /// Select the original claim without changing queues. `exclude` supports
    /// the parallel-job forecast; `None` preserves the original ranking.
    pub(super) fn backlog_builder_claim_candidate(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        exclude: Option<u32>,
    ) -> Option<(f64, u32, Item)> {
        if !self.backlog_builder_takes_the_queue
            || !self.base.builders_cover_the_worked_backlog
            || self.base.minor
            || self.base.barb
        {
            return None;
        }
        let city_ids = g.player_city_ids(pid);
        let n_cities = city_ids.len();
        if n_cities < 2 {
            return None;
        }
        let builder_name = crate::name!("builder");
        let afield_builders = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && unit.kind == builder_name)
            .count();
        let training_builders = city_ids
            .iter()
            .filter(|cid| {
                matches!(
                    g.cities[cid].queue.first(),
                    Some(Item::Unit { unit }) if *unit == builder_name
                )
            })
            .count();
        let total_builders = afield_builders + training_builders;
        if self.plays_planning_rules() {
            if self.planning_backlog_builder_saturated(
                g,
                pid,
                n_cities,
                afield_builders,
                training_builders,
            ) {
                return None;
            }
        } else if total_builders > n_cities {
            return None;
        }
        let counts = self.counts(g, pid);
        let at_major_war = g.at_war_with_a_major(pid);
        // ★★★ ONE SCOPE FOR THE WHOLE PASS, BECAUSE EVERY CITY ASKS THE SAME
        // EMPIRE-WIDE QUESTION. `backlog_builder_item` reaches
        // `worked_backlog_builder`, which counts the unimproved worked tiles
        // of the *empire* — a citizen assignment for every city — to decide
        // about *one* city, so a pass over C cities made C x C assignments.
        // `Game::unimproved_worked_tiles` keeps its count for as long as a
        // query scope is open; with no scope here each of those calls was the
        // outermost scope of its own and kept nothing. On a site game's
        // profile that was 5.5% of the stepping thread.
        //
        // Exact for the reason every memo scope is: it is opened over `&Game`
        // and nothing below can write to the board while it lives.
        let _memo = g.query_memo();
        let mut best: Option<(f64, u32, Item)> = None;
        for cid in city_ids {
            if exclude == Some(cid) {
                continue;
            }
            let own_queued = usize::from(matches!(
                g.cities[&cid].queue.first(),
                Some(Item::Unit { unit }) if *unit == builder_name
            ));
            let builders = total_builders - own_queued;
            let Some((builder, turns)) = self.backlog_builder_item_with_counts(
                g,
                pid,
                cid,
                plan,
                n_cities,
                counts.settlers,
                builders,
                counts.military,
                builder_name,
            ) else {
                continue;
            };
            if self.early_settler_floor_holds(g, pid, cid, plan) {
                continue;
            }
            // A city with a ready pillaged repair, a paused district finish, or
            // a bound Granary that will not wait for the Builder hands its
            // queue to later passes in the same frame, wasting the empire's
            // one-per-turn backlog Builder claim and ping-ponging across live
            // frames (Game 2 p0/p1/p2 22x, Game 3 Awdaghust/Guayaquil, Game 4
            // p2 Groningen t61-62). Route the Builder to the next-fastest clean
            // city instead.
            let own_charges = if own_queued > 0 {
                g.builder_charges(pid).max(1)
            } else {
                0
            };
            let bound_granary_will_reclaim = (self.granary_claims_the_bound_queue
                || self.large_no_barbarians_planning_game(g))
                && self
                    .bound_granary_item(g, pid, cid, plan)
                    .is_some_and(|(granary, _)| {
                        g.cities[&cid].queue.first() != Some(&granary)
                            && !BasicAi::granary_waits_for_the_builder(
                                g,
                                pid,
                                cid,
                                &granary,
                                own_charges,
                            )
                    });
            if self.plays_planning_rules()
                && (self.pillaged_repair_item(g, pid, cid).is_some()
                    || self.paused_district_finish_item(g, pid, cid).is_some()
                    || self.launch_pad_holds_city(g, pid, cid)
                    || bound_granary_will_reclaim
                    || self.campus_and_library_will_reclaim(g, pid, cid, plan, &builder))
            {
                continue;
            }
            // `science-heads-keep-their-queue`: science in progress keeps its
            // queue; the claim goes to the next-fastest city, or waits.
            if self.science_head_keeps_its_queue(g, cid) {
                think!(self.journal(), Economy, Detail,
                       "{} keeps its science ahead of the backlog Builder", g.cities[&cid].name;
                       "science-heads-keep-their-queue: {} stays at the head of the queue",
                       g.cities[&cid].queue.first().map_or_else(String::new, Self::plain_item));
                continue;
            }
            // An idle city passed the gate (which already keeps a due
            // Settler's queue); a busy one yields only a deferrable head.
            if let Some(item) = g.cities[&cid].queue.first() {
                if self.native_backlog_spares_first_amphitheater(g, pid, cid, item) {
                    think!(self.journal(), Economy, Detail,
                           "{} finishes its first Amphitheater", g.cities[&cid].name;
                           "the host reports paid work and six turns or fewer behind intact walls and a local screen; the backlog may use another city's queue");
                    continue;
                }
                if !BasicAi::granary_waits_for_the_builder(g, pid, cid, item, 0)
                    && (self.deterrence_unit_holds(g, pid, item)
                        || self.bound_granary_holds(g, pid, cid, plan, item)
                        || self.idle_route_trader_holds(g, pid, cid, plan, item)
                        || self.charting_hull_holds(g, pid, cid, plan, item)
                        // `monument-first`: the Monument the city opened on
                        // keeps its queue.
                        || self.opening_monument_holds(g, pid, cid, plan, item)
                        // `campus-and-library-before-the-claims`: its first
                        // Campus, Library or University goes first.
                        || self.campus_and_library_holds(g, pid, cid, plan, item)
                        || (self.plays_planning_rules()
                            && (self.stuck_trade_slot_market_holds(g, pid, cid, plan, item)
                                || self.near_done_head_holds(g, pid, cid, plan, item)
                                || self.science_road_build_holds(g, pid, cid, plan, item)
                                || self.keep_royal_society_launch_item(g, pid, cid, item)
                                || (!self.plaza_waits_for_the_backlog_builder
                                    && self.plaza_claim_holds(g, pid, cid, plan, item))
                                || self.producer_zone_claim_holds(g, pid, cid, plan, item)
                                || self.factory_claim_holds(g, pid, cid, plan, item)
                                || self.campus_building_claim_holds(g, pid, cid, plan, item)
                                || self.great_work_slot_building_holds(g, pid, cid, plan, item)
                                || self.chapel_claim_holds(g, pid, cid, plan, item)
                                || self.capital_door_defender_holds(g, pid, cid, item)
                                || self.post_peace_defender_holds(g, pid, item)))
                        || !Self::idle_route_trader_may_defer(g, pid, cid, item, at_major_war))
                {
                    continue;
                }
            }
            if best
                .as_ref()
                .is_none_or(|(old, old_city, _)| (turns, cid) < (*old, *old_city))
            {
                best = Some((turns, cid, builder));
            }
        }
        best
    }

    pub(super) fn claim_backlog_builder(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let wants_decision = self.journal().wants(crate::reasoning::Level::Decision);
        let wants_detail = self.journal().wants(crate::reasoning::Level::Detail);
        let (best, journal_counts) = {
            let _memo = g.query_memo();
            let best = self.backlog_builder_claim_candidate(g, pid, plan, None);
            let journal_counts = if best.is_some() && (wants_decision || wants_detail) {
                Some((
                    BasicAi::unimproved_worked_tiles(g, pid),
                    BasicAi::builder_charge_cover(g, pid),
                ))
            } else {
                None
            };
            (best, journal_counts)
        };
        let Some((turns, cid, builder)) = best else {
            return;
        };
        let head = if wants_decision {
            g.cities[&cid].queue.first().cloned()
        } else {
            None
        };
        let name = if wants_decision || wants_detail {
            g.cities[&cid].name.clone()
        } else {
            String::new()
        };
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: builder,
            },
        )
        .is_ok()
        {
            if let Some((backlog, cover)) = journal_counts {
                think!(self.journal(), Economy, Decision,
                       "{name} trains a Builder for the worked backlog";
                       "backlog-builder-takes-the-queue: {backlog} worked tiles unimproved against \
                        {cover} charges, {turns:.1} turns, ahead of {}",
                       head.map_or_else(|| "an idle queue".to_string(), |item| format!(
                           "{} (it keeps its progress)", Self::plain_item(&item))));
                if wants_detail {
                    if let Some(note) = self.base.production_tile_quota_note(g, pid) {
                        think!(self.journal(), Economy, Detail,
                               "{name}'s Builder answers the production ground"; "{note}");
                    }
                    if let Some(note) = self.worked_backlog_first_note(backlog, cover) {
                        think!(self.journal(), Economy, Detail,
                               "{name}'s Builder answers the whole worked backlog"; "{note}");
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
