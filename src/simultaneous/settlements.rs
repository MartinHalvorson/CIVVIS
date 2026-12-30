//! Retry a failed city order elsewhere using only the Settler's own next view.
use super::{Action, Ai, Game};
use crate::ai::{player::ViewYields, PlanReport, SeatPlan, SiteShortcuts};
use crate::game::DuelTrades;
use crate::reasoning::Journal;
use crate::strategic::ReviewCensus;
use crate::Pos;
use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::sync::Arc;

const WAIT_TURNS: u32 = 4;

/// Wrap one major for one game of observed CPL FFA practice. Wrap the
/// complete controller, including any opening orders. Pass the same limit
/// as the observed cycle, or `None` for an unlimited plan.
///
/// If an order to found in place made the submitted prefix, but the same
/// Settler is still there next turn with no city, avoid just that site for
/// four turns. The player gets no host receipt or explanation. There is no
/// extra action on the turn of refusal. Only the planning copy changes.
pub fn remember_refused_settlements(
    inner: Box<dyn Ai + Send>,
    limit: Option<NonZeroUsize>,
) -> Box<dyn Ai + Send> {
    remember_refused_settlements_on_schedule(inner, move |_| limit)
}

/// As [`remember_refused_settlements`] with a preannounced limit for
/// each turn. A founding order beyond today's limit was never tried.
pub fn remember_refused_settlements_on_schedule(
    inner: Box<dyn Ai + Send>,
    limit: impl Fn(u32) -> Option<NonZeroUsize> + Send + Clone + 'static,
) -> Box<dyn Ai + Send> {
    Box::new(Settlements {
        inner,
        limit,
        memory: Memory::default(),
    })
}

struct Settlements<F> {
    inner: Box<dyn Ai + Send>,
    limit: F,
    memory: Memory,
}

#[derive(Clone, Default)]
struct Memory {
    previous: Option<(usize, u32)>,
    sent: Vec<(u32, Pos)>,
    avoid: BTreeMap<Pos, u32>,
}

impl Memory {
    fn observe(&mut self, g: &Game, pid: usize) {
        if self.previous != g.turn.checked_sub(1).map(|t| (pid, t)) {
            self.sent.clear();
            self.avoid.clear();
        }
        self.previous = Some((pid, g.turn));
        self.avoid.retain(|_, end| *end >= g.turn);
        for (id, site) in self.sent.drain(..) {
            if g.units
                .get(&id)
                .is_some_and(|u| u.owner == pid && u.kind == "settler" && u.pos == site)
                && g.city_at(site).is_none()
            {
                self.avoid
                    .insert(site, g.turn.saturating_add(WAIT_TURNS - 1));
            }
        }
    }

    fn submitted(
        &mut self,
        g: &Game,
        pid: usize,
        limit: usize,
        mut waiting: Vec<(u32, Pos, Option<u32>)>,
    ) {
        if waiting.is_empty() {
            return;
        }
        // record_observed supplies an empty log. Count the same prefix
        // as PlannedSeat, even if a caller has already spent some of it.
        // Never infer a site's failure from a possibly failed movement.
        for (_, order) in g
            .log
            .iter()
            .take_while(|(seat, _)| *seat == pid)
            .filter(|(_, order)| !matches!(order, Action::EndTurn))
            .take(limit)
        {
            match *order {
                Action::Move { unit, .. }
                | Action::MoveTo { unit, .. }
                | Action::Attack { unit, .. }
                | Action::Jump { unit, .. }
                | Action::Paradrop { unit, .. } => {
                    waiting.retain(|&(id, _, peer)| id != unit && peer != Some(unit));
                }
                Action::Swap { unit, other } | Action::LinkUnits { unit, with: other } => {
                    waiting.retain(|&(id, _, peer)| {
                        ![unit, other]
                            .into_iter()
                            .any(|n| n == id || Some(n) == peer)
                    });
                }
                Action::FoundCity { unit } => {
                    let Some(&(_, site, _)) = waiting.iter().find(|(id, _, _)| *id == unit) else {
                        continue;
                    };
                    if g.city_at(site).is_some_and(|id| g.cities[&id].owner == pid)
                        && !g.units.contains_key(&unit)
                    {
                        self.sent.push((unit, site));
                    }
                }
                _ => {}
            }
        }
    }
}

impl<F> Ai for Settlements<F>
where
    F: Fn(u32) -> Option<NonZeroUsize> + Send + Clone + 'static,
{
    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        // Only the observed planner gives the seat both creation tracking
        // and an observation of its own (no separate rival sight filter).
        if g.duel_trades != Some(DuelTrades::CplFfa)
            || !g.players[pid].is_major()
            || !g.log.tracks_creations()
            || !self.inner.uses_player_observation()
            || g.rival_unit_sight(pid).is_some()
        {
            self.memory = Memory::default();
            return self.inner.take_turn(g, pid);
        }
        self.memory.observe(g, pid);
        let limit = (self.limit)(g.turn).map_or(usize::MAX, NonZeroUsize::get);
        let waiting = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|id| {
                let u = &g.units[&id];
                (u.kind == "settler" && g.city_at(u.pos).is_none()).then_some((
                    id,
                    u.pos,
                    u.linked_to,
                ))
            })
            .collect();
        let original = g.blocked_city_sites.clone();
        if !self.memory.avoid.is_empty() {
            Arc::make_mut(&mut g.blocked_city_sites).extend(self.memory.avoid.keys().copied());
        }
        self.inner.take_turn(g, pid);
        g.blocked_city_sites = original;
        self.memory.submitted(g, pid, limit, waiting);
    }

    fn uses_player_observation(&self) -> bool {
        self.inner.uses_player_observation()
    }
    fn set_fog_honest(&mut self, on: bool) {
        self.inner.set_fog_honest(on);
    }
    fn set_site_shortcuts(&mut self, shortcuts: SiteShortcuts) {
        self.inner.set_site_shortcuts(shortcuts);
    }
    fn site_shortcuts(&self) -> SiteShortcuts {
        self.inner.site_shortcuts()
    }
    fn read_the_line_up(&mut self, line_up: &[SeatPlan]) {
        self.inner.read_the_line_up(line_up);
    }
    fn strategy_label(&self) -> Option<&'static str> {
        self.inner.strategy_label()
    }
    fn plan_report(&self) -> Option<PlanReport> {
        self.inner.plan_report()
    }
    fn review_census(&self) -> Option<ReviewCensus> {
        self.inner.review_census()
    }
    fn attach_journal(&mut self, journal: Journal) {
        self.inner.attach_journal(journal);
    }
    fn kept_yields_mode(&self) -> ViewYields {
        self.inner.kept_yields_mode()
    }
    fn fork(&self) -> Option<Box<dyn Ai + Send>> {
        Some(Box::new(Self {
            inner: self.inner.fork()?,
            limit: self.limit.clone(),
            memory: self.memory.clone(),
        }))
    }
}

#[cfg(test)]
mod tests;
