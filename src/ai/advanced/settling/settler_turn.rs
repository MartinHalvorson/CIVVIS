//! One Settler's turn, stage by stage.
//!
//! [`AdvancedAi::advanced_settler_step_inner`] holds the order of the stages. A stage that
//! settles the turn returns `Some(acted)`, and `None` hands the Settler to the next.

use super::super::lens_reads_beside_the_site::LENS_REFUSES_THE_MARCH;
use super::*;

/// The objection to the target of a resource colony whose permission has lapsed.
const COLONY_LOST_ITS_PERMISSION: &str = "the resource colony lost its guarded supply permission";

impl AdvancedAi {
    pub(super) fn advanced_settler_step_inner(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> bool {
        let before = g.units[&uid].pos;
        let acted = self.advanced_settler_step_traced(g, pid, uid);
        if super::super::far_refuge::notes() && super::super::far_refuge::FAR_REFUGE.get().is_some() && g.is_handicap_exempt(pid) && g.turn >= 55 {
            let unit = g.units.get(&uid);
            eprintln!("REFUGE step {} turn {} unit {uid} from {before:?} at {:?} moves {:?} target {:?} linked {:?} acted {acted} water {} city {}", g.players[pid].civ, g.turn,
                unit.map(|u| u.pos), unit.map(|u| u.moves_left), self.settler_targets.get(&uid), unit.and_then(|u| u.linked_to).map(|o| g.units.get(&o).map(|u| u.kind)),
                g.map.get(before).is_some_and(|t| g.rules.is_water(t)), g.city_at(before).is_some());
        }
        acted
    }

    fn advanced_settler_step_traced(&mut self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let current = g.units[&uid].pos;
        self.refresh_settler_memory(g, pid, uid, current);
        if let Some(acted) = self.far_refuge_step(g, pid, uid) {
            return acted;
        }
        if let Some(acted) = self.settler_founds_close_to_home_step(g, pid, uid) {
            return acted;
        }
        if let Some(acted) = self.settler_seeks_safety(g, pid, uid, current) {
            return acted;
        }
        if !g.cities.values().any(|city| city.owner == pid) {
            return self.first_settler_step(g, pid, uid, current);
        }
        if let Some(acted) = self.late_settler_step(g, pid, uid) {
            return acted;
        }
        let visible = self.battlefront_visibility(g, pid);
        let Some(target) = self.choose_settler_target(g, pid, uid, current, &visible) else {
            return self.settler_without_a_site(g, pid, uid, current);
        };
        let detour = self.detour_settler_around_visible_threat(g, pid, uid, target);
        if super::super::far_refuge::notes() && detour.is_some() && self.is_far_refuge_settler(uid) {
            eprintln!("REFUGE detour {} turn {} unit {uid}", g.players[pid].civ, g.turn);
        }
        let target = detour.unwrap_or(target);
        if current == target && g.can_found_city(uid) {
            return self.settler_arrives(g, pid, uid, current, &visible);
        }
        if let Some(acted) = self.settler_minds_its_escort(g, pid, uid, current, target) {
            return acted;
        }
        self.settler_marches(g, pid, uid, current, target)
    }

    // ---- what the Settler remembers

    fn refresh_settler_memory(&mut self, g: &mut Game, pid: usize, uid: u32, current: Pos) {
        let expired = |until: &u32| *until <= g.turn;
        if self.live_settler_capture_lessons {
            self.settler_last_seen.insert(uid, current);
            self.remember_early_settler_home(g, pid, uid);
        }
        if self.settler_never_idles {
            self.note_settler_idle(g, uid);
        }
        if self.settle_sooner
            || self.fog_yields_to_a_stranded_settler
            || self.fog_yields_to_a_stranded_settler_2
        {
            // The walk's clock starts on the Settler's first turn, whatever it does then.
            self.settler_walk_started.entry(uid).or_insert(g.turn);
        }
        if let Some(sites) = self.settler_dead_sites.get_mut(&uid) {
            sites.retain(|_, until| !expired(until));
        }
        if self.settler_routing_recovery_on() {
            self.settler_threat_deferrals
                .retain(|_, until| !expired(until));
        }
        let avoided = self.settler_avoid.get(&uid);
        if avoided.is_some_and(|(_, until)| expired(until)) {
            self.settler_avoid.remove(&uid);
        }
        self.abandon_unfoundable_target(g, uid, current);
    }

    /// A Settler that stands on its target and cannot found there would wait for ever: the
    /// target passes every other check. The host refuses some plots, and the forecast of
    /// Loyalty judges only the plot under the Settler. One live Settler stood 25 turns on
    /// such a site and died there.
    fn abandon_unfoundable_target(&mut self, g: &Game, uid: u32, current: Pos) {
        let named = self.settler_targets.get(&uid).copied();
        let Some(target) = named.filter(|target| *target == current) else {
            return;
        };
        if !self.settler_commit || g.can_found_city(uid) {
            return;
        }
        think!(self.journal(), Expansion, Detail,
               "Settler abandons {target:?}";
               "it stands on the site and the city cannot be founded there \
                — the target is retired and a new one will be chosen";
               target);
        // The dead sites, and not the one short-lived slot of `settler_avoid`: the forecast
        // stops as soon as the Settler steps off the plot, and it would come straight back.
        self.retire_settler_site(g, uid, target);
        self.forget_settler_target(uid);
    }

    /// Keep `site` out of this Settler's choices for longer than the walk to the next one.
    pub(in crate::ai::advanced) fn retire_settler_site(&mut self, g: &Game, uid: u32, site: Pos) {
        let until = g.turn + g.standard_duration(SETTLER_DEAD_SITE_AVOID_TURNS);
        let retired = self.settler_dead_sites.entry(uid).or_default();
        retired.insert(site, until);
    }

    fn forget_settler_target(&mut self, uid: u32) {
        self.settler_targets.remove(&uid);
        self.settler_stalls.remove(&uid);
        self.settler_blocked_turns.remove(&uid);
    }

    fn avoided_settler_site(&self, uid: u32) -> Option<Pos> {
        self.settler_avoid.get(&uid).map(|(site, _)| *site)
    }

    /// Whether the site forecast is the one of a Science seat, which is the stricter.
    fn science_judges_loyalty(&self, g: &Game) -> bool {
        self.active_victory_target(g) == Some(VictoryTarget::Science)
    }

    // ---- safety first

    /// Found, flee or hide, before any thought of the target. A Settler that holds on a
    /// threatened tile is no safer than on the steps that its rules refuse.
    fn settler_seeks_safety(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        current: Pos,
    ) -> Option<bool> {
        if self.capital_founds_before_it_flees_step(g, pid, uid)
            || self.settler_founds_for_shelter(g, pid, uid)
            || self.settler_founds_past_a_person(g, pid, uid)
        {
            return Some(true);
        }
        let careful = self.formationless_settler_escort() && self.settlement_safety;
        // Inside a raider's reach the whole of the move is searched for a way out. This is
        // the floor of the live game, without the wider rules of `civilian_out_of_reach`.
        if careful {
            if let Some(acted) = self.civilian_flee_step(g, pid, uid) {
                return Some(acted);
            }
        }
        if let Some(acted) = self.settler_shelters_from_the_war_step(g, pid, uid) {
            return Some(acted);
        }
        if let Some(home) = self.early_settler_homeward_target(g, uid) {
            return Some(self.return_early_settler_home(g, pid, uid, home));
        }
        (careful && self.settler_retreats(g, pid, uid, current)).then_some(true)
    }

    /// Step to the least dangerous neighbour when the tile itself is threatened and nobody
    /// guards it.
    fn settler_retreats(&mut self, g: &mut Game, pid: usize, uid: u32, current: Pos) -> bool {
        if g.city_at(current).is_some() {
            return false;
        }
        let visible = self.battlefront_visibility(g, pid);
        if self.settler_is_guarded(g, pid, uid, current, &visible) {
            return false;
        }
        let here = self.settlement_retreat_risk(g, pid, uid, current, &visible);
        if here <= SETTLER_STEP_RISK_LIMIT {
            return false;
        }
        let mut retreat: Option<(f64, Pos)> = None;
        for step in g.nbrs(current) {
            if !g.can_move(uid, step) {
                continue;
            }
            let risk = self.settlement_tile_risk(g, pid, Some(uid), step, &visible);
            if risk < here && retreat.is_none_or(|(best, _)| risk < best) {
                retreat = Some((risk, step));
            }
        }
        let Some((risk, step)) = retreat else {
            return false;
        };
        think!(self.journal(), Expansion, Detail,
               "Settler retreats from {current:?}";
               "its tile is threatened (risk {here:.0}); stepping to {step:?} \
                (risk {risk:.0}) rather than waiting to be taken"; step);
        self.count_settler_retreat(g, uid);
        let retreat = Action::Move {
            unit: uid,
            to: step,
        };
        g.apply(pid, &retreat).is_ok()
    }

    /// Whether one of our soldiers shares the tile. Under `settler-guard-holds` only the
    /// Settler's own guard counts, and only while it could hold: anyone else walks off, and
    /// an outmatched guard falls and the Settler with it.
    fn settler_is_guarded(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        current: Pos,
        visible: &TileBits,
    ) -> bool {
        let any_soldier = !self.settler_guard_holds_on();
        let could_hold = |guard: &crate::game::Unit| {
            let fights_here = match g.rules.units[guard.kind].domain.as_deref() {
                Some("air") => false,
                Some("sea") => g.map.get(current).is_some_and(|t| g.rules.is_water(t)),
                _ => true,
            };
            self.guard_is_bound_to_settler(uid, guard.id)
                && fights_here
                && guard.hp >= STACKED_GUARD_MIN_HP
                && !self.guard_outmatched_at(g, pid, guard, current, visible)
        };
        let others = g.unit_ids_at(current).iter().filter(|other| **other != uid);
        others.filter_map(|other| g.units.get(other)).any(|unit| {
            unit.owner == pid
                && g.rules.units[unit.kind].class == "military"
                && (any_soldier || could_hold(unit))
        })
    }

    /// A target that the Settler keeps retreating from is one that it will not reach. Two
    /// live Settlers walked back and forth for fifty turns before one barbarian Galley.
    fn count_settler_retreat(&mut self, g: &Game, uid: u32) {
        let Some(target) = self.settler_targets.get(&uid).copied() else {
            return;
        };
        let count = match self.settler_retreats.get(&uid) {
            Some((committed, count)) if *committed == target => count + 1,
            _ => 1,
        };
        self.settler_retreats.insert(uid, (target, count));
        if count < SETTLER_RETREAT_LIMIT {
            return;
        }
        think!(self.journal(), Expansion, Detail,
               "Settler gives up on {target:?}";
               "retreated {count} times while walking there; the \
                approach is not clearing, so the site is retired for \
                {SETTLER_DEAD_SITE_AVOID_TURNS} standard turns"; target);
        self.retire_settler_site(g, uid, target);
        self.forget_settler_target(uid);
        self.settler_retreats.remove(&uid);
    }

    // ---- the first city

    /// The target is chosen once, near the start, and then kept. A better site seen at
    /// every step would lead the Settler across the map while the turns run out.
    fn first_settler_step(&mut self, g: &mut Game, pid: usize, uid: u32, current: Pos) -> bool {
        let visible = self.battlefront_visibility(g, pid);
        let planned = self.first_city_site(g, pid, uid, current, &visible);
        let target = planned.map(|site| {
            self.detour_settler_around_visible_threat(g, pid, uid, site)
                .unwrap_or(site)
        });
        if self.capital_founds_instead_of_walking(g, pid, uid, planned, target) {
            return true;
        }
        if target == Some(current) && g.can_found_city(uid) {
            if self.frost_capital_look(g, pid, uid, current) {
                return true;
            }
            if self.settler_tile_is_too_risky(g, pid, uid, current, &visible) {
                self.settler_targets.remove(&uid);
                return false;
            }
            return self.settler_founds_here(g, pid, uid, current);
        }
        let Some(target) = target else {
            return false;
        };
        // The length in turns is what `opening_walk_pays` counted.
        let flood = Self::settle_sooner_walk_flood(g, uid, 3);
        let walk_turns = Self::opening_walk_turns(g, uid, current, target, &flood);
        think!(self.journal(), Expansion, Detail,
               "Walking the first settler toward {target:?}";
               "worth {:.1} against {:.1} where it stands, {} turn(s) away",
               self.settle_value(g, pid, target),
               self.settle_value(g, pid, current),
               walk_turns.map_or("?".to_string(), |turns| turns.to_string()); target);
        let moved = self.settler_step_toward_safe(g, pid, uid, target);
        if moved {
            self.settler_stalls.remove(&uid);
            self.note_settler_progress_turn(g, uid);
            self.settler_blocked_turns.remove(&uid);
        } else if !self.settler_commit {
            self.settler_targets.remove(&uid);
        } else if self.count_settler_stall(g, uid) >= SETTLER_STALL_LIMIT {
            if self.founds_where_it_stands(g, pid, uid, current) {
                return true;
            }
            self.avoid_stalled_settler_site(g, uid, target);
        }
        moved
    }

    fn avoid_stalled_settler_site(&mut self, g: &Game, uid: u32, target: Pos) {
        self.journal_settler_stall_drop(g, uid, target);
        let until = g.turn + g.standard_duration(8);
        self.settler_avoid.insert(uid, (target, until));
        self.settler_targets.remove(&uid);
        self.settler_stalls.remove(&uid);
    }

    fn settler_tile_is_too_risky(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        tile: Pos,
        visible: &TileBits,
    ) -> bool {
        self.settlement_safety
            && self.settlement_tile_risk(g, pid, Some(uid), tile, visible) > SETTLER_STEP_RISK_LIMIT
    }

    /// Whether nothing on the map keeps a first city of `pid` off `site`.
    fn takes_a_first_city(g: &Game, pid: usize, site: Pos) -> bool {
        g.map.get(site).is_some_and(|tile| {
            !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
                && !g.within_city_range(site)
                && tile
                    .owner_city
                    .is_none_or(|cid| g.cities[&cid].owner == pid)
        })
    }

    /// The site that the Settler already walks to, the forced one, or a new choice.
    fn first_city_site(
        &mut self,
        g: &Game,
        pid: usize,
        uid: u32,
        current: Pos,
        visible: &TileBits,
    ) -> Option<Pos> {
        let named = self.settler_targets.get(&uid).copied();
        let kept = named.filter(|site| {
            Self::takes_a_first_city(g, pid, *site)
                && self.settler_may_claim(g, pid, uid, *site)
                && (*site == current || g.route_step(uid, *site, 0).is_some())
                && !self.settler_tile_is_too_risky(g, pid, uid, *site, visible)
        });
        if kept.is_some() {
            return kept;
        }
        self.settler_targets.remove(&uid);
        let forced = self.forced_settler_target.filter(|(settler, site)| {
            *settler == uid
                && Self::takes_a_first_city(g, pid, *site)
                && !g.blocked_city_sites.contains(site)
        });
        let chosen = match forced {
            Some((_, site)) => Some(site),
            None => self.best_first_city_site(g, pid, uid, current),
        };
        if let Some(site) = chosen {
            self.settler_targets.insert(uid, site);
        }
        chosen
    }

    /// Whether this Settler has not given `site` up, and no other one is on its way there.
    fn settler_may_claim(&self, g: &Game, pid: usize, uid: u32, site: Pos) -> bool {
        let deferred =
            self.settler_routing_recovery_on() && self.settler_threat_deferrals.contains_key(&site);
        !self.settler_site_is_dead(uid, site)
            && !deferred
            && !self.settler_target_reserved_by_other(g, pid, uid, site)
    }

    fn best_first_city_site(&self, g: &Game, pid: usize, uid: u32, current: Pos) -> Option<Pos> {
        let avoid = self.avoided_settler_site(uid);
        let whole_map = g.map.width + g.map.height;
        let current_value = self.settle_value(g, pid, current);
        let overrides_before = self.city_site_ranker_stats.get().1;
        let local = self.best_reachable_settle_site_except(g, pid, uid, 2, avoid);
        let ranker_overrode = self.city_site_ranker_stats.get().1 > overrides_before;
        if g.can_found_city(uid) {
            // A turn of walking has to pay for itself, unless the ranker insists.
            let better = local.filter(|(_, value)| ranker_overrode || *value > current_value + 3.0);
            return Some(better.map_or(current, |(site, _)| site));
        }
        let farther = || {
            if self.settlement_safety {
                self.best_settler_target(g, pid, uid, 8, avoid)
            } else {
                self.best_reachable_settle_site_except(g, pid, uid, whole_map, avoid)
            }
        };
        let baseline = || {
            let site = self.base.best_reachable_settle_site(g, pid, uid, whole_map);
            site.filter(|(site, _)| self.settler_may_claim(g, pid, uid, *site))
        };
        let site = local.or_else(farther).or_else(baseline);
        site.map(|(site, _)| site)
    }

    // ---- the next target

    /// A Settler that has walked too long takes what it can reach.
    fn late_settler_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        if let Some(acted) = self.overdue_settler_step(g, pid, uid) {
            return Some(acted);
        }
        if self.settler_walk_deadline {
            if let Some(acted) = self.settler_walk_deadline_step(g, pid, uid) {
                return Some(acted);
            }
        }
        self.stalled_settler_step(g, pid, uid)
    }

    /// The target that the Settler has, if it still stands up, and otherwise a new one.
    fn choose_settler_target(
        &mut self,
        g: &Game,
        pid: usize,
        uid: u32,
        current: Pos,
        visible: &Arc<TileBits>,
    ) -> Option<Pos> {
        let mut avoid = self.avoided_settler_site(uid);
        let named = self.settler_targets.get(&uid).copied();
        let objection = named.and_then(|site| {
            self.settler_site_objection(g, pid, uid, current, site, avoid, visible)
        });
        if let Some((site, why)) = named.zip(objection) {
            if self.is_far_refuge_settler(uid) {
                eprintln!("REFUGE objection {} turn {} unit {uid} left {} :: {why}", g.players[pid].civ, g.turn, g.wdist(current, site));
            }
            if why == COLONY_LOST_ITS_PERMISSION || why == LENS_REFUSES_THE_MARCH {
                // Its worth alone must not bring the site back at once.
                self.retire_settler_site(g, uid, site);
            }
            if self.settler_target_hysteresis_on() && Some(site) != avoid {
                self.set_settler_site_aside(g, uid, site, why);
            }
        }
        if self.settler_target_hysteresis_on() {
            avoid = self.avoided_settler_site(uid);
        }
        // One flood for each radius and one cache for the whole step: every ranking below
        // reads the same board for the same Settler.
        let mut walk_costs = SettlerWalkCosts::new();
        let mut cache = SettlerDecisionCache::with_visible(Arc::clone(visible));
        if let Some(kept) = named.filter(|_| objection.is_none()) {
            let known = self.revealed_alternative_to_fog(g, pid, uid, kept, avoid, &mut cache);
            let Some(site) = known else {
                return Some(kept);
            };
            self.take_fallback_site(uid, site);
            think!(self.journal(), Expansion, Detail,
                   "Settler switches to confirmed ground at {site:?}";
                   "the fallback destination is still unseen and a nearby known site now passes the same checks"; site);
            return Some(site);
        }
        if let Some(site) = self.air_resource_colony_settler_target(g, pid, uid, avoid) {
            self.air_resource_colony_target = Some((uid, site));
            self.settler_targets.insert(uid, site);
            think!(self.journal(), Expansion, Detail,
                   "Settler chooses the Bomber supply colony";
                   "the known resource is needed by the committed airfield; its route, \
                    nearby defender and Loyalty checks pass"; site);
            return Some(site);
        }
        let site =
            self.site_that_keeps_its_loyalty(g, pid, uid, avoid, &mut walk_costs, &mut cache);
        if site.is_some() {
            return site;
        }
        // `settler-never-idles` asks two wider questions before the Settler holds.
        if !self.settler_never_idles || self.settler_stranded_recently(g, uid) {
            return None;
        }
        let site =
            self.settler_exhaustion_target_sharing(g, pid, uid, &mut walk_costs, &mut cache)?;
        self.take_fallback_site(uid, site);
        Some(site)
    }

    /// Why `target` is no target any more: the first of the checks that fails, by name.
    #[allow(clippy::too_many_arguments)]
    fn settler_site_objection(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        current: Pos,
        target: Pos,
        avoid: Option<Pos>,
        visible: &TileBits,
    ) -> Option<&'static str> {
        let Some(tile) = g.map.get(target) else {
            return Some("the tile left the map");
        };
        if g.rules.is_water(tile) {
            return Some("water");
        }
        if !g.rules.is_passable(tile) {
            return Some("impassable");
        }
        if self.exhaustion_prefers_seen_ground(g, pid) && Self::fog_is_sea(g, target) {
            return Some("fog with nothing but sea seen around it");
        }
        if g.within_city_range(target) {
            return Some("a city within three tiles");
        }
        let owner = tile.owner_city.map(|cid| g.cities[&cid].owner);
        if owner.is_some_and(|owner| owner != pid) {
            return Some("another empire's ground");
        }
        if Some(target) == avoid {
            return Some("the site it is avoiding");
        }
        if !self.early_settler_site_allowed(g, pid, uid, target) {
            return Some("outside the early Settler's home corridor");
        }
        // `best_settler_target` refuses these when it picks, but a site can join them later.
        if g.blocked_city_sites.contains(&target) {
            return Some("the host blocked the plot");
        }
        if self.settler_capture_scars.contains_key(&target) {
            return Some("a settler was lost within three tiles");
        }
        if self.fresh_war_holds_the_ground(target) {
            return Some("fresh-war-holds-the-home: the declarer's soldiers were seen near it");
        }
        if self.settler_site_is_dead(uid, target) {
            return Some("marked dead for this settler");
        }
        if self.settler_target_reserved_by_other(g, pid, uid, target) {
            return Some("another settler already owns the site");
        }
        if self.air_resource_colony_target_refused(g, pid, uid, target) {
            return Some(COLONY_LOST_ITS_PERMISSION);
        }
        if self.lens_refuses_the_march(g, pid, uid, target) {
            return Some(LENS_REFUSES_THE_MARCH);
        }
        if self.settler_routing_recovery_on() && self.settler_threat_deferrals.contains_key(&target)
        {
            return Some("the approach is temporarily deferred for a visible threat");
        }
        // Without a commitment, a step that is shut now has to count as an objection, or the
        // live game drops the target and picks it again. With one, the count of stalls
        // decides. A step it has too little movement left for is taken tomorrow.
        let can_advance = target == current
            || g.route_step(uid, target, 0).is_some_and(|next| {
                !self.settler_target_hysteresis_on()
                    || g.can_move(uid, next)
                    || g.step_movement_shortfall(uid, next).is_some()
            })
            || self.settler_commit;
        if !can_advance {
            return Some("the route's next step is not legal this turn");
        }
        if self.settlement_safety
            && self.settler_destination_over_risk_limit(g, pid, uid, target, visible)
        {
            return Some("step risk above the limit");
        }
        None
    }

    /// Hold a dropped site back for a while, so that a threat at the edge of sight cannot
    /// turn the march around on every frame.
    fn set_settler_site_aside(&mut self, g: &Game, uid: u32, dropped: Pos, why: &str) {
        let until = g.turn + g.standard_duration(SETTLER_TARGET_HYSTERESIS_TURNS);
        self.settler_avoid.insert(uid, (dropped, until));
        think!(self.journal(), Expansion, Detail,
               "Settler sets {dropped:?} aside";
               "the cached site stopped passing its checks ({why}); it stays out of the \
                next picks for {SETTLER_TARGET_HYSTERESIS_TURNS} standard turns so a \
                threat flickering at the edge of sight cannot flip the march every frame";
               dropped);
    }

    /// Take a site that a wider search found. Its arrival is judged by the same wider rule.
    fn take_fallback_site(&mut self, uid: u32, site: Pos) {
        self.settler_targets.insert(uid, site);
        self.settler_relaxed_targets.insert(uid, site);
        self.settler_stalls.remove(&uid);
        self.settler_closest.remove(&uid);
    }

    /// The best site whose city would stay loyal. The forecast is asked before the walk: a
    /// long march to a city that revolts at once is lost.
    ///
    /// The ranking pays extra for a rich site far away, and several of those can fail one
    /// after another. After [`SETTLE_TARGET_FORECAST_RETRIES`] the local ranking is asked
    /// once, with the same checks and without the extra.
    fn site_that_keeps_its_loyalty(
        &mut self,
        g: &Game,
        pid: usize,
        uid: u32,
        avoid: Option<Pos>,
        walk_costs: &mut SettlerWalkCosts,
        cache: &mut SettlerDecisionCache,
    ) -> Option<Pos> {
        let science = self.science_judges_loyalty(g);
        for attempt in 0..=SETTLE_TARGET_FORECAST_RETRIES {
            let local = attempt == SETTLE_TARGET_FORECAST_RETRIES;
            let (site, _) = if local {
                let ground = SettlerSiteGround::Any;
                self.rank_reachable_settle_site_with_cache(
                    g, pid, uid, 8, avoid, ground, walk_costs, cache,
                )?
            } else {
                self.best_settler_target_with_cache(g, pid, uid, 8, avoid, walk_costs, cache)?
            };
            let verdict = if science {
                self.settle_site_loyalty_verdict_cached(g, pid, site, cache)
            } else {
                self.settle_site_frontier_loyalty_verdict_cached(g, pid, site, cache)
            };
            let Some(why) = verdict else {
                if local {
                    think!(self.journal(), Expansion, Detail,
                           "Settler falls back to a nearby safe site";
                           "{SETTLE_TARGET_FORECAST_RETRIES} higher-priority sites failed the \
                            live Loyalty forecast; this ranked local site still passes it";
                           site);
                }
                self.settler_targets.insert(uid, site);
                return Some(site);
            };
            think!(self.journal(), Expansion, Detail,
                   "Settler refuses {site:?} before walking there";
                   "{why}; the site is retired and the next best is asked"; site);
            self.retire_settler_site(g, uid, site);
        }
        None
    }

    /// No site is left. `BasicAi` founds on arrival, without a look at the raiders, at the
    /// retired sites or at Loyalty, so it takes over only where none of those has spoken.
    fn settler_without_a_site(&mut self, g: &mut Game, pid: usize, uid: u32, current: Pos) -> bool {
        if self.settler_never_idles {
            return self.settler_stranded(g, pid, uid);
        }
        let guards_loyalty = self.frontier_loyalty || self.science_judges_loyalty(g);
        if guards_loyalty
            || self.early_settler_home(uid).is_some()
            || self.raiders_refuse_the_fallback_founding(g, pid, uid, current)
        {
            return false;
        }
        self.base.settler_step(g, pid, uid)
    }

    // ---- founding

    /// The Settler stands on its target. A rival can have grown or come into sight during
    /// the walk, so Loyalty is asked once more, as founding cannot be undone.
    fn settler_arrives(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        current: Pos,
        visible: &TileBits,
    ) -> bool {
        if let Some(why) = self.settler_arrival_verdict(g, pid, uid, current) {
            think!(self.journal(), Expansion, Detail,
                   "Settler abandons loyalty-doomed arrival at {current:?}";
                   "{why}, so the cached site is retired before founding and the next \
                    target will be distinct"; current);
            self.retire_settler_site(g, uid, current);
            self.forget_settler_target(uid);
            self.settler_closest.remove(&uid);
            return false;
        }
        if self.settler_tile_is_too_risky(g, pid, uid, current, visible) {
            self.settler_targets.remove(&uid);
            return false;
        }
        if self.founding_waits_out_the_raiders_holds(g, pid, uid, current) {
            return false;
        }
        self.settler_founds_here(g, pid, uid, current)
    }

    /// Why a city here would be lost to its neighbours. A site is judged by the rule that
    /// chose it: see `relaxed_arrival_verdict`.
    fn settler_arrival_verdict(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        current: Pos,
    ) -> Option<String> {
        if self.far_refuge_target == Some((uid, current)) {
            return None;
        }
        if self.air_resource_colony_refused(g, pid, current) {
            return Some("the resource colony no longer has its required supply need, friendly city-states, defense and Loyalty".to_string());
        }
        if self.science_judges_loyalty(g) {
            return self.settle_site_loyalty_verdict(g, pid, current);
        }
        let relaxed =
            self.settler_never_idles && self.settler_relaxed_targets.get(&uid) == Some(&current);
        if relaxed {
            self.relaxed_arrival_verdict(g, pid, current)
        } else {
            self.settle_site_frontier_loyalty_verdict(g, pid, current)
        }
    }

    /// Found a city on the spot.
    ///
    /// The worth of the site is read first, because the city changes the land that it is
    /// read from. The journal claims a city only after the game has founded it.
    pub(in crate::ai::advanced) fn settler_founds_here(&mut self, g: &mut Game, pid: usize, uid: u32, current: Pos) -> bool {
        let capital = !g.cities.values().any(|city| city.owner == pid);
        self.settler_targets.remove(&uid);
        let worth = self.settle_value(g, pid, current);
        let yielded = self.hidden_border_yield_before_founding(g, pid, current);
        let fogged = self.fog_yield_before_founding(g, pid, current);
        let founded = g.apply(pid, &Action::FoundCity { unit: uid }).is_ok();
        if founded && self.far_refuge_target == Some((uid, current)) {
            let rival = Self::far_refuge_rival_distance(g, pid, current);
            let home = g.player_city_ids(pid).iter().map(|city| g.wdist(g.cities[city].pos, current)).filter(|far| *far > 0).min().unwrap_or(0);
            for (key, value) in [("refuge:turn", g.turn as i32), ("refuge:home", home), ("refuge:rival", rival)] {
                *g.players[pid].counters.entry(key.into()).or_insert(0) = i64::from(value);
            }
            eprintln!("REFUGE founded {} turn {} home {home} rival {rival}", g.players[pid].civ, g.turn);
        }
        if founded {
            self.note_hidden_border_founding(current, yielded);
            self.note_fog_founding(current, fogged);
        }
        match (founded, capital) {
            (true, true) => {
                think!(self.journal(), Expansion, Decision, "Founding the capital at {current:?}";
                       "the site is worth {:.1}", worth; current);
            }
            (true, false) => {
                think!(self.journal(), Expansion, Decision, "Founding a city at {current:?}";
                       "the site is worth {:.1}; the empire holds {} cities and wants {}",
                       worth,
                       g.player_city_ids(pid).len(),
                       self.plan.as_ref().map_or(0, |plan| plan.desired_cities); current);
            }
            (false, true) => {
                think!(self.journal(), Expansion, Detail, "Founding refused at {current:?}";
                       "the engine would not take the capital here"; current);
            }
            (false, false) => {
                think!(self.journal(), Expansion, Detail, "Founding refused at {current:?}";
                       "the engine would not take the city; the settler will re-plan"; current);
            }
        }
        founded
    }

    // ---- the walk

    fn settler_minds_its_escort(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        current: Pos,
        target: Pos,
    ) -> Option<bool> {
        // The host can land the Settler and its guard on different tiles. In remembered
        // danger, one step and then a fresh board leaves the Settler time to react.
        if g.units[&uid].moved && self.settler_needs_its_recent_guard(g, pid, uid) {
            think!(self.journal(), Expansion, Detail, "Settler checks the escort after one step";
                   "a recent sighting still covers this tile, wait for the host to show where both units landed"; current);
            return Some(false);
        }
        if let Some(acted) = self.stacked_escort_pace(g, pid, uid) {
            return Some(acted);
        }
        let escort = g.units[&uid].linked_to?;
        let spec = &g.rules.units[g.units.get(&escort)?.kind];
        let (soldier, ship) = (
            spec.class == "military",
            spec.domain.as_deref() == Some("sea"),
        );
        let distance = g.wdist(current, target);
        let part = Action::UnlinkUnits { unit: escort };
        if ship {
            return Some(distance == 1 && g.apply(pid, &part).is_ok());
        }
        if !soldier {
            return None;
        }
        // The pair moves on the escort's turn. `escort-unstick` parts them when it does not.
        let (best, waited) = self.escort_march.entry(uid).or_insert((distance, 0));
        if distance < *best {
            (*best, *waited) = (distance, 0);
        } else {
            *waited = waited.saturating_add(1);
        }
        if !self.escort_unstick || *waited < 2 {
            think!(self.journal(), Expansion, Detail, "Settler advancing with its escort";
                   "{} tiles remain to {target:?}", distance; target);
            return Some(true);
        }
        self.escort_march.remove(&uid);
        if g.apply(pid, &part).is_err() {
            return Some(true);
        }
        think!(self.journal(), Expansion, Detail,
               "Escort released a stalled settler";
               "{distance} tiles to {target:?} unchanged for two turns \
                — the formation was not walking, so the settler will";
               target);
        None
    }

    fn settler_marches(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        current: Pos,
        target: Pos,
    ) -> bool {
        let sid = self.settler_stall_id_note(g, uid);
        think!(self.journal(), Expansion, Detail, "Settler marching to {target:?}";
               "{} tiles away, the site is worth {:.1}{sid}",
               g.wdist(current, target), self.settle_value(g, pid, target); target);
        let moved = if self.long_settler_escort_active(uid, target) {
            self.settler_step_out_of_reach(g, pid, uid, target)
        } else {
            self.settler_step_toward_safe(g, pid, uid, target)
        };
        if !moved && self.held_settler_founds(g, pid, uid, current, target, &sid) {
            return true;
        }
        self.count_settler_progress(g, pid, uid, target, moved)
    }

    /// The Settler did not move. Say why, and found among the raiders if that is all that is
    /// left: only a legal step that the safety rules declined allows it, and never a lack of
    /// movement or of a route.
    fn held_settler_founds(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        current: Pos,
        target: Pos,
        sid: &str,
    ) -> bool {
        let report = self.journal().wants(crate::reasoning::Level::Detail);
        let blocked = self.settler_blocked_turns.get(&uid).copied().unwrap_or(0);
        let may_found = self.settler_founds_under_raiders && blocked >= 1;
        // The route is the costly part, and neither may need it.
        let next_step = (current != target && (report || may_found))
            .then(|| g.route_step(uid, target, 0))
            .flatten();
        if report {
            self.note_held_settler(g, pid, uid, current, target, next_step, sid);
        }
        may_found
            && next_step.is_some_and(|step| g.can_move(uid, step))
            && self.settler_founds_among_raiders(g, pid, uid)
    }

    /// Name what holds the Settler, and tell a hold from the ordinary end of a move: a step
    /// that costs more than the movement left is taken on the next turn.
    ///
    /// "No route" can also be a zone of control, which `route_step` does not tell apart.
    #[allow(clippy::too_many_arguments)]
    fn note_held_settler(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        current: Pos,
        target: Pos,
        next_step: Option<Pos>,
        sid: &str,
    ) {
        let refused = next_step.filter(|step| !g.can_move(uid, *step));
        let occupant = refused.and_then(|step| {
            let others = g.unit_ids_at(step).iter().filter(|other| **other != uid);
            others.filter_map(|other| g.units.get(other)).next()
        });
        let empty = |step: &Pos| g.unit_ids_at(*step).iter().all(|other| *other == uid);
        let shortfall = refused
            .filter(empty)
            .and_then(|step| g.step_movement_shortfall(uid, step))
            .filter(|(left, _)| *left > 0.0);
        if let Some((left, cost)) = shortfall {
            think!(self.journal(), Expansion, Detail, "Settler ends its move short of {target:?}";
                   "{} tiles away with {left:.0} movement left; the next tile costs {cost:.0}, \
                    so it walks on next turn{sid}",
                   g.wdist(current, target); target);
            return;
        }
        let why = if current == target {
            "it is already standing on its target".to_string()
        } else if next_step.is_none() {
            "no route to it on our own board".to_string()
        } else if refused.is_none() {
            "the safe-step guard rejected every neighbour".to_string()
        } else {
            match occupant {
                Some(unit) if unit.owner == pid => {
                    format!("our own {} is standing on the next tile", unit.kind)
                }
                Some(unit) => format!("a foreign {} holds the next tile", unit.kind),
                None if g.units[&uid].moves_left <= 0.0 => "it had no movement left".to_string(),
                None => "the next tile refuses it and nothing is standing there".to_string(),
            }
        };
        think!(self.journal(), Expansion, Detail, "Settler HELD short of {target:?}";
               "{} tiles away and it did not move — {why}{sid}",
               g.wdist(current, target); target);
    }

    /// Count the turns without progress, and give the target up when there are too many.
    ///
    /// Progress is a new closest distance to this target and not a step: a Settler that
    /// dodges a raider steps every turn and gets nowhere.
    fn count_settler_progress(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
        moved: bool,
    ) -> bool {
        if !self.settler_commit {
            if moved {
                self.settler_stalls.remove(&uid);
            } else {
                self.settler_targets.remove(&uid);
            }
            return moved;
        }
        let here = g.units[&uid].pos;
        let distance = g.wdist(here, target);
        let (retargeted, closer) = match self.settler_closest.get(&uid) {
            Some((cached, closest)) => (*cached != target, distance < *closest),
            None => (false, true),
        };
        if retargeted || closer {
            self.settler_closest.insert(uid, (target, distance));
            self.settler_stalls.remove(&uid);
            self.note_settler_progress_turn(g, uid);
            // The stalls belong to one target. The blocked turns do not: a stranded Settler
            // gets a new target every turn, and has to stop holding up the next one.
            if Self::settler_delay_is_resolved(retargeted, closer) {
                self.settler_blocked_turns.remove(&uid);
            }
        } else if self.count_settler_stall(g, uid) >= SETTLER_STALL_LIMIT {
            if self.founds_where_it_stands(g, pid, uid, here) {
                return true;
            }
            self.avoid_stalled_settler_site(g, uid, target);
            self.settler_closest.remove(&uid);
        }
        moved
    }
}
