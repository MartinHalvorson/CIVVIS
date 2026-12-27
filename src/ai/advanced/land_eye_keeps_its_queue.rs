//! `recon-replacement`'s reach on the governor: the land eye it rebuilds
//! keeps its queue, and an empire with no land eye takes one from a working
//! queue. No gene of its own. Both rules read `BasicAi::recon_replacement`,
//! so `--without recon-replacement` turns them off with the rest of the
//! repair.
//!
//! ## Why
//!
//! `reserve_idle_land_recon` is how the repair reaches the seat: while the
//! recon arm is short it gives the fastest recon unit to one idle, safe
//! queue. 20 live Deity and Immortal games of 12-11/12-12 (6 players,
//! Continents, Online speed):
//!
//! - **The order was thrown away.** 173 claims ("starts scout to reopen the
//!   land frontier"); 103 of them were replaced by the production governor
//!   within a turn ("switches to campus | worth 90, displacing scout at
//!   -2000"). The governor prices a recon unit at -2,000 once one stands, and
//!   the claim asks for the second eye, so the claimed unit is the worst item
//!   on the menu the moment it is queued. The displaced units were a median
//!   0.9 turns from done after turn 80 and 3.2 turns from done at turns
//!   41-80. civvis-t11-20261212T002226Z made 38 claims and kept one.
//!   `land-recon-before-the-first-capital` already holds the claim, but only
//!   for a Domination opening without a capital to march on.
//! - **No queue fell idle.** The reservation runs after some thirty other
//!   claims on an idle queue, and it asks for an idle one. In 8 of the 20
//!   games the empire stood with no land recon unit for twelve turns or more
//!   before turn 130: turns 32-100 (civvis-t11-20261211T184638Z, the first
//!   claim came at turn 100), 25-109 (civvis-t12-20261212T023847Z, first
//!   claim turn 103), 24-76 and 89-130 (civvis-t11-20261212T060100Z, first
//!   claim turn 49). No land eye stood on 132 of 880 game-turns from turn 17
//!   to 60, 221 of 800 from 61 to 100 and 99 of 600 from 101 to 130.
//!   `duel-scout-charts-the-rival` names the same hole and closes it for a
//!   two-civilization game only.
//!
//! ## What it does
//!
//! - **Hold** ([`AdvancedAi::missing_land_eye_holds`]): a land recon unit at
//!   the head of a safe city's queue is finished while the arm is still short
//!   without it (`BasicAi::recon_arm_is_short`) and it is at most
//!   [`LAND_EYE_MAX_STANDARD`] standard turns from done. A threatened or
//!   recently attacked city, economic recovery and a war economy that calls
//!   for Recovery keep their precedence, as they do over the sea eye. A unit
//!   further off than that is left to the governor, as before: Gelonus's
//!   37.5-turn Skirmisher (civvis-t11-20261212T055216Z, turn 72) is not an
//!   eye worth a city.
//! - **Claim** ([`AdvancedAi::claim_queue_for_the_missing_land_eye`]): from
//!   `OPENING_SCOUT_LOSS_TURNS` standard turns (turn 25 Online), with no
//!   land recon unit standing or
//!   queued and at least [`LAND_EYE_MIN_FOG`] unseen tiles beside ground a
//!   walk from our cities reaches, the safe city that finishes the best recon
//!   unit soonest puts it at the head of a queue a claim may displace (no
//!   soldier, Settler, walls, Wonder or Project, nor the Campus chain). At
//!   most one claim per [`LAND_EYE_CLAIM_GAP_STANDARD`] standard turns.
//!
//! Journal: "to give the empire a land eye". Counter: `land_eye_claims`.

use super::*;
use crate::fast_map::FastSet;
use std::collections::VecDeque;

/// The longest a replacement eye may take and still keep or take a queue, in
/// standard turns (10 Online): `DUEL_SCOUT_MAX_STANDARD`'s bound. The claims
/// the governor displaced were a median 3.2 turns from done or less.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn LAND_EYE_MAX_STANDARD() -> u32 { crate::ai::knobs::u(885, 15) }
/// Standard turns between two working-queue claims (10 Online): an eye lost
/// at once is replaced, not streamed.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn LAND_EYE_CLAIM_GAP_STANDARD() -> u32 { crate::ai::knobs::u(884, 15) }
/// The fewest unseen tiles beside walkable charted ground that are worth a
/// unit: one sight disk's rim. A single tile behind a mountain is not a
/// frontier, and it would ask for a new Scout every gap for the whole game.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn LAND_EYE_MIN_FOG() -> usize { crate::ai::knobs::z(886, 6) }
/// The per-city claim key (`queue_claim_open`).
const LAND_EYE_CLAIM: &str = "land-eye";

impl AdvancedAi {
    /// Whether `item` is a land recon unit.
    fn land_eye_item(g: &Game, item: &Item) -> bool {
        matches!(item, Item::Unit { unit } if g.rules.units.get(unit.as_str()).is_some_and(|spec| {
            spec.class == "military"
                && spec.promotion_class == "recon"
                && spec.domain.as_deref().unwrap_or("land") == "land"
        }))
    }

    /// The turns `cid` needs to finish `item`: the host's own figure where it
    /// reports one.
    fn land_eye_launch_turns(g: &Game, pid: usize, cid: u32, item: &Item) -> f64 {
        g.host_production_turns(cid, item).unwrap_or_else(|| {
            g.item_remaining_cost_for_city(pid, cid, item) / g.city_yields(cid).production.max(0.5)
        })
    }

    /// Whether `cid` is neither the plan's threatened city nor attacked in
    /// the last four turns: the idle reservation's own test.
    fn land_eye_city_is_safe(g: &Game, plan: &StrategicPlan, cid: u32) -> bool {
        let city = &g.cities[&cid];
        plan.threatened_city != Some(cid)
            && !(city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
    }

    /// The hold: the land recon unit at the head of `cid` finishes. See the
    /// module. False for anything else, with the repair off, or once the arm
    /// is whole without this queue.
    pub(super) fn missing_land_eye_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        Self::land_eye_item(g, item)
            && self.base.recon_arm_is_short(g, pid, Some(cid))
            && Self::land_eye_city_is_safe(g, plan, cid)
            && Self::production_commitment_is_legal(g, pid, cid, item)
            && Self::land_eye_launch_turns(g, pid, cid, item)
                <= f64::from(g.standard_duration(LAND_EYE_MAX_STANDARD()))
            && !(self.plays_planning_rules() && plan.strategy == GrandStrategy::Recovery)
            && !self.live_war_economy_requires_recovery(g, pid, &self.counts(g, pid))
    }

    /// How many unseen tiles border charted ground a walk from our cities
    /// reaches, counted up to `enough`. The walk stays on explored land and
    /// out of another seat's city and of borders shut to us, so fog across a
    /// strait or behind a neighbour's closed border is not a frontier a land
    /// unit would be built for.
    fn land_fog_within_a_walk(g: &Game, pid: usize, enough: usize) -> usize {
        let explored = &g.players[pid].explored;
        let owner = |cid: u32| g.cities.get(&cid).map(|city| city.owner);
        let walkable = |pos: Pos| {
            explored.contains(&pos)
                && g.map.get(pos).is_some_and(|tile| {
                    !g.rules.is_unknown(tile)
                        && g.rules.is_passable(tile)
                        && !g.rules.is_water(tile)
                        && tile.owner_city.and_then(owner).is_none_or(|held| {
                            held == pid || g.is_at_war(pid, held) || g.has_open_borders(pid, held)
                        })
                })
                && !g.closed_borders.contains(&pos)
                && g.city_at(pos)
                    .and_then(owner)
                    .is_none_or(|held| held == pid)
        };
        // Fog a land unit could stand on, as far as the seat can tell: the
        // live board reads unseen ground as unknown terrain.
        let fog = |pos: Pos| {
            !explored.contains(&pos)
                && g.map.get(pos).is_some_and(|tile| {
                    g.rules.is_unknown(tile)
                        || (g.rules.is_passable(tile) && !g.rules.is_water(tile))
                })
        };
        let mut seen = FastSet::<Pos>::default();
        let mut frontier = FastSet::<Pos>::default();
        let mut queue: VecDeque<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        seen.extend(queue.iter().copied());
        while let Some(at) = queue.pop_front() {
            for next in g.nbrs(at) {
                if fog(next) {
                    frontier.insert(next);
                    if frontier.len() >= enough {
                        return frontier.len();
                    }
                } else if walkable(next) && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        frontier.len()
    }

    /// Whether `head` is Holy Site work a faith claim keeps. For a Religion
    /// seat that is the Holy Site and every building in it, as the Campus
    /// chain is for every seat (`queue_claim_may_displace`): the founding's
    /// site, the founder's Shrine and Temple and a replacement site are all
    /// claimed earlier in the same turn. For any seat it is the Prophet
    /// race's Shrine and the Holy Site a Prophet waits on. The eye takes
    /// another queue or waits behind them
    /// (`faith_economy_survives_the_full_turn_and_production_hint`: a one-city
    /// founder lost its Shrine to the Scout).
    fn faith_claim_keeps(&self, g: &Game, pid: usize, cid: u32, head: &Item) -> bool {
        let holy = |district: Name| g.district_family(district) == crate::name!("holy_site");
        let chain = match head {
            Item::District { district, .. } => holy(*district),
            Item::Building { building } => g
                .rules
                .buildings
                .get(building)
                .and_then(|spec| spec.district)
                .is_some_and(holy),
            _ => false,
        };
        (chain && self.active_victory_target(g) == Some(VictoryTarget::Religion))
            || self.race_shrine_committed(g, pid, cid, head)
            || self.prophet_site_committed(g, pid, cid, head)
    }

    /// The claim: an empire with no land eye takes one from a working queue.
    /// See the module. Exact no-op with the repair off.
    pub(super) fn claim_queue_for_the_missing_land_eye(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        let gap = g.standard_duration(LAND_EYE_CLAIM_GAP_STANDARD());
        if g.turn < g.standard_duration(crate::ai::scout_first::OPENING_SCOUT_LOSS_TURNS)
            || !self.base.recon_is_the_missing_arm(g, pid)
            || Self::duel_land_recon_fielded(g, pid)
            || self
                .queue_claim_turns
                .iter()
                .any(|((_, claim), turn)| *claim == LAND_EYE_CLAIM && g.turn < turn + gap)
            || (self.plays_planning_rules() && plan.strategy == GrandStrategy::Recovery)
            || self.live_war_economy_requires_recovery(g, pid, &self.counts(g, pid))
        {
            return;
        }
        let fog = Self::land_fog_within_a_walk(g, pid, LAND_EYE_MIN_FOG());
        if fog < LAND_EYE_MIN_FOG() {
            return;
        }
        let claim = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                Self::land_eye_city_is_safe(g, plan, *cid)
                    && !(self.plays_planning_rules()
                        && (self.pillaged_repair_item(g, pid, *cid).is_some()
                            || self.paused_district_finish_item(g, pid, *cid).is_some()))
                    && g.cities[cid].queue.first().is_none_or(|head| {
                        Self::queue_claim_may_displace(g, head)
                            && !self.faith_claim_keeps(g, pid, *cid, head)
                            && !(self.plays_planning_rules()
                                && (self.near_done_head_holds(g, pid, *cid, plan, head)
                                    || self.capital_door_defender_holds(g, pid, *cid, head)
                                    || self
                                        .stuck_trade_slot_market_holds(g, pid, *cid, plan, head)
                                    || self.science_road_build_holds(g, pid, *cid, plan, head)))
                    })
                    && self.queue_claim_open(g, LAND_EYE_CLAIM, *cid)
            })
            .filter_map(|cid| {
                let item = Item::Unit {
                    unit: Name::new(&self.base.best_recon(g, pid, cid)?),
                };
                g.can_produce(pid, cid, &item)
                    .then(|| (Self::land_eye_launch_turns(g, pid, cid, &item), cid, item))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let Some((turns, city, item)) = claim else {
            return;
        };
        if turns > f64::from(g.standard_duration(LAND_EYE_MAX_STANDARD())) {
            return;
        }
        let displaced = g.cities[&city]
            .queue
            .first()
            .map(Self::plain_item)
            .unwrap_or_else(|| "nothing".to_string());
        if g.apply(
            pid,
            &Action::Produce {
                city,
                item: item.clone(),
            },
        )
        .is_err()
        {
            return;
        }
        self.note_queue_claim(g, LAND_EYE_CLAIM, city);
        *g.players[pid]
            .counters
            .entry("land_eye_claims".to_string())
            .or_insert(0) += 1;
        think!(self.journal(), Economy, Decision,
               "{} starts {} to give the empire a land eye", g.cities[&city].name,
               Self::plain_item(&item);
               "recon-replacement: no land scout of ours stands or is queued, no queue fell \
                idle for one, and {fog} or more unseen tiles border ground we can walk to; it \
                goes ahead of {displaced} ({turns:.1} turns)");
    }
}

#[cfg(test)]
mod tests;
