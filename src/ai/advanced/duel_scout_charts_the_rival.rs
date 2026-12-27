//! `duel-scout-charts-the-rival` (opt-in): a two-civilization seat that knows
//! fewer of the one rival's cities than the host's public count, and has no
//! land scout standing or queued, lays a Scout down in a working queue; the
//! `find-the-capital` hunt and its passage price then read that rival's
//! unseen cities as well as its capital.
//!
//! ## Why
//!
//! The bench reviewer named `duel-rival-expansion-left-unchecked` in 9 of 40
//! reviewed T11 games: the Deity rival settled and grew freely while we
//! expanded. Four of the nine were the 12-08 mis-dealt duel maps (Culture on,
//! lost by Culture); the real duels share one gap the earlier fix sessions
//! did not read: the seat cannot see the cities it would check.
//!
//! - civvis-t11-20261208T142109Z (Lv 6 Emperor duel, lost Score t250): the
//!   opening Scout died at t16 and the empire fielded no recon unit until
//!   about t75. `reserve_idle_land_recon` takes only an IDLE queue and none
//!   fell idle. At t80 and t100 our army stood at 235/132 and 474/223
//!   against Cree's, and we knew 1 of its 6 and 7 cities (`rivals[0].cities`
//!   against `public_stats.city_count`). `declaration-needs-a-capture` read
//!   only that one city, Wihkasko-Kiseyin (pop 14-18, walls 100 then 200 then
//!   400), at 0% for 65 turns ("Holding the war on Cree for a capture"); Cree
//!   went from 5 cities at t64 to 10 by t144.
//! - Over 33 duels on disk from 12-07/08, 253 of the 439 turns from t40 to
//!   t140 on which our army led the rival by a quarter knew two or more fewer
//!   rival cities than the public count. 20261208T063200Z led 414/240 and
//!   614/441 at t80/t100 knowing none of Ottoman's 5 cities; 055928Z led
//!   356/138 at t80 knowing 1 of 6.
//!
//! A fresh city founded toward us claims one ring of ground, so a Scout
//! walking the rival's border sees it from outside closed borders; the lead
//! scout already follows unattributed rival ground
//! (`scout_distance::rival_lead_goal`), and a scout at a sealed border is
//! what the live passage lane asks Open Borders for.
//!
//! ## What the gene does
//!
//! - **Rival** ([`AdvancedAi::duel_rival_to_chart`]): in a two-major world
//!   (`two_major_world`), the other major, alive and met, while we know
//!   fewer of its cities than the host's public count
//!   (`racer_under_seen`).
//! - **Scout** ([`AdvancedAi::claim_queue_for_the_duel_scout`]): from
//!   [`DUEL_SCOUT_FROM_STANDARD`] standard turns, with no land recon unit of
//!   ours standing or queued, the safe city that finishes the best recon unit
//!   soonest (within [`DUEL_SCOUT_MAX_STANDARD`]) puts it at the head of a
//!   queue a claim may displace (no soldier, Settler, walls, Wonder or
//!   Project). At most one claim per [`DUEL_SCOUT_CLAIM_GAP_STANDARD`]
//!   standard turns, and none while the war economy calls for Recovery.
//! - **Hunt**: the rival joins `hunted_rivals`, so the passage lane may pay
//!   `FIND_CAPITAL_PASSAGE_GOLD` for Open Borders, and once the rival's
//!   ground is open (Open Borders or war) the Board's hunt row ("X's cities")
//!   sends that scout to the fog in the middle of its known ground.
//!
//! Journal: "duel-scout-charts-the-rival:". Off, nothing reads it.

use super::duel_lead_keeps_the_offensive::two_major_world;
use super::*;

/// Standard turns before the claim acts: turn 25 Online, once the opening
/// Scout's job is over.
pub(super) const DUEL_SCOUT_FROM_STANDARD: u32 = crate::ai::scout_first::OPENING_SCOUT_LOSS_TURNS;
/// Standard turns between two claims (10 Online): a Scout lost on the
/// rival's border is replaced, not streamed.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn DUEL_SCOUT_CLAIM_GAP_STANDARD() -> u32 { crate::ai::knobs::u(521, 15) }
/// The longest a claimed Scout may take, in standard turns (10 Online).
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn DUEL_SCOUT_MAX_STANDARD() -> u32 { crate::ai::knobs::u(522, 15) }
/// The per-city claim key (`queue_claim_open`).
const DUEL_SCOUT_CLAIM: &str = "duel-scout";

impl AdvancedAi {
    /// The duel rival this seat charts this turn, if any. See the module.
    pub(super) fn duel_rival_to_chart(&self, g: &Game, pid: usize) -> Option<usize> {
        if !self.duel_scout_charts_the_rival || !two_major_world(g, pid) {
            return None;
        }
        let rival = g.players.iter().find(|p| p.id != pid && p.is_major())?;
        (rival.alive
            && !g.same_team(pid, rival.id)
            && g.has_met(pid, rival.id)
            && Self::racer_under_seen(g, pid, rival.id))
        .then_some(rival.id)
    }

    /// Whether a land recon unit of ours stands on the board or is queued.
    pub(super) fn duel_land_recon_fielded(g: &Game, pid: usize) -> bool {
        let land_recon = |unit: &str| {
            g.rules.units.get(unit).is_some_and(|spec| {
                spec.class == "military"
                    && spec.promotion_class == "recon"
                    && spec.domain.as_deref().unwrap_or("land") == "land"
            })
        };
        g.units
            .values()
            .any(|unit| unit.owner == pid && land_recon(unit.kind.as_str()))
            || g.player_city_ids(pid).into_iter().any(|cid| {
                g.cities[&cid].queue.iter().any(|item| match item {
                    Item::Unit { unit } => land_recon(unit.as_str()),
                    _ => false,
                })
            })
    }

    /// See the module: the duel's land eye from a working queue. Exact no-op
    /// with the gene off.
    pub(super) fn claim_queue_for_the_duel_scout(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.duel_scout_charts_the_rival
            || self.base.minor
            || self.base.barb
            || g.turn < g.standard_duration(DUEL_SCOUT_FROM_STANDARD)
            || self.duel_scout_claimed_turn.is_some_and(|turn| {
                g.turn < turn + g.standard_duration(DUEL_SCOUT_CLAIM_GAP_STANDARD())
            })
        {
            return;
        }
        let Some(rival) = self.duel_rival_to_chart(g, pid) else {
            return;
        };
        if Self::duel_land_recon_fielded(g, pid)
            || self.live_war_economy_requires_recovery(g, pid, &self.counts(g, pid))
        {
            return;
        }
        let claim = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                let city = &g.cities[cid];
                let attacked =
                    city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4;
                plan.threatened_city != Some(*cid)
                    && !attacked
                    && city
                        .queue
                        .first()
                        .is_none_or(|head| Self::queue_claim_may_displace(g, head))
                    && self.queue_claim_open(g, DUEL_SCOUT_CLAIM, *cid)
            })
            .filter_map(|cid| {
                let unit = self.base.best_recon(g, pid, cid)?;
                let item = Item::Unit {
                    unit: Name::new(&unit),
                };
                if !g.can_produce(pid, cid, &item) {
                    return None;
                }
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    g.item_remaining_cost_for_city(pid, cid, &item)
                        / g.city_yields(cid).production.max(0.5)
                });
                Some((turns, cid, item))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let Some((turns, city, item)) = claim else {
            return;
        };
        if turns > g.standard_duration(DUEL_SCOUT_MAX_STANDARD()) as f64 {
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
        self.note_queue_claim(g, DUEL_SCOUT_CLAIM, city);
        self.duel_scout_claimed_turn = Some(g.turn);
        *g.players[pid]
            .counters
            .entry("duel_scout_claims".to_string())
            .or_insert(0) += 1;
        let known = BasicAi::rival_cities_known(g, pid, rival);
        let public = g
            .observed_public_empire_stats
            .get(&rival)
            .and_then(|stats| stats.city_count)
            .unwrap_or_else(|| g.player_city_ids(rival).len());
        think!(self.journal(), Economy, Decision,
               "{} starts {} to chart {}'s cities", g.cities[&city].name,
               Self::plain_item(&item), g.players[rival].civ;
               "duel-scout-charts-the-rival: we know {known} of its {public} cities and no land \
                scout of ours stands or is queued; it goes ahead of {displaced} ({turns:.1} turns)");
    }
}

#[cfg(test)]
mod tests;
